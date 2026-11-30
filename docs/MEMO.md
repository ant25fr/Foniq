# Mémo du 30/11/2026

## Demande : emplacements de scan des plugins

Pouvoir donner, dans les réglages, des dossiers de scan en plus (Settings >
Plugins).

- La fonction existait déjà : « Extra folders », avec « Add folder » et
  « Remove ».
- Corrigé : les VST3 en un seul fichier sont trouvés sous Windows, et le scan
  repart après un changement de dossier. Non essayé dans l'application ; détail
  dans [BUGS.md](BUGS.md).

## Demandes : timestretch, `.fon`, nom foniq, CPU avec Kickstart

- Timestretch : champ « STRETCH % » (25 à 400) dans la rangée Warp du clip.
- Projets en `.fon` ; les anciens s'ouvrent toujours. Windows réserve aussi
  `.fon` à ses anciennes polices : un double-clic peut proposer le mauvais
  programme.
- `vibez` renommé en `foniq` dans le code ; réglages copiés, l'ancien dossier
  reste.
- Kickstart : la charge mesurée venait de l'attente entre l'application et le
  processus isolé, pas du plugin. Corrigé sous Windows ; mesures dans
  [BUGS.md](BUGS.md).
- À faire : relancer la tâche en échec de la version 0.9.0 (image macOS arm64),
  [run 46414708279](https://github.com/ant25fr/Vybe/actions/runs/46414708279).
- Rien n'est validé ni poussé, rien n'a été écouté.

## Demandes : étirement à la souris et copie de clips

- Arrange : poignée dans le coin inférieur droit d'un clip audio.
- Clip : bouton « TIMESTRETCH », liste des modèles, repère à glisser sur la
  forme d'onde.
- Copie : Ctrl + clic droit sur un clip (glisser, ou simple clic pour dupliquer
  à la suite). Dans le piano roll, le geste existant est Ctrl + glisser à
  gauche ; il marche aussi sur les clips.
- Consigne : pas de compilation en fin de session. Le hook
  `.claude/hooks/compile-on-stop.sh` compile tout de même à chaque arrêt.

---

# Mémo du 29/11/2026

## État à la fin de la journée

- Compilation du workspace, Clippy (les deux commandes de l'intégration continue)
  et contrôle du formatage réussis. La vérification des types pour macOS Apple
  Silicon date du premier envoi (49ccf52f).
- Tests : 3959 réussis, 4 ignorés, aucun échec.
- Le travail du jour est validé sur `main` en deux fois : 49ccf52f, puis la
  version 0.8.1 avec tout ce qui suit (la v0.8.0 reste telle quelle).
- Rien n'a été écouté par l'assistant. L'application n'a été vue que sur un
  affichage séparé (Xephyr), avec Odin2 pour les éditeurs de plugins.

## Après le premier envoi sur `main`

- Panneau des appareils porté à 440 px (graphes de Wavetable déformés à 320).
- Repos de Filter, Microshift, Pitch Shifter, Bitcrush, Duck, des effets VST3,
  et du souffle de l'Echo à l'arrêt.
- Intégration continue sous Rust 1.100 : Clippy corrigé (vérifié avec 1.100.1)
  et tests du pont réparés (module `vibez-plugin-host` retesté avec 1.100.1).
- Entrée dessinée sur la carte Duck ; vu-mètre de sortie à zones et crête
  tenue ; démos ouvertes comme de nouveaux projets (la démo réécrite a été
  remise d'aplomb, copie dans `target/demo-dnb.avant-correctif.vibez`).
- Exports : débit MP3, titre et artiste ; crête vraie et LRA ; Density du
  Maximizer avec anticipation ; repos VST3 affiné ; option d'un tampon de plus
  pour les plugins isolés.
- Enregistrement MIDI en direct (armement, pédale, rebranchement), section
  MIDI des réglages, appareils glissés sur le rack, aide au survol, charge CPU
  lissée.
- Quantization à l'enregistrement MIDI (bouton Q, grille) ; la barre de
  contrôle passe sur une rangée à partir de 1700 px.
- Au 29/11, aucune entrée MIDI n'était activée dans les réglages : activer le
  clavier dans Settings > MIDI.
- v0.8.1 publiée le 29/11 avec sept paquets, images macOS comprises ; le site
  est en ligne. À faire : trouver l'échec des tests macOS dans l'intégration
  continue. Les téléchargements macOS sont ajoutés au site et les commandes du
  projet sont rassemblées dans `COMMANDES.md` (envoyés : 11763733).
- Échec des tests sur GitHub trouvé (barre de contrôle et police de la
  machine) et corrigé, puis envoyé (7bbaa18c) : les tests Linux passent, un test
  Windows échoue encore (journal à lire).
- Site : instruments, effets et nouvelles captures prêts en local, à envoyer ; ce
  envoi relancera aussi la publication.

## Fonctions ajoutées

- Panneau des appareils à hauteur fixe dans toutes les vues.
- Voies Chance et Repeats sous le piano roll ; « No scale » par clip ; saisie
  pas à pas au clavier d'ordinateur.
- Saut vers un repère calé sur la mesure ou le temps ; raccourcis des repères.
- Dithering des exports au choix ; repères, tempo et signatures dans
  DAWproject.
- Réglage « Output periods » de la sortie sous Linux ; compte exact des
  coupures ALSA.
- Pont des plugins : paramètres de l'éditeur relus, plus de canaux et
  d'entrées, temps réel par rtkit, plugin trop lent signalé sur sa carte.

## Corrections principales

- Automation reprise à la main, annulation de la tonalité, rafraîchissement des
  LFO, fichiers déposés ensemble.
- Charge CPU : sections, EQ, puis repos des instruments, de la plupart des
  effets et des plugins CLAP au silence. Sur le drop de la démo, l'application
  affiche 48 % au lieu d'environ 75 %.
- Éditeurs de plugins : fond noir en mode isolé, arrêt ou éditeur vide hors
  isolation.
- Molette vers le bas qui avance, comme dans Live ; dossiers surveillés même
  sans instance inotify libre.
- Petits écrans, renommage, follow actions.
- Distribution : liens vers `ant25fr/Vybe`, erreurs de compilation macOS,
  publication du site, identifiant macOS `io.github.ant25fr.vybe`.

## Organisation

- Une copie de CPAL 0.16, modifiée pour compter les coupures, est dans
  `third_party/cpal-alsa` (voir son `VENDORED.md`). `third_party/cpal` est une
  autre version, que rien n'utilise.
- La cible Rust `aarch64-apple-darwin` et les bibliothèques macOS du
  `Cargo.lock` ont été téléchargées sur ce poste.
- La démo Drum and Bass a été remise dans sa version d'origine.

## À savoir avant de reprendre

- Le site n'est pas en ligne : activer GitHub Pages (source : GitHub Actions),
  puis pousser les changements.
- La v0.8.0 publiée n'a pas d'image macOS ; la correction n'est confirmée que
  par une vérification de types.
- La probabilité tire désormais le même résultat à chaque écoute d'un passage.
- Le détail des essais et des limites est dans [BUGS.md](BUGS.md).

## Pistes pour la suite

- Essayer sur le bureau réel : éditeurs de plugins, panneau des appareils,
  molette, saisie pas à pas.
- Écouter les sauts calés, le dither « Shaped » et une sortie à 1 période.
- Repos de Filter, Microshift, Pitch Shifter, Bitcrush, Duck et des VST3 ;
  coût de l'interface sur le bureau réel.
- Barre de contrôle sur une rangée sous 1600 px.

---

# Mémo du 28/11/2026

## État à la fin de la journée

- Compilation du workspace, Clippy (les deux commandes de l'intégration continue)
  et contrôle du formatage réussis.
- Tests : 3825 réussis, 4 ignorés, 1 échec. Le test qui échoue surveille des
  dossiers et s'arrête sur « Too many open files » : le poste atteint sa limite
  de 128 instances inotify.
- **Rien n'est validé dans git.**
- Rien n'a été écouté par l'assistant. L'application n'a été vue que sur un
  affichage séparé.

## Fonctions ajoutées

- Effet **Spyglass** : analyseur qui laisse le son intact et affiche loudness,
  crête, balance, équilibre gauche/droite, corrélation et spectre en cinq vues
  (tiers d'octave, octaves, courbe, crêtes maintenues, spectrogramme).
- Démo **Drum and Bass** « Event Horizon » (`assets/demo-dnb.vibez`, 172 BPM,
  fa phrygien, 2 min 25), avec les instruments et effets intégrés ; générateur
  `crates/vibez-ui/examples/make_dnb_demo.rs`. Ajoutée aux paquets.
- Témoins d'écrêtage sur le mixeur, les en-têtes de piste et de groupe, la barre
  de contrôle et les vumètres des appareils.
- Molette dans Arrange : elle fait défiler les pistes aussi sur les voies ;
  Maj + molette avance dans le morceau ; Ctrl + molette zoome.

## Corrections principales

- Cinq séries de cinq bugs : follow actions, molette et double-clic des potards
  et faders, warp et découpe, panoramique au-delà de deux canaux, pont des
  plugins, sections de Perform, reprise d'automation, glissements de gain et
  fondu du solo.
- L'export, les stems, le freeze et le bounce respectent une courbe reprise à la
  main.
- La tâche Clippy de l'intégration continue passe.
- La piste Drums de la première démo n'est plus muette.

## Vérifications et recherche de bugs

Les vérifications possibles du chapitre 2 de [BUGS.md](BUGS.md) ont été faites
(thèmes, groupes, échelles, éditeurs de plugins, exports, coupures audio) et les
défauts trouvés y sont notés.

## À savoir avant de reprendre

- La démo Drum and Bass avait été réenregistrée depuis l'application avec une
  piste « MIDI 12 » : elle a été régénérée. Pour la modifier, l'enregistrer sous
  un autre nom.
- Sur ce poste, la démo Drum and Bass tient à environ 75 % de charge audio dans
  les drops.
- Clippy est vérifié en 0.1.93 ; une version plus récente peut en demander plus.

## Pistes pour la suite

- Affichage à 150 % et en 1280 × 800 (Perform, follow actions, piano roll).
- Durée de l'aperçu sous automation du tempo, bouton RE-ENABLE illisible,
  signalement d'une courbe suspendue.
- Vumètres linéaires des en-têtes, lignes vides des groupes dans les sends.
- Décider du sens de la molette sur la timeline (inverse de Live aujourd'hui).
- Écoute de la démo, de Spyglass et des effets récents.

# Mémo du 27/11/2026

Résumé de la journée de travail. Le détail de chaque correction est dans
[BUGS.md](BUGS.md), les priorités dans [PRIORITES.md](PRIORITES.md) et les choix
techniques dans [ARCHITECTURE.md](ARCHITECTURE.md).

## État à la fin de la journée

- Compilation du workspace réussie.
- Tests : 3776 réussis, 4 ignorés, aucun échec (dernier lancement complet).
- **Rien n'est validé dans git.** `git status` liste beaucoup plus de fichiers que
  ceux réellement modifiés : les fins de ligne en expliquent la différence.
  `git diff --ignore-space-at-eol` montre les vrais changements.
- Trois avertissements de compilation subsistent hors des tests : un `mut`
  inutile dans `vibez-project/src/dawproject.rs`, une méthode inutilisée
  (`wheel_action_for`) dans `vibez-ui/src/shortcuts.rs`, et la collision de noms
  des binaires `vibez-plugin-bridge` et `vibez-plugin-scan`.
- Rien n'a été écouté. L'application n'a été vue que sur un affichage séparé.

## Fonctions ajoutées

### Arrangement et saisie

- Probabilité et répétitions par note.
- Repères d'arrangement, déplaçables à la souris.
- Tonalité du projet.
- Saisie des notes pas à pas.
- Inversion d'un clip audio : menu contextuel et bouton REVERSE de l'éditeur.
- Pistes d'un groupe encadrées dans Arrange.
- Un import posé sur un clip remplace la partie recouverte.

### Effets et instruments

- Effets Tape, Exciter, Microshift, Duck et Maximizer.
- Instrument Analog Drums.
- La molette de hauteur agit sur le Drum Rack.
- Dans Perform, les pads d'Analog Drums portent le nom de leur élément.

### Mixage et export

- Mesure LUFS sur la tranche du master (momentanée, court terme, intégrée).
- Export du mixage et des stems en WAV, FLAC ou MP3 (320 kbit/s, avec titre).
- Dithering des exports WAV et FLAC en 16 et 24 bits.
- Les exports MIDI et DAWproject écrivent les répétitions de notes.

## Corrections principales

### Audio et moteur

- Coupures ALSA (« underrun ») : la sortie retient deux périodes au lieu d'une.
- Compensation de latence suivie sous automation du tempo, y compris pour les
  appareils retardés, les clips gelés et les notes jouées en direct.
- Plus d'allocation de Plucked String sur le thread audio ; des tests surveillent
  les effets et instruments intégrés.
- Un send repris à la main ne suit plus son automation.

### Plugins

- Pont réécrit : audio, notes et paramètres par mémoire partagée, sans verrou ni
  allocation sur le thread audio, avec une attente bornée.
- Les plugins en retard se partagent le temps restant du rappel audio.
- Avec Odin2 : activation en double et ouverture de l'éditeur ne coupent plus le
  pont.
- Les erreurs X sont ignorées, un redémarrage demandé par un plugin est effectué,
  et le plugin est détruit avant la sortie du pont.

### Interface

- Valeurs de nouveau visibles sous les potards.
- Thème Porcelain et texte des thèmes clairs plus lisibles.
- Défauts du navigateur, du menu contextuel des clips, de la barre de contrôle,
  des vumètres et des faders du mixeur.
- Plusieurs séries de bugs de BUGS.md : racks, follow actions, warp, prises,
  autosauvegarde, bounce et freeze en 32 bits flottant.

## Organisation

- Hook de fin de session réparé, `.gitattributes` ajouté.
- BUGS.md réorganisé ; nouvelles idées de PRIORITES.md relevées sur le site de
  Sandyne.
- Dépendances ajoutées : `memmap2`, `flacenc` (Apache-2.0), `mp3lame-encoder`
  (LAME, LGPL). `Cargo.lock` a aussi fait monter quelques versions, surtout des
  dépendances web et Redox.
- Question sur Basedrop et Manguebyte : la gestion actuelle de la mémoire audio a
  été conservée.

## À savoir avant de reprendre

- La taille de tampon choisie est maintenant une période sur deux sous Linux : à
  512, la latence de sortie passe d'environ 12 à 23 ms. Choisir 256 redonne
  l'ancienne latence, avec l'ancienne marge.
- Les coupures ont été mesurées avec un rappel audio chargé artificiellement.
  **Il reste à confirmer qu'elles ont disparu avec un vrai projet.**
- Constaté sur la machine, sans modification : PipeWire a un quantum forcé à 256,
  et `fluidsynth` accumulait aussi des erreurs sur la sortie HDMI.
- Odin2 a été installé dans la journée : des tests jusque-là sautés s'exécutent.

## Pistes pour la suite

- Les huit bugs ouverts de la console de mixage (voir BUGS.md), surtout les
  craquements possibles au mouvement d'un fader ou d'un send, le solo sans fondu
  et le fader automatisé impossible à reprendre à la main.
- Dans une section, les fichiers déposés ensemble restent empilés.
- Liens du README, du site et de l'installateur vers le dépôt d'origine, à changer
  quand `ant25fr/Vybe` publiera ses versions.
- Essais à faire à l'oreille et à la souris : liste « À vérifier dans
  l'application » de BUGS.md.
- Proposé sans réponse : définir `vibez` comme binaire par défaut, pour que
  `cargo run` suffise. En attendant :

```bash
cargo run --bin vibez
```
