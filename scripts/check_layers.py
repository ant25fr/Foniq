#!/usr/bin/env python3
"""Vérifie les couches du workspace : chaque crate n'a le droit de dépendre
(hors dev-dependencies) que des crates internes listées ici.

Règle clé : le moteur temps réel (`foniq-engine`) ne dépend ni de l'UI, ni du
plugin-host, ni du format de projet. Les plugins tiers restent derrière
`foniq-plugin-host` (process séparé), jamais dans le moteur.

Usage : python3 scripts/check_layers.py
"""
import json
import subprocess
import sys

ALLOWED = {
    "foniq-core": set(),
    "foniq-dsp": {"foniq-core"},
    "foniq-instruments": {"foniq-core"},
    "foniq-project": {"foniq-core"},
    "foniq-engine": {"foniq-core", "foniq-dsp", "foniq-instruments"},
    "foniq-plugin-host": {"foniq-core", "foniq-dsp", "foniq-instruments"},
    "foniq-audio-io": {"foniq-core", "foniq-engine"},
    "foniq-stem-worker": {"foniq-audio-io", "foniq-core", "foniq-dsp"},
    "foniq-ui": {
        "foniq-audio-io", "foniq-core", "foniq-dsp", "foniq-engine",
        "foniq-instruments", "foniq-plugin-host", "foniq-project",
    },
    "foniq": {"foniq-plugin-host", "foniq-ui"},
    "foniq-routing-fixture": set(),
}


def main() -> int:
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        check=True, capture_output=True, text=True,
    ).stdout
    packages = json.loads(out)["packages"]
    internal = {p["name"] for p in packages}
    errors = []
    for p in packages:
        name = p["name"]
        if name not in ALLOWED:
            errors.append(f"crate `{name}` absente de scripts/check_layers.py : la classer")
            continue
        deps = {d["name"] for d in p["dependencies"]
                if d["name"] in internal and d["kind"] != "dev"}
        for extra in sorted(deps - ALLOWED[name]):
            errors.append(f"`{name}` ne doit pas dépendre de `{extra}`")
    for e in errors:
        print("couches:", e, file=sys.stderr)
    if not errors:
        print("couches: OK")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
