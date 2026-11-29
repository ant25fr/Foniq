# Séparateur de stems : étude de faisabilité

Étude du 27/11/2026 sur la priorité 19, à partir de
[StemDeck](https://github.com/stemdeckapp/stemdeck). Rien n'a été développé,
aucun modèle n'a été téléchargé ni exécuté.

## Réponse

Oui, un séparateur de stems en Rust est faisable dans vibez. Il ne s'agit pas de
réécrire StemDeck : seul un petit morceau nous concerne, et il se refait sur
ONNX Runtime sans Python. Le point à trancher avant de coder est la **licence
des poids du modèle**.

## Ce qu'est StemDeck

Une application web en Python (FastAPI) et JavaScript, emballée avec Tauri, sous
**AGPL-3.0**. La séparation elle-même est faite par des bibliothèques tierces :

| Partie | Dans StemDeck | Utile pour vibez |
|---|---|---|
| Séparation en 6 stems | Demucs `htdemucs_6s` (PyTorch) | Oui |
| Voix principale et chœurs | `audio-separator`, modèle UVR MDX-Net (ONNX) | Plus tard |
| Téléchargement YouTube | yt-dlp | Non (et risque juridique) |
| Paroles | Whisper | Non |
| Tempo, sections, identification | librosa, beat-this, All-In-One, MusicBrainz | Non |
| Lecteur, mixeur, prises, vidéo | Interface web | Non, vibez les remplace |

Le code utile de StemDeck (`app/pipeline/separate.py`, `demucs_worker.py`) sert
surtout à piloter un processus Python : il n'y a rien à traduire. vibez est sous
GPL-3.0-or-later ; recopier du code AGPL ajouterait ses obligations à la partie
concernée. **Écrire notre propre code et ne rien copier.**

## Ce qu'il faut écrire en Rust

1. Décoder le clip et le passer en 44,1 kHz stéréo (déjà là :
   `decode_audio_file`, `resample_audio`).
2. Normaliser, découper en segments de 7,8 s qui se recouvrent.
3. STFT avant le modèle et STFT inverse après : les exports ONNX ne les
   contiennent pas.
4. Exécuter le modèle avec la crate [`ort`](https://github.com/pykeio/ort)
   (MIT ou Apache-2.0, version 2.0 encore en candidate).
5. Recoller les segments (overlap-add), dénormaliser, écrire les stems.
6. Créer une piste par stem, avec annulation.

Des crates le font déjà pour 4 stems :
[`stem-splitter-core`](https://github.com/gentij/stem-splitter-core) et
[`charon-audio`](https://github.com/Valkyra-Labs/charon-audio) (MIT ou
Apache-2.0). Elles sont jeunes et peu utilisées : à lire comme référence, ou à
évaluer avant d'en dépendre. Pour 6 stems, des exports ONNX tiers de
`htdemucs_6s` existent (258 Mo, ou 136 Mo en poids fp16).

## Licence des modèles

| Modèle | Stems | Licence des poids |
|---|---|---|
| Demucs `htdemucs`, `htdemucs_6s` | 4 ou 6 | Pas MIT : le mainteneur les réserve à un usage scientifique ([issue 327](https://github.com/facebookresearch/demucs/issues/327)) |
| UVR MDX-Net | 2 | MIT avec crédit selon `audio-separator` ; données d'entraînement non détaillées |
| Spleeter | 2, 4, 5 | Code MIT ; licence des poids non confirmée |
| Open-Unmix `umxl` | 4 | Non commerciale (CC BY-NC-SA 4.0) |
| SCNet | 4 | MIT selon l'auteur, hors fichiers ([issue 35](https://github.com/starrytong/SCNet/issues/35)) |
| BS-RoFormer (communautaires) | variable | Souvent absente ou incertaine |

Les fiches Hugging Face qui annoncent « MIT » pour les exports de Demucs, comme
`docs/models.md` de StemDeck, contredisent le mainteneur : elles ne suffisent
pas. Le dépôt Demucs est archivé. La plupart des modèles ont aussi appris sur
MUSDB18, réservé à un usage non commercial ; l'effet sur les poids n'est pas
tranché juridiquement. Ceci n'est pas un avis juridique.

Conséquence : ne pas livrer de poids dans les paquets. L'application les
télécharge à la demande, après avoir affiché leur origine et leurs conditions,
ou accepte un fichier ONNX fourni par l'utilisateur.

Qualité : l'auteur de Demucs juge la guitare correcte et le piano de
`htdemucs_6s` faible (fuites et artefacts).

## Intégration proposée

- Crate `vibez-stems` (STFT, découpage, modèle) sans dépendance à l'interface.
- Binaire à part `vibez-stem-worker`, comme le pont de plugins : un manque de
  mémoire ou un plantage ne touche pas le projet ni l'audio.
- Clic droit sur un clip audio : « Séparer les stems », comme dans Live 12.3 ;
  progression et annulation.
- Téléchargement du modèle avec `reqwest` et vérification `sha2`, déjà présents.
- Processeur d'abord, puis DirectML (Windows) et CoreML (macOS).

## Risques à vérifier

| Risque | Comment le lever |
|---|---|
| Mémoire : environ 3,4 Go annoncés par `charon-audio` sur processeur (4 stems) | Mesurer sur le prototype |
| Durée de calcul sur processeur, non mesurée | Mesurer sur le prototype |
| Taille des paquets (ONNX Runtime) | Comparer un build avec et sans |
| Linux : bibliothèque précompilée trop récente pour notre glibc | Essayer dans la CI de release |
| macOS Intel : disponibilité d'ONNX Runtime précompilé | Essayer dans la CI de release |

## Plan

| Étape | Contenu | Effort |
|---|---|---|
| 0 | Choisir le modèle et accepter ses conditions | Décision |
| 1 | Prototype en ligne de commande : un fichier, des stems ; mesures | Moyen |
| 2 | Binaire de travail, téléchargement, menu du clip, nouvelles pistes | Moyen à élevé |
| 3 | Accélération matérielle et paquets sur les trois systèmes | Moyen |
