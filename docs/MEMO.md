# Mémo du 02/12/2026

## Demande : version 1.0.0, images de GitHub et CI macOS

- CI macOS : les tâches étaient annulées parce que GitHub ne trouvait pas de
  machine Apple Silicon (« not acquired by Runner », capacité arm64). Les
  tâches passent sur `macos-15-intel` ; le paquet Apple Silicon est compilé
  pour `aarch64-apple-darwin` sur cette machine Intel. Non vérifié avant
  l'envoi : la CI le dira.
- Images du README refaites depuis les démos (Perform en vue Session, Arrange
  avec Vinyl et Cabinet, Mix avec le Visual Mix). La vignette de la vidéo
  reste celle de la v0.6.0, et les images du site ne sont pas refaites.
- Version 1.0.0, validée, étiquetée `v1.0.0` et envoyée.

## Demande : retours sur le Browser, le Cabinet, le Visual Mix et le rack

- Panneau des appareils : il était redevenu redimensionnable après Visual
  Mix, par erreur de ma part. Hauteur fixe de 320 px rétablie partout.
- Browser : Samples aligné ; FX sans plugins ; Plugins > Instruments et Effects.
- Cabinet : micro vu de face devant le haut-parleur.
- Visual Mix : couleurs des pistes, mire en pointillés et valeurs (dB, L/R)
  de la piste choisie ou déplacée.
- Effect Rack : même barre que les autres appareils (liste des racks
  enregistrés, flèches, dossier, disquette).
- Compilation après nettoyage, 4190 tests réussis (4 ignorés), Clippy et
  format passent.

## Demande : cartes, rack, Samples, Visual Mix, clips d'automation, vue

- Cartes dessinées : Vocoder (bancs de filtres, comme Live), Cabinet (baffle
  d'ampli, micro selon Mic Position et Distance), Vinyl (disque qui tourne
  avec la lecture, bras, poussières). Plucked String : manche en bois, cordes
  et frettes, potards par groupes.
- Carte groupe : l'Effect Rack (on y glisse déjà des appareils) s'enregistre
  avec Save Rack dans le dossier `racks` des réglages ; Add Rack ou Browser >
  FX l'ajoute à n'importe quelle piste.
- Browser : Library > Samples remplace Local et All Roots, avec
  `assets/sample`. Ces samples ne sont pas ajoutés aux paquets de version
  (licence à vérifier).
- Visual Mix : molette pour zoomer autour du pointeur, glisser le fond,
  double-clic pour tout revoir.
- Clips d'automation dans Arrange dessinés comme des clips MIDI (ils
  existaient déjà, Maj + glisser en haut d'une voie).
- Un projet s'ouvre dans la vue où il a été enregistré.
- Corrigé au passage : traits droits invisibles en rendu logiciel.
- Vérifié avec la demande suivante (voir plus haut).

## Demande : bugs signalés, priorités 35 et 40, presets, limites

- Curseurs figés dans Perform après un tempo changé puis remis : corrigé (avec
  une latence sur le master, l'historique des positions gardait l'ancien
  tempo).
- Souffle après la lecture sous Linux : cause probable trouvée et corrigée,
  l'Echo usé entretenait son souffle sans jamais se reposer. À confirmer à
  l'oreille.
- Priorité 35 : Vocoder, Cabinet, Vinyl ; Velocity et Humanize dans la carte
  MIDI Effects. Priorité 40 : onglet « Visual Mix » sous le mixeur de Mix.
- Molette sur le BPM (1 BPM par cran), noms tournés des cartes repliées,
  environ 200 presets de plus, MP3 V0/V2, Re-Pitch comme Live, carte MIDI
  Effects repliable, étirement et sauvegarde en arrière-plan sûrs.
- Référence suivie : Vocoder, Velocity, Vinyl Distortion et Cabinet de Live ;
  le mixeur visuel n'a pas d'équivalent dans Live ni Bitwig.
- Compilation après nettoyage, 4179 tests réussis (4 ignorés), Clippy et
  format passent. L'antivirus supprimait une bibliothèque compilée dans
  `foniq-repo` : exclusion ajoutée par vous.
- **Rien n'a été essayé à la souris ni écouté.** Non validé dans git.

# Mémo du 01/12/2026

## Demande : point 34 des priorités, puis ses limites

- Écran d'accueil au démarrage, sauf si un projet est ouvert avec
  l'application ; « Show at startup » le coupe, File > New Project le
  rouvre.
- Modèles : Empty, Beat, Drum and Bass, Recording, Live set ; File > Save as
  Template demande un nom et garde le projet ouvert comme modèle personnel.
  Un modèle ouvre un projet sans nom.
- Limites levées : renommage dans l'écran, modèle par défaut au démarrage,
  aperçu au survol, raccourcis bloqués derrière l'écran et About.
- Référence suivie : modèles, « Save as Template » et modèle par défaut
  d'Ableton Live et Bitwig, écran de départ à deux colonnes comme le Hub de
  Cubase. Écart : l'aperçu au survol est un simple résumé en texte.
- 2291 tests de l'interface et Clippy passent. Pas de compilation de fin de
  session, à votre demande. **Rien n'a été essayé à la souris.** Non validé
  dans git.

## Demande : une démo de plus, grosses basses et mélodie

- « Northern Signal » (`assets/demo-anthem.foniq`, 174 BPM, fa dièse mineur,
  128 mesures) : thème de huit mesures au clavier puis au lead, arpèges et
  cordes, sur un sub, une basse rebondissante, une basse « parlante » et un
  reese réunis dans un groupe. Générateur : `make_anthem_demo`.
- Repères tirés de pages publiques, non d'une écoute : basses très travaillées
  et sombres (Black Sun Empire), mélodies, accroches et drops puissants
  (Metrik), écriture mélodique et cinématique (Camo & Krooked), jump-up
  rebondissant (Turno). Composition originale, rien repris de leurs morceaux.
- Sous 120 Hz, le drop dépasse les autres démos (-10,7 dB contre -11,9 à
  -12,9) ; niveau -9,5 à -10,2 dB RMS. À écouter.
- Les démos « Black Furnace » sont gardées.

## Demandes : démos plus sombres, dépôt renommé, bugs, compilation et envoi

- Démos réécrites sous le titre « Black Furnace » : mi phrygien, basses en
  salves, batterie saturée, nappes graves et accords dissonants. Niveau du drop
  à -10,3 dB RMS (-12 auparavant), grosse caisse et caisse claire à -14,7 dB
  (-18,9). À écouter.
- Dépôt : <https://github.com/ant25fr/Foniq> ; liens et dépôt distant à jour.
- Bugs corrigés : voir [BUGS.md](BUGS.md).
- CI de `0f2d6a1d` : tests Windows et Linux réussis, une tâche macOS arm64
  annulée faute d'exécuteur.

## Demandes : tempo en lecture, groupes et sends, scènes, petite fenêtre

Faits ; détail et limites dans [BUGS.md](BUGS.md). Le moteur change de tempo
pendant la lecture des clips. Tests du workspace : 4126 réussis, 4 ignorés ;
Clippy et format passent. Pas de compilation de fin de session.
**Rien n'a été essayé à la souris ni écouté.**

## Demandes : découpe logicielle, retours dans Perform, limites, mixeur, démos

Faits ; détail et limites dans [BUGS.md](BUGS.md). Démo « Basement Pressure »
(174 BPM, do mineur) : composition originale en drum and bass jump-up, le genre
du morceau d'Andy C indiqué, sans rien en reprendre (il n'a pas été écouté) ;
générateur `make_jump_up_demo`. Tests de `foniq-ui` (2256) et `foniq-project`
passent, Clippy aussi. Pas de compilation de fin de session. **Rien n'a été
essayé à la souris ni écouté.**

## Demandes : vue Clips comme la Session de Live, chapitre 2 de BUGS.md

Faits ; détail et limites dans [BUGS.md](BUGS.md). Vos annotations du
chapitre 2 y sont reprises. Mise en page jugée sur des images produites hors
écran. Pas de compilation de fin de session, à votre demande ; 2245 tests de
l'interface et Clippy passent. **Rien n'a été essayé à la souris ni écouté.**

## Retour de CI : test du pont des plugins

Corrigé (notes coincées quand la file d'un plugin déborde). La CI doit le
confirmer.

## Demande : redimensionner une voie d'automation en hauteur

Le bas de l'en-tête de la voie se tire désormais, en plus du bas de la courbe.
**Non essayé à la souris.**

## Demandes : Perform en Clips, trois bugs, priorités 29 et 39, aide au survol

Faits ; détail et limites dans [BUGS.md](BUGS.md). Un projet à Sections s'ouvre
en Clips (une rangée par Section) et garde ses Sections dans le fichier.
**Rien n'a été essayé à la souris ni écouté.** Dernière vérification : 4092
tests réussis, 4 ignorés ; Clippy et formatage réussis.

## Demande : points 48, 49 et 50 des priorités

Faits, voir [PRIORITES.md](PRIORITES.md). Le décompte est calé à l'échantillon
dans le moteur et se règle dans Settings > MIDI (aucun par défaut). Les cartes se
replient au double-clic sur leur titre. **Ni écoutés ni essayés à la souris.**

## Demandes : état du travail en attente, ménage, limites et vérifications

- Le travail du 30/11 au soir était entier : formatage, Clippy et 4056 tests réussis, 4 ignorés, avant tout changement.
- Ménage `vibez` fait (détail dans [BUGS.md](BUGS.md)). Hors dépôt, non touchés :
  `%APPDATA%\vibez` (anciens réglages, déjà copiés) et des dossiers `vibez*` du
  dossier temporaire.
- Limites : cinq défauts ou limites corrigés. **Les autres limites du chapitre 3
  restent** : choix de conception, limites de format ou fonctions entières.
- Vérifications du chapitre 2 : celles possibles sans interface ni écoute.
- Dernière vérification : 4070 tests réussis, 4 ignorés ; Clippy et
  formatage réussis.

## À faire

- Écouter les démos « Black Furnace » et essayer Perform à la souris (liste au
  chapitre 2 de [BUGS.md](BUGS.md)).
- Relancer la tâche macOS arm64 de la version 0.9.0 : le site en dépend.
- Le skill « Conception -instrument-effet-dsp » demande des courbes à points
  éditables à la souris : les appareils existants n'ont pas été passés en revue.

---

# Mémo du 30/11/2026

## Demandes : ordre des effets, limites et contrôles du chapitre 2

- Un effet se glisse par son en-tête ; dans l'Effect Rack, par son nom. Échap
  annule.
- Limites levées : Échap pendant un glisser, Ctrl+T et Ctrl+Maj+T sous la piste
  sélectionnée, projet marqué modifié quand l'armement change. **La grande
  majorité des limites du chapitre 3 reste** : choix de conception, limites de
  format ou fonctions entières (contrôleurs MIDI enregistrés, décompte, plugins
  dans les racks, multibande du Duck…). À décider : lesquelles traiter.
- Non fait volontairement : désactiver la transposition en Re-Pitch (comme Live)
  changerait le son de projets déjà enregistrés.
- Contrôles du chapitre 2 faits en partie, à l'écran : liste dans
  [BUGS.md](BUGS.md). Rien n'a été écouté ; Windows, macOS, matériel MIDI et
  boîtes de fichiers restent.
- Les deux anciens fichiers `vibez-plugin-*.rs` de `src/bin` ont été supprimés :
  `cargo build --workspace` réussit de nouveau.
- Dernière vérification : 4057 tests réussis, 4 ignorés, aucun échec sur tout le
  workspace ; Clippy et formatage réussis, après nettoyage de `target`.
- Restent d'avant le renommage, non suivis par git et sans effet sur la
  compilation : `crates/vibez-*`, `assets/icon/vibez*`,
  `assets/linux/vibez.desktop`, `packaging/windows/vibez.iss`.
- Non validé dans git.

## Demandes : place des nouvelles pistes et déplacement à la souris

- Clic droit sur la ligne d'une piste, « Add Audio Track » ou « Add MIDI
  Track » : la piste arrive juste dessous, dans le même groupe. Sous la dernière
  piste et avec Ctrl+T, elle va en bas.
- Glisser un en-tête (nom compris) : moitié haute d'une ligne pour passer
  au-dessus, moitié basse pour passer dessous ; sur un groupe, le bord haut place
  avant lui, le reste fait entrer dedans. Lâcher hors de la liste annule.
- Essayé à la souris sur un affichage séparé (trois pistes, sans groupe) ; les
  groupes ne sont couverts que par les tests.
- Dernière vérification : 4049 tests réussis, 4 ignorés, aucun échec ; Clippy
  (les deux commandes de l'intégration continue, sans le paquet racine) et
  formatage réussis. Le dossier `target` a été nettoyé avant la compilation.
- **Non validé dans git.**
- Repéré, non corrigé : annuler un déplacement de piste recharge les plugins.
  Détail dans [BUGS.md](BUGS.md).

## État à la fin de la journée

- Poussé sur `main` jusqu'à `d48bce73`.
- **Pas encore validé** : projets en `.foniq`, correction du plantage à
  l'étirement et ce mémo.
- Dernière vérification : 4040 tests réussis, 4 ignorés, aucun échec ; Clippy
  (les deux commandes de l'intégration continue) et formatage réussis. Pas de
  release compilée depuis ces changements.
- Rien n'a été écouté ni essayé à la souris ou avec un clavier MIDI par
  l'assistant.
- GitHub : la
  [CI de `d48bce73`](https://github.com/ant25fr/Foniq/actions/runs/46466860128)
  et la
  [version 0.9.0](https://github.com/ant25fr/Foniq/actions/runs/46414708279)
  (troisième essai) sont en échec, les tâches macOS arm64 annulées faute
  d'exécuteur ; les autres tâches ont réussi. Le site n'est donc pas publié et
  affiche encore « vibez ».

## À faire

- Valider et pousser les changements en attente.
- Relancer plus tard les tâches macOS (« Re-run failed jobs »).
- À décider : rendre l'étirement au-delà du double reproductible (copie de la
  bibliothèque dans `third_party/`, avec une graine fixe).
- Essayer dans l'application : liste au chapitre 2 de [BUGS.md](BUGS.md),
  surtout le plugin Kickstart, les poignées d'étirement, le clavier
  d'ordinateur et l'export DAWproject relu par Bitwig.
- Tourner une nouvelle vidéo : celle du site montre la v0.6.0.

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
  [run 46414708279](https://github.com/ant25fr/Foniq/actions/runs/46414708279).
- Validé et poussé depuis (`bbf7abc5`) ; l'extension a changé, voir plus bas.

## Demandes : étirement à la souris et copie de clips

- Arrange : poignée dans le coin inférieur droit d'un clip audio.
- Clip : bouton « TIMESTRETCH », liste des modèles, repère à glisser sur la
  forme d'onde.
- Copie : Ctrl + clic droit sur un clip (glisser, ou simple clic pour dupliquer
  à la suite). Dans le piano roll, le geste existant est Ctrl + glisser à
  gauche ; il marche aussi sur les clips.
- Consigne : pas de compilation en fin de session. Le hook
  `.claude/hooks/compile-on-stop.sh` compile tout de même à chaque arrêt.

## Demandes : réglage des raccourcis, recherche et correction de bugs

- Les deux gestes de copie d'un clip se réassignent dans Settings > Shortcuts
  (Ctrl ou Alt avec un bouton de souris).
- Recherche dans l'application, par sondages, consignée dans
  [BUGS.md](BUGS.md), puis corrigée groupe par groupe :
  - perte de travail : question avant d'ouvrir ou de créer un projet,
    préférences illisibles mises de côté (`*.rejected`), écritures qui ne
    tronquent plus les fichiers, confirmation avant de remplacer un kit ;
  - quantification audio et « Re-warp all » ;
  - exports DAWproject (les clips traités sont rendus en WAV) et MIDI (tempo et
    signatures) ;
  - liaisons MIDI d'une piste supprimée, tempo hors limites, tests qui
    touchaient les vrais réglages.
- README et textes du site mis à jour ; une trace est gardée si les tests
  Windows plantent sur GitHub.

## Demandes : MIDI et suite du renommage

- Clavier d'ordinateur comme clavier MIDI (Ctrl+Alt+K), overdub, prise dessinée
  pendant l'enregistrement, décalage d'enregistrement réglable, piste armée
  gardée dans le projet.
- Vibrato par la molette de modulation et l'aftertouch, sur les instruments
  intégrés seulement.
- Corrigés : pédale restée enfoncée pendant le MIDI learn, saisie pas à pas
  bloquée après un débranchement, quelques autres.
- Restent : contrôleurs non enregistrés, plugins sans molette, pas de décompte,
  une seule piste armée.
- `vibez` ne subsiste que pour lire les anciens projets et réglages, remplacer
  les anciennes installations et dans l'historique. Le dépôt GitHub s'appelle
  toujours « Vybe ».

## Plantage à l'étirement

Un son très court étiré ou transposé pouvait fermer l'application : corrigé.
Reste que l'étirement au-delà du double n'est pas reproductible (voir
[BUGS.md](BUGS.md)).

## Demande : seconde démo Drum and Bass

`assets/demo-liquid.foniq` (« Skyline Drift »), composition originale dans
l'esprit énergique et mélodique de « Gravity » de Metrik, avec les seuls
instruments intégrés. À écouter ; pas encore validée.

## Extension des projets : `.foniq`

`.fon` est abandonnée (polices Windows) ; les fichiers déjà enregistrés sous
ce nom s'ouvrent toujours.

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
- Distribution : liens vers `ant25fr/Foniq`, erreurs de compilation macOS,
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
  quand `ant25fr/Foniq` publiera ses versions.
- Essais à faire à l'oreille et à la souris : liste « À vérifier dans
  l'application » de BUGS.md.
- Proposé sans réponse : définir `vibez` comme binaire par défaut, pour que
  `cargo run` suffise. En attendant :

```bash
cargo run --bin vibez
```
