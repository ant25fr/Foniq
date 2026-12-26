# Commandes du projet

Toutes les commandes se lancent depuis la racine du dépôt. Les blocs sont en
`bash` (Linux) sauf mention contraire.

## Préparer la machine

Rust stable, un compilateur C++ et libclang (pour l'étirement temporel). Sous
Linux, ajouter les en-têtes audio et périphériques :

```bash
sudo apt install libasound2-dev libudev-dev libdbus-1-dev
```

Sous Windows, installer le SDK ASIO dans la même session PowerShell que Cargo :

```powershell
./scripts/setup_asio_sdk.ps1
```

## Lancer l'application

```bash
cargo run --bin foniq
```

En version optimisée (plus fluide, compilation plus longue) :

```bash
cargo run --release --bin foniq
```

Ouvrir directement un projet :

```bash
cargo run --release --bin foniq -- assets/demo-dnb.foniq
```

Afficher la version :

```bash
cargo run --bin foniq -- --version
```

## Compiler

Tout le workspace :

```bash
cargo build --workspace
```

Vérifier les types sans produire d'exécutable, tests et exemples compris (plus
rapide) :

```bash
cargo check --workspace --all-targets
```

Une seule crate :

```bash
cargo check -p foniq-ui --all-targets
```

Les trois exécutables livrés (application, scanner et pont des plugins) :

```bash
cargo build --release -p foniq --bins
```

## Tester

Tous les tests :

```bash
cargo test --workspace
```

Tous les tests, sans s'arrêter au premier échec, avec le total (réussis, échoués,
ignorés) :

```bash
cargo test --workspace --no-fail-fast 2>&1 | tee target/tests.log | awk '/^test result/{p+=$4; f+=$6; i+=$8} END {print p, f, i}'
```

Retrouver les échecs dans ce journal :

```bash
grep -E "FAILED|panicked|^error" target/tests.log
```

Une crate (`foniq-core`, `foniq-dsp`, `foniq-instruments`, `foniq-engine`,
`foniq-audio-io`, `foniq-plugin-host`, `foniq-project`, `foniq-ui`) :

```bash
cargo test -p foniq-dsp
```

Les tests dont le nom contient un mot (plusieurs mots après `--`) :

```bash
cargo test -p foniq-ui --lib -- midi settings
```

Un fichier de tests d'intégration :

```bash
cargo test -p foniq-plugin-host --test bridge_realtime
```

Avec l'affichage de ce que les tests écrivent :

```bash
cargo test -p foniq-dsp loudness -- --nocapture
```

`foniq-ui` est la plus longue à tester.

### Tests avec de vrais plugins

Le test du pont avec un plugin CLAP utilise Odin2 s'il est installé, ou le
plugin désigné ; sinon il passe sans rien vérifier :

```bash
FONIQ_TEST_CLAP=/usr/lib/clap/Odin2.clap cargo test -p foniq-plugin-host --test bridge_clap
```

Deux tests de routage sont ignorés par défaut. Ils demandent LSP Plugins (CLAP)
et ZL Equalizer (VST3), ou Surge XT dans les deux formats ; remplacer les
chemins :

```bash
FONIQ_LSP_CLAP=/chemin/lsp.clap FONIQ_ZL_VST3=/chemin/zl.vst3 cargo test -p foniq-plugin-host --test installed_routing -- --ignored installed_effects
```

```bash
FONIQ_SURGE_CLAP=/chemin/surge.clap FONIQ_SURGE_VST3=/chemin/surge.vst3 cargo test -p foniq-plugin-host --test installed_routing -- --ignored installed_instruments
```

## Style et analyse

Formater :

```bash
cargo fmt --all
```

Vérifier le formatage, comme l'intégration continue :

```bash
cargo fmt --all -- --check
```

Clippy, en deux commandes comme l'intégration continue (`foniq-plugin-host`
n'est volontairement pas analysé avec ses tests) :

```bash
cargo clippy --workspace --all-targets --exclude foniq-plugin-host -- -D warnings
```

```bash
cargo clippy -p foniq-plugin-host -- -D warnings
```

## Vérifier avec le Rust de GitHub

L'intégration continue prend la dernière version stable, parfois plus récente
que celle du poste. Installer la version voulue (ici 1.100.1) :

```bash
rustup toolchain install 1.100.1 --component clippy
```

Puis compiler dans un dossier à part, **sur le disque du projet** : `/tmp` est en
mémoire et se remplit.

```bash
CARGO_TARGET_DIR=target/ci CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo +1.100.1 test --workspace
```

```bash
CARGO_TARGET_DIR=target/ci cargo +1.100.1 clippy --workspace --all-targets --exclude foniq-plugin-host -- -D warnings
```

Libérer la place ensuite :

```bash
rm -rf target/ci
```

## Outils et exemples

Régénérer les démonstrations. **Ces commandes réécrivent les fichiers livrés
dans `assets/`.**

```bash
cargo run -p foniq-ui --example make_demo
```

```bash
cargo run -p foniq-ui --example make_dnb_demo
```

```bash
cargo run -p foniq-ui --example make_liquid_demo
```

Coût d'un effet ou d'un instrument, en part d'un cœur :

```bash
cargo run --release -p foniq-dsp --example effect_cost -- Compressor
```

```bash
cargo run --release -p foniq-instruments --example instrument_cost -- Sampler
```

Précision de la détection des transitoires, d'après un fichier d'annotations :

```bash
cargo run -p foniq-audio-io --example transient_benchmark -- manifest.json
```

Scanner un dossier de plugins, ou sonder un plugin VST3 :

```bash
cargo run -p foniq-plugin-host --example scan_dir -- --sandboxed /usr/lib/vst3
```

```bash
cargo run -p foniq-plugin-host --example vst3_probe -- /chemin/plugin.vst3
```

Écrire un projet vide :

```bash
cargo run -p foniq-project-file --example empty_project -- /tmp/vide.foniq
```

Galeries de cartes d'appareils, pour les captures d'écran (`eq_device`,
`wavetable_device`, etc., ou `device_cards`) :

```bash
cargo run -p foniq-ui --features dev-gallery --example eq_device
```

Mesurer le coût de dessin des voies d'Arrange :

```bash
FONIQ_LANE_TIMING=1 cargo run --release --bin foniq
```

## Paquets

Paquet Debian, après la compilation de publication (installer l'outil une fois
avec `cargo install cargo-deb`) :

```bash
cargo deb -p foniq --no-build
```

L'AppImage, l'archive, les images macOS et l'installateur Windows sont
construits par `.github/workflows/release.yml`.

## Git et publication

État et différences :

```bash
git status
```

```bash
git diff --stat
```

Contrôler les fins de ligne des fichiers modifiés avant de valider :

```bash
git ls-files --eol $(git diff --name-only)
```

Publier une version (exemple avec 0.8.2) :

1. changer `version` sous `[workspace.package]` dans `Cargo.toml` ;
2. mettre à jour `Cargo.lock` :

```bash
cargo update --workspace
```

3. valider, puis poser le tag :

```bash
git commit -am "chore: bump release version to v0.8.2"
```

```bash
git tag -a v0.8.2 -m "v0.8.2"
```

4. envoyer la branche et le tag (le tag `v*` lance la construction des paquets,
   puis la publication du site) :

```bash
git push origin main v0.8.2
```

Sans identifiants HTTPS enregistrés, envoyer par SSH :

```bash
git push git@github.com:ant25fr/Foniq.git main v0.8.2
```

`CONTRIBUTING.md` prévoit de fusionner `dev` dans `main` avant de publier.

## Site

La page est dans `site/index.html` ; `pages.yml` y remplace `__VERSION__` et
`__RELEASE_DATE__`, et refuse de publier s'il manque un des paquets liés. Elle
est publiée à chaque envoi sur `main` ou `dev` qui touche `site/`, et après
chaque release.

Voir la page en local, sur <http://127.0.0.1:8765> (les numéros de version y
restent sous leur nom de substitution) :

```bash
python3 -m http.server 8765 --bind 127.0.0.1 --directory site
```

## Compilation automatique en fin de session

`.claude/hooks/compile-on-stop.sh` compile le workspace quand un fichier Rust a
changé depuis la dernière compilation réussie.
