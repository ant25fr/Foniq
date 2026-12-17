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

# asio-sys downloads the newest ASIO SDK into %TEMP% when CPAL_ASIO_DIR is
# unset, and that one does not build with cpal. Use the pinned SDK of the
# repository (scripts/setup_asio_sdk.ps1), as the CI does.
if [ -z "${CPAL_ASIO_DIR:-}" ] && [ -f ".asio-sdk/common/asio.h" ]; then
    if command -v cygpath >/dev/null 2>&1; then
        CPAL_ASIO_DIR=$(cygpath -w "$PWD/.asio-sdk")
    else
        CPAL_ASIO_DIR="$PWD/.asio-sdk"
    fi
    export CPAL_ASIO_DIR
fi

# A build the session started in the background (cargo clean, build, tests)
# may still run when the turn ends: two cargo processes in one target folder
# corrupt it. Wait for them instead of building beside them, then build what
# is left. The short pause lets a command just launched in the background
# start its cargo before it is looked for.
cargo_running() {
    tasklist 2>/dev/null | grep -qiE '^(cargo|rustc)\.exe' ||
        pgrep -x cargo >/dev/null 2>&1
}
sleep 5
waited=0
while cargo_running && [ "$waited" -lt 480 ]; do
    sleep 5
    waited=$((waited + 5))
done
if cargo_running; then
    # Still busy after eight minutes: leave the stamp, build next time.
    exit 0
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
