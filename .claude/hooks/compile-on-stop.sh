#!/usr/bin/env bash
# Stop hook: compile the workspace when Rust sources changed since the last
# successful build. Exit code 2 sends the errors back to Claude.

input=$(cat)
# Already continuing because of this hook: let the session stop, so a build
# that cannot be fixed does not loop.
if printf '%s' "$input" | grep -q '"stop_hook_active"[[:space:]]*:[[:space:]]*true'; then
    exit 0
fi

cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/../..}" || exit 0
stamp="target/.claude-build-stamp"

if [ -f "$stamp" ]; then
    changed=$(find Cargo.toml Cargo.lock build.rs src crates \
        \( -name '*.rs' -o -name 'Cargo.toml' -o -name 'Cargo.lock' \) \
        -newer "$stamp" -print -quit 2>/dev/null)
    [ -z "$changed" ] && exit 0
fi

# signalsmith-stretch needs libclang; fall back to the Python package's copy.
if [ -z "${LIBCLANG_PATH:-}" ] && [ -n "${APPDATA:-}" ]; then
    for dir in "$APPDATA"/Python/Python3*/site-packages/clang/native; do
        if [ -f "$dir/libclang.dll" ]; then
            export LIBCLANG_PATH="$dir"
            break
        fi
    done
fi

mkdir -p target
# Dated before the build, so an edit made while it runs is built next time.
touch "$stamp.new"
# The second pass catches tests and examples a plain build leaves out.
if log=$(cargo build --workspace 2>&1 && cargo check --workspace --all-targets 2>&1); then
    mv "$stamp.new" "$stamp"
    exit 0
fi
rm -f "$stamp.new"

# A running app locks its executable: report it without blocking.
if printf '%s' "$log" | grep -qiE 'access is denied|os error 5'; then
    echo '{"systemMessage":"Compilation ignorée : l application semble ouverte (exécutable verrouillé)."}'
    exit 0
fi

{
    echo "La compilation de fin de session a échoué (cargo build --workspace) :"
    printf '%s\n' "$log" | grep -E '^(error|warning: build failed)' -A12 | head -60
} >&2
exit 2
