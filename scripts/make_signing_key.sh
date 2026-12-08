#!/usr/bin/env bash
# Crée la paire de clés Ed25519 qui signe SHA256SUMS.txt à chaque version.
#
#   scripts/make_signing_key.sh [dossier]
#
# - `foniq-release-signing-key.pem` : la clé PRIVÉE. À copier telle quelle dans le
#   secret GitHub `FONIQ_SIGNING_KEY` (Settings > Secrets and variables > Actions),
#   puis à garder hors du dépôt (gestionnaire de mots de passe) : qui la détient
#   peut publier des mises à jour que l'application installera.
# - la clé PUBLIQUE s'affiche en octets Rust : à coller dans `SIGNING_KEY` de
#   crates/foniq-ui/src/update_install.rs. Changer de clé oblige à republier une
#   version signée avec l'ancienne clé ou à faire réinstaller à la main.
set -euo pipefail
out="${1:-.}"
key="$out/foniq-release-signing-key.pem"
[ -e "$key" ] && { echo "$key existe déjà : rien n'est écrasé" >&2; exit 1; }
mkdir -p "$out"
umask 077
openssl genpkey -algorithm ED25519 -out "$key"
echo "Clé privée : $key (ne pas la commiter)"
echo "Clé publique, pour SIGNING_KEY :"
openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | od -An -v -tx1 \
  | tr -s ' \n' '\n\n' | grep . | sed 's/.*/0x&,/' | paste -sd' ' | fold -s -w 96
