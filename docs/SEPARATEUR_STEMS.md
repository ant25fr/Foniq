# Séparateur de stems : étude de faisabilité

Étude du 27/11/2026 sur la priorité 19, à partir de
[StemDeck](https://github.com/stemdeckapp/stemdeck). Rien n'a été développé,
aucun modèle n'a été téléchargé ni exécuté.

## Réponse

Oui, un séparateur de stems en Rust est faisable dans foniq. Il ne s'agit pas de
réécrire StemDeck : seul un petit morceau nous concerne, et il se refait sur
ONNX Runtime sans Python. Le point à trancher avant de coder est la **licence
des poids du modèle**.

## Ce qu'est StemDeck

Une application web en Python (FastAPI) et JavaScript, emballée avec Tauri, sous
**AGPL-3.0**. La séparation elle-même est faite par des bibliothèques tierces :

| Partie | Dans StemDeck | Utile pour foniq |
|---|---|---|
| Séparation en 6 stems | Demucs `htdemucs_6s` (PyTorch) | Oui |
| Voix principale et chœurs | `audio-separator`, modèle UVR MDX-Net (ONNX) | Plus tard |
| Téléchargement YouTube | yt-dlp | Non (et risque juridique) |
| Paroles | Whisper | Non |
| Tempo, sections, identification | librosa, beat-this, All-In-One, MusicBrainz | Non |
| Lecteur, mixeur, prises, vidéo | Interface web | Non, foniq les remplace |

Le code utile de StemDeck (`app/pipeline/separate.py`, `demucs_worker.py`) sert
surtout à piloter un processus Python : il n'y a rien à traduire. foniq est sous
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

- Crate `foniq-stems` (STFT, découpage, modèle) sans dépendance à l'interface.
- Binaire à part `foniq-stem-worker`, comme le pont de plugins : un manque de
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

## Ce qui est fait (02/12/2026)

En attendant un modèle, une séparation sans apprentissage, dans
`foniq-dsp/src/stems.rs` :

- STFT de 2048 points, pas de 512, fenêtre de Hann.
- Batterie : partie percussive par filtrage médian (Fitzgerald), médiane sur
  17 trames pour l'harmonique et sur 17 bandes pour la percussive.
- Basse : partie harmonique sous 110 à 190 Hz.
- Voix : partie harmonique entre 160 Hz et 10 kHz, au centre de l'image
  stéréo (part du signal milieu, à la puissance 4). Un clip mono est tout au
  centre.
- Autres : le reste de la partie harmonique.

Les quatre masques font 1 dans chaque bande : les stems additionnés redonnent
le clip. Dans Arrange, clic droit sur un clip audio, « Separate Stems to New
Tracks » : quatre pistes audio sous la sienne, une annulation, la piste du clip
en sourdine. Les fichiers vont dans `renders/stems-<date>/` à côté du projet.
Inspiré de Live 12.3 (même commande sur un clip). La qualité reste loin d'un
modèle : voir les limites dans `BUGS.md`.

## Transients (02/12/2026)

Mesures sur la chanson aux stems connus des tests (`foniq-dsp/src/stems.rs`),
autour de chaque coup : erreur de Drums dans les 10 ms avant et après, débord
des autres stems, en dB par rapport à l'énergie des coups. Ressource :
[tutoriel de séparation de sources](https://source-separation.github.io/tutorial/landing.html).

Diagnostic : pas de pré-écho en trop (Drums a moins d'énergie que le vrai
signal avant les coups) ; les attaques **manquent** : Drums sort 3,4 dB trop
bas sur les 10 ms qui suivent un coup, jusqu'à 9 dB pour certains, le reste
étant parti dans les stems tonals.

| Essai | Résultat | Gardé |
|---|---|---|
| Classe résidu (ni tonal ni percussif vers Other) | Other s'effondre (de 5,1 à -0,6 dB et moins), attaques moins justes | Non |
| Seconde passe à fenêtre courte (256 à 1024) sur Drums | Le corps de la grosse caisse, tonal à cette échelle, quitte Drums : Drums de 2,5 à 1,8 dB | Non |
| Gate avant les attaques | Aucun effet : il n'y a pas de pré-écho à retirer | Non |
| Rendre à Drums les sauts des stems tonals, dans le temps | Aucun effet : un échantillon ne distingue pas le coup des notes jouées en même temps | Non |
| **Excès sur l'estimation tonale, dans les trames d'un coup** | Drums +0,44 dB, Bass +0,44, Other +0,18, Vocals -0,12 ; erreur d'attaque -0,44 dB, débord -0,22 dB | **Oui** |

Règle gardée : dans une trame où au moins 20 % des bandes entre 200 Hz et
10 kHz dépassent 1,2 fois leur médiane dans le temps (un coup monte sur tout
le spectre, un vibrato sur quelques bandes), ce qui dépasse cette médiane va
à Drums. Les masques font toujours 1 : les stems additionnés redonnent le
clip. Moyenne : 2,6 dB, désormais 2,8 dB. Trois minutes de stéréo : 7,2 s.

Pistes suivantes, non essayées : filtre de Wiener multicanal itératif, suivi
de hauteur de la voix, séparation des motifs répétés (REPET-SIM), puis un
modèle ONNX fourni par l'utilisateur.

## Filtre de Wiener multicanal (02/12/2026)

Deux passes sur un clip stéréo. La première apprend, bande par bande, l'image
stéréo de chaque stem sur tout le clip (sa covariance gauche-droite, divisée
par sa puissance). La seconde partage chaque bande entre les stems par
`v R (somme des v R)^-1 x`, où `v` est la puissance que le masque donne au
stem et `R` son image. Les parts font toujours le mélange.

| Variante | Drums | Bass | Vocals | Other | Moyenne | Erreur d'attaque |
|---|---|---|---|---|---|---|
| Sans filtre | 2,95 | 1,57 | 1,59 | 5,26 | 2,84 | -4,93 |
| Filtre classique (masque au carré) | 2,15 | 0,85 | 1,16 | 8,34 | 3,12 | -4,40 |
| **Filtre aux proportions des masques (gardé)** | 2,98 | 1,57 | 1,80 | 7,40 | 3,44 | -4,96 |

Le filtre classique élève les masques au carré : entre Drums, Bass et
Vocals, tous trois au centre, l'image ne départage rien, et le carré
redistribue durement. À la puissance 1, les stems de même image gardent leur
partage et seule l'image change quelque chose : aucun stem n'y perd, Other
(les accords écartés) gagne 2,1 dB et Vocals 0,2 dB. Un clip mono reste tel
quel. Coût : trois minutes de stéréo en 13,5 s au lieu de 8,2 s.

## Hauteur de la voix, et correction du banc d'essai (02/12/2026)

**Erreur dans le banc d'essai.** La voix de la chanson d'essai avait son
vibrato calculé comme fréquence × temps au lieu d'intégrer la phase : ce
n'était pas une voix mais un balayage de plus en plus large. Les chiffres de
Vocals donnés plus haut (et donc les moyennes) en étaient faussés. La voix
est corrigée et la chanson a reçu un clavier au centre (dans Other), comme
un piano dans un vrai mix. Tout a été remesuré.

Ce que la remesure a montré : la règle des harmoniques de la basse prenait
le fondamental de la voix (110 à 260 Hz). Sans elle, Vocals passait de 4,2 à
6,6 dB.

**Suivi de hauteur.** Dans chaque trame, la hauteur de la voix est cherchée
entre 100 Hz et 1 kHz sur ce qui peut être la voix (centré, dans sa bande,
tonal, hors basse) : somme des harmoniques pondérés, moins ce qui se trouve à
mi-chemin entre eux, sinon on tombe une octave trop bas. La trame est chantée
quand les harmoniques portent au moins 30 % de cette énergie. Alors :
- Vocals ne garde que les harmoniques de cette hauteur (peigne plat sur 1,5
  bande de part et d'autre, nul à 3) : le clavier au centre n'y entre plus ;
- la basse ne prend pas un harmonique chanté.

Détection : les huit notes de la voix seule sont justes à 3 % près ; dans le
mélange, 296 trames sur 348.

| Variante (chanson corrigée) | Drums | Bass | Vocals | Other | Moyenne |
|---|---|---|---|---|---|
| Première version | 1,77 | -0,03 | 6,42 | 3,16 | 2,83 |
| Sans la hauteur | 3,05 | 1,51 | 4,21 | 5,34 | 3,53 |
| Hauteur, peigne étroit (premier essai) | 3,04 | 1,51 | 3,67 | 5,23 | 3,36 |
| **Hauteur : peigne plat et protection contre la basse (gardé)** | 3,04 | 1,41 | 7,61 | 5,42 | 4,37 |
| Gardé, sans filtre de Wiener | 3,03 | 1,41 | 6,75 | 4,77 | 3,99 |
| Gardé, sans l'excès des coups | 2,65 | 1,07 | 7,70 | 5,19 | 4,15 |
| Gardé, sans les harmoniques de la basse | 3,04 | 1,18 | 7,59 | 3,65 | 3,87 |

Chaque réglage gardé apporte quelque chose avec les autres. Coût : trois
minutes de stéréo en 15,8 s. Limites : une seule voix suivie (chœurs et
harmonies non), une voix grave sous 100 Hz ou un cri non tonal échappent au
suivi et reviennent à la règle du centre.

## Filtre de Kalman sur la hauteur (02/12/2026) : écarté

Essai : la hauteur de la voix suivie d'une trame à l'autre par un filtre de
Kalman sur son logarithme (la hauteur reste où elle était, à une dérive
près), un saut de plus d'une demi-octave pris pour une erreur d'octave tant
qu'il ne dure pas trois trames.

| Dérive par trame (octave²) | Moyenne, chanson d'essai | Moyenne, clavier ×3 au centre |
|---|---|---|
| Sans filtre | 4,37 | 2,81 |
| 1e-5 | 4,34 | 2,87 |
| 1e-4 | 4,39 | 2,81 |
| 4e-4 | 4,39 | 2,80 |
| 1e-3 | 4,38 | 2,79 |

Écarts de -0,03 à +0,06 dB, et le meilleur réglage change d'une chanson à
l'autre : rien de mesurable. Une erreur de suivi coûte peu, le peigne
tolère 1,5 bande, et les trames fausses tombent aux limites des notes, où la
voix est faible. Ce qui limite Vocals dans le cas difficile est le clavier
lui-même, dont les harmoniques croisent ceux de la voix. Code retiré.

## REPET-SIM (02/12/2026) : écarté

Essai (Rafii et Pardo) : pour chaque trame, les six trames qui lui
ressemblent le plus (similarité cosinus de leurs spectres regroupés en 64
bandes) dans les 6 s autour, à une distance minimale ; la médiane de leurs
spectres est la part qui se répète, retirée de Vocals.

| Variante | Moyenne, chanson d'essai | Moyenne, clavier ×3 au centre |
|---|---|---|
| Sans REPET | 4,37 | 2,81 |
| REPET complet, écart 0,1 s | 1,76 | 2,09 |
| REPET à moitié, écart 1,5 s | 3,42 | 2,88 |
| REPET seulement sans voix détectée | 4,38 | 2,87 |

Appliqué partout, REPET retire de la vraie voix : dans une trame chantée,
Vocals ne garde déjà que les harmoniques de la voix, et une mélodie reprend
ses notes à quelques secondes d'écart, ce que REPET prend pour un
accompagnement. Limité aux trames sans voix, il gagne de 0,01 à 0,06 dB, ce
qui ne vaut ni une passe de plus sur tout le clip ni les spectres de toutes
les trames en mémoire (environ 60 Mo pour trois minutes). Code retiré.

## Modèle ONNX : préparation (02/12/2026)

La séparation par défaut reste la méthode sans IA ci-dessus (moyenne
4,37 dB sur la chanson d'essai). Ce qui est prêt pour un modèle :

- **Lecture d'un fichier ONNX** sans le charger (`foniq-dsp/src/onnx_model.rs`) :
  version, exportateur, opset, entrées et sorties avec leurs dimensions. Les
  poids sont sautés : un modèle de plusieurs centaines de Mo se vérifie vite.
  Aucune dépendance ajoutée.
- **Reconnaissance** : un séparateur « forme d'onde » prend
  `[lot, canaux, échantillons]` et rend `[lot, stems, canaux, échantillons]`
  (exports de type Demucs). Un modèle qui demande un spectrogramme calculé à
  l'extérieur (htdemucs exporté avec deux entrées) est signalé comme non pris
  en charge, avec la raison.
- **Réglages > Stems** : choisir le fichier (`.onnx`), le retirer ; il est
  gardé dans les réglages et relu au démarrage, la ligne dit ce qu'il est ou
  ce qui ne va pas.
- **Separate Stems** : avec un modèle choisi, le message dit que la
  séparation intégrée a été utilisée.

Reste à faire pour l'exécuter :

1. **Choisir le moteur** : la crate `ort` (ONNX Runtime, MIT ou Apache-2.0).
   Elle télécharge à la compilation une bibliothèque native (20 à 60 Mo par
   plateforme) qu'il faut livrer dans les paquets Windows, Linux et macOS.
   Autre voie : un exécutable à part (`foniq-stem-worker`), comme le pont des
   plugins, pour qu'un manque de mémoire ou un plantage du modèle ne touche
   pas FONIQ.
2. **Préparer l'entrée** : rééchantillonner à la fréquence du modèle
   (44,1 kHz pour Demucs), normaliser, découper en segments qui se recouvrent
   quand le modèle fixe leur longueur.
3. **Recoller** les segments (fondu en recouvrement), dénormaliser, remettre
   à la fréquence du projet, donner l'ordre des stems du modèle (Demucs :
   drums, bass, other, vocals) aux pistes de FONIQ.
4. **Progression et annulation** : un modèle met de quelques secondes à
   plusieurs minutes selon la machine.
5. **Licences** : aucun poids n'est livré ; l'utilisateur fournit le sien
   (les poids de Demucs sont réservés à un usage scientifique, voir plus
   haut).

## Modèle ONNX : exécution dans `foniq-stem-worker` (02/12/2026)

Un exécutable à part, livré avec FONIQ dans tous les paquets, exécute le
modèle avec ONNX Runtime (crate `ort` 2.0.0-rc.15, MIT ou Apache-2.0, liée
statiquement : rien d'autre à livrer ; `DirectML.dll` n'est chargée que si
l'on active cet accélérateur). Un manque de mémoire ou un plantage du modèle
arrête ce processus, pas FONIQ, qui revient alors à la séparation intégrée et
le dit.

`foniq-stem-worker --model M.onnx --input mix.wav --output DIR` :

1. lit le clip (WAV 32 bits flottants écrit par FONIQ), le met en stéréo et à
   44,1 kHz ;
2. le normalise comme Demucs (moyenne et écart type du mono) ;
3. le coupe en segments de la longueur du modèle (343 980 échantillons pour
   htdemucs) qui se recouvrent d'un quart, les passe au modèle, les recolle
   avec des poids triangulaires ;
4. remet l'ordre de FONIQ (Demucs : drums, bass, other, vocals ; le modèle à
   six stems ajoute guitar et piano à Other), revient à la fréquence du clip ;
5. écrit `drums.wav`, `bass.wav`, `vocals.wav`, `other.wav` et affiche
   `progress 0.42` puis `done`.

Chaque stem garde un quart de la moyenne du mélange, pour que les quatre
redonnent le clip (Demucs en donne la totalité à chacun).

Vérifié avec un vrai modèle ONNX exécuté par ONNX Runtime (un petit modèle
qui copie le mélange dans quatre stems, écrit par les tests) : découpage,
recollage, 48 kHz aller-retour, fichiers écrits, appel depuis FONIQ, fichiers
temporaires effacés. Pas encore avec un vrai Demucs.

Modèle à essayer : HT-Demucs 4 stems converti par StemSplit,
[page](https://huggingface.co/StemSplitio/htdemucs-onnx),
[fichier fp16, 166 Mo](https://huggingface.co/StemSplitio/htdemucs-onnx/resolve/main/htdemucs_fp16weights.onnx).
Entrée `mix [1, 2, 343980]`, sortie `stems [1, 4, 2, 343980]`. La page
l'annonce sous licence MIT ; le mainteneur de Demucs a toutefois réservé les
poids d'origine à un usage scientifique (voir plus haut) : à vérifier avant
un usage commercial.

Pour un développeur : `FONIQ_STEM_WORKER` donne le chemin du worker quand il
n'est pas à côté de FONIQ (les exécutables de test sont rangés ailleurs).

## Mesure et processeurs sans AVX2 (05/12/2026)

L'ONNX Runtime que la crate `ort` télécharge par défaut est compilé pour
AVX2. Sur un processeur qui ne l'a pas, le worker s'arrêtait sur une
instruction illégale et FONIQ retombait sur la séparation intégrée. Le
worker vérifie maintenant AVX2 et dit quoi faire ; construit avec
`--no-default-features --features system-ort`, il charge l'ONNX Runtime du
système (`ORT_DYLIB_PATH`, sinon `libonnxruntime.so*` dans les dossiers de
bibliothèques usuels ; sous Debian, paquet `libonnxruntime1.21`).

Mesure sur 4 × 30 s de démos FONIQ dont les stems sont connus (batterie,
basse, autres ; pas de voix), SDR en dB :

| Méthode | Batterie | Basse | Autres | Moyenne | Temps pour 30 s |
|---|---|---|---|---|---|
| Séparation intégrée | 0,1 | 4,4 | 4,1 | 2,9 | 3,8 s |
| HT-Demucs (ONNX) | 14,4 | 11,6 | 6,4 | **10,8** | 35 s (CPU, 4 cœurs) |
| HT-Demucs + Wiener multicanal | 10,4 | 10,3 | 5,9 | 8,9 | + 1,9 s |
| idem + masques de la séparation intégrée | | | | 8,3 à 8,7 | |
| HT-Demucs + inversion stéréo moyennée | 14,4 | 11,6 | 6,4 | 10,8 | × 2 |

Conclusion : se servir du modèle pour « corriger » le calcul, ou du calcul
pour affiner le modèle, n'apporte rien ici : le modèle seul est meilleur de
8 dB, et tout mélange avec la séparation intégrée le dégrade. L'affinage a
été écrit, testé et retiré. Limites de la mesure : musique synthétique des
démos, pas de voix, pas d'écoute.

### Livraison (06/12/2026)

Les paquets contiennent l'ONNX Runtime de Microsoft, qui n'exige pas AVX2 :
à côté du worker (archives, AppImage, macOS, Windows) ou dans
`/usr/lib/foniq` (`.deb`). Le worker la cherche dans cet ordre :
`ORT_DYLIB_PATH`, `../lib/foniq`, son dossier, les dossiers système.
`scripts/fetch_onnxruntime.py` la récupère (roue PyPI de Microsoft, somme
SHA-256 fixée) avec sa licence MIT et ses mentions. Pour développer :
lancer ce script, ou installer `libonnxruntime` du système.
