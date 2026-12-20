---
name: compile-fin-de-session
description: Compile et teste le workspace Rust à la fin de chaque session de travail. À utiliser avant de conclure toute session où des fichiers du projet ont été modifiés, et quand l'utilisateur demande de compiler.
---

# Compilation de fin de session

À exécuter avant le message de conclusion, dès qu'un fichier du projet a changé.

Avant de lancer la compilation, nettoyer le dossier target.

## 1. Compiler

`signalsmith-stretch` a besoin de libclang. Si `LIBCLANG_PATH` n'est pas défini
et que LLVM n'est pas installé, utiliser celui du paquet Python `clang`.

`asio-sys` télécharge le dernier SDK ASIO dans `%TEMP%\asio_sdk` quand
`CPAL_ASIO_DIR` n'est pas défini, et ce SDK ne compile pas avec cpal (en-têtes
`host/pc/asiolist.h` introuvables). Utiliser le SDK épinglé du dépôt, `.asio-sdk`
(installé par `scripts/setup_asio_sdk.ps1`, comme dans la CI).

PowerShell :

```powershell
if (-not $env:LIBCLANG_PATH) { $env:LIBCLANG_PATH = "$env:APPDATA\Python\Python312\site-packages\clang\native" }
if (-not $env:CPAL_ASIO_DIR -and (Test-Path .asio-sdk\common\asio.h)) { $env:CPAL_ASIO_DIR = (Resolve-Path .asio-sdk).Path }
cargo build --workspace
```

Bash (Git Bash) :

```bash
export LIBCLANG_PATH="${LIBCLANG_PATH:-$APPDATA\\Python\\Python312\\site-packages\\clang\\native}"
[ -z "$CPAL_ASIO_DIR" ] && [ -f .asio-sdk/common/asio.h ] && export CPAL_ASIO_DIR="$(cygpath -w "$PWD/.asio-sdk")"
cargo build --workspace
```

Si `cargo build` échoue parce que l'exécutable est verrouillé, l'application est
ouverte : le signaler à l'utilisateur, ne pas tuer le processus sans accord.

## 2. Tester les crates modifiées

```bash
cargo test -p <crate> --lib
```

`foniq-ui` prend environ cinq minutes : le lancer quand `crates/foniq-ui`,
`crates/foniq-core` ou `crates/foniq-engine` ont changé.

## 3. Rapporter

Dire dans la conclusion si la compilation et les tests passent, avec le nombre de
tests. En cas d'échec, montrer l'erreur et ne pas annoncer le travail comme
terminé. Préciser si l'application n'a pas été lancée.
