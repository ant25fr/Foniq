#!/usr/bin/env python3
"""Écrit en hexadécimal la clé publique de signature compilée dans l'application
(`SIGNING_KEY` de crates/foniq-ui/src/update_install.rs), pour que la CI s'assure
que la clé privée des secrets en est bien la moitié."""

import pathlib
import re
import sys

source = pathlib.Path(__file__).resolve().parent.parent / "crates/foniq-ui/src/update_install.rs"
match = re.search(r"const SIGNING_KEY: \[u8; 32\] = \[(.*?)\];", source.read_text(encoding="utf-8"), re.S)
if not match:
    sys.exit("SIGNING_KEY introuvable dans update_install.rs")
octets = re.findall(r"0x([0-9a-fA-F]{2})", match.group(1))
if len(octets) != 32:
    sys.exit(f"SIGNING_KEY compte {len(octets)} octets au lieu de 32")
print("".join(octets).lower())
