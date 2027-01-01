# Mémo du 03/12/2026

## Demande : vingt bugs de plus, troisième série (29/12/2026)

À connaître : MP3 et Ogg sont lus sans le silence de l'encodeur (`file_io::gapless`) ; `EngineTrack::hardware_controllers` suit ce que le port MIDI a reçu ; les zones de Sampler au fichier disparu sont dans `ProjectTrack::missing_zones` (donc dans l'annulation), plus dans `ProjectState` ; les coupes et les places de zones s'annulent sans reconstruction (`same_channels.rs`, `control_swap.rs`) ; « Missing Files » passe par `domains/missing_files.rs::for_each_device_source` : tout nouvel appareil qui nomme un fichier s'y ajoute. Les fichiers `app/views_perform*.rs` (sauf `_header`) et `domains/perform_tests.rs` ne sont pas compilés. Détail : `BUGS.md`, historique du 29/12/2026 (troisième série).

## Demande : vingt autres bugs (29/12/2026)

Pour un réglage qui doit glisser : `Glide` (niveau, mélange), `Sweep` (fréquence), `GlidingCut` (coupe-bas/haut avec fondu), tous dans `foniq-dsp/src/glide.rs` ; `Times::follow` (sustain d'une note tenue) ; `SamplerVoice::jump` (la tête de lecture saute, fondu de 2 ms) ; bypass du moteur : `mixer/effect_slot.rs::WetSwitch`, partagé par le graphe et les chaînes parallèles. Ligne de commande : `CommandError::NotAMidiTrack`. Import Ableton : `Speaker` est la coupure de piste, `On` celle du mixeur ; les envois vers les retours ne sont pas lus (limite). Détail : `BUGS.md`, historique du 29/12/2026 (suite).

## Demande : fuzz de nuit et vingt bugs (29/12/2026)

Fuzz de nuit : les journaux GitHub demandent une connexion ; les tâches se rejouent ici avec `FONIQ_FUZZ_FIRST=<graine> FONIQ_FUZZ_SEEDS=1` (`FONIQ_FUZZ_TRACE=1` pour la suite des messages). La graine du jour vaut jours depuis 1970 × 1 000 000 + 1. Nouveautés à connaître : `foniq-dsp/src/glide.rs` (tout réglage de niveau ou de mélange passe par `Glide`) ; `foniq-instruments/src/velocity.rs` (vélocité d'une voix) ; rack, paramètres intérieurs à partir de 100 adressés à partir de `WIDE_BASE` (`foniq-core/src/rack.rs`) ; `GeneratorSettings::bar_beats` ; `CommandError::TempoLocked`. Détail : `BUGS.md`, historique du 29/12/2026.

## Demande : agents, manuel, effet Distortion (26/12/2026)

`foniq-dsp/src/distortion.rs` : cinq courbes à 4x (`oversampled.rs`), Tight avant, Tone après, latence de `LATENCY_SAMPLES`. Carte : `widgets/distortion_display.rs` (points à glisser : Drive et Bias sur la courbe, Tight et Tone sur la réponse), une couleur par type. Drive et Saturator restent la saturation douce. Constats des agents restants : `BUGS.md`.

## Demande : formes d'automation, Key Match, cartes Gain et Cabinet (26/12/2026)

Formes de dessin : `domains/automation/shapes.rs` (Libre, Ligne, Sinus, Carré ; période = temps de la grille affichée ; référence : outil ligne de Cubase). Pré-écoute arrêtée au dépôt sur Arrange ou Perform (`app/media_import.rs`). Step Sequencer : lignes de mesure et de temps. Gain : `widgets/gain_device.rs` en couleur. Cabinet : `widgets/cabinet_picture.rs`, micro non dessiné (plus de glisser à la souris, les potards restent). Key Match : `foniq-dsp/src/key_match.rs` ; il analyse lui-même la piste branchée en sidechain (pas besoin d'un Key Finder là-bas) ; Notes (correction par période) ou Transpose (grains). 40 ms de latence.

## Demande : clap, vélocité, agents, manuel, traduction (26/12/2026)

`CLAP_DECAY` (param 44, `analog_drums::upgrade_params` pour les anciens projets). `theme::velocity_color` : piano roll, barre de vélocité, Step Sequencer. Menu Édition et aide des zones traduits (`area-help-*`, `edit-*`). Manuel : cartes d'appareils recapturées, section 10.4, vélocité, Step Sequencer ; captures refaites par `crates/foniq-ui/examples/make_manual_shots.rs` puis `scripts/manual_shots.py` (Xephyr ; les coordonnées de clic sont en dur). La couverture indique encore « Version 1.2 » (image). Bugs restants : `BUGS.md`, « Trouvés le 26/12/2026 ».

## Demande : un Sampler proche de celui de Bitwig (22/12/2026)

Première étape faite, l'interface seule : `widgets/sampler_console.rs` (carte d'au moins 960 × 200 ; courbes à partir de 300 de haut), aucun changement moteur ni format de projet. Étapes restantes proposées, dans l'ordre : (1) enveloppe AHDSR et gain en dB (**fait le 22/12/2026** : `param::HOLD` 35 et `param::GAIN` 36, ajoutés à la fin, neutres par défaut ; `Times::with_hold` ; Gain hors des presets, car propre à l'échantillon) ; (2) tranches (**fait le 22/12/2026** : `sampler_slices.rs`, params 37 à 39 ; la carte d'attaques n'est pas enregistrée dans le projet, elle se recalcule au chargement ; référence : Simpler de Live, à la note Root au lieu de C1) ; (3) time-stretch avec vitesse indépendante de la hauteur (**fait le 22/12/2026** : params 40 à 42, grains dans `sampler_voice.rs` ; signalsmith-stretch écarté, faute d'avoir vérifié qu'il ne bloque pas le thread audio) ; (4) granulaire et Freeze (**fait le 22/12/2026** : params 43 à 45, page « Grains » ; couleurs de section dans `sampler_device.rs::section_hue` ; `widgets/drag_value.rs` pour glisser une valeur) ; (5) détection de hauteur et de tempo, éditeur de zones (**fait le 22/12/2026**, avec Density et Zero-X : params 46 et 47, `sampler_detect.rs`, `sampler_zero.rs`, `widgets/zone_map.rs`). Chaque étape moteur : sans allocation sur le thread audio, champs de projet optionnels, fuzz étendu. Référence : https://www.bitwig.com/sampler/ (comportements seulement, aucune ressource reprise).

## Demande : volume du Sampler, tests et fuzz (22/12/2026)

Le réglage existait (`param::VOLUME`) ; la carte ne lui donnait un potard que sur les largeurs compactes. `widgets/sampler_device.rs` : `envelope_knobs` l'ajoute sous l'enveloppe d'amplitude partout, `header_values` ne le répète dans l'en-tête que si les sections sont masquées. Tests : `foniq-instruments/src/sampler_behaviour_tests.rs` et `sampler_fuzz_tests.rs` (`FONIQ_FUZZ_SEEDS`, `FONIQ_FUZZ_FIRST`). Trois limites d'import levées : solo et groupes des `.als` (un groupe n'est rejoint que s'il est listé avant, donc pas de boucle), signatures des fichiers MIDI (`MidiFile::read_signatures`).

## Demande : gigue des notes MIDI matérielles, notes-off perdues (17/12/2026)

Audit du chemin MIDI -> moteur : les touches du clavier matériel passaient déjà par une file directe (`live_midi.rs`), mais le moteur les jouait toutes à l'échantillon 0 du bloc suivant (0 à 1 bloc de gigue, `Instant` d'arrivée ignoré). Maintenant : `LiveClock` (moteur, `live_midi.rs`) publie le début de chaque bloc (`process_block`, après la lecture des touches) ; le thread du pilote date chaque touche (`LiveNote::frame`, `DirectMidi::play_now`) ; le moteur la met dans `EngineTrack::live_incoming` puis `live_notes` (`RoutedNotes`, comme l'audition) et les trois rendus (lot, image par image, arrêt) la jouent à son image, soit un retard constant d'un bloc. Une touche jamais avant celle qui la précède (`floor`) ; file de piste pleine (64) ou frame 0 : jeu immédiat, comme avant. L'enregistrement suit aussi : `present_live_input` ajoute `note.frame` à la position enregistrée et au délai de présentation (les images comptent comme des positions, ce qui est inexact sous tempo automatisé, de quelques images). Notes-off perdues : `play_now` vérifie 128 places libres avant de toucher à l'état des touches ; sinon l'événement entier est laissé à l'interface, jamais abandonné.

## Demande : Grid par familles, ADSR, Split, câbles (17/12/2026)

Palette de l'éditeur regroupée en sept familles (`ModuleFamily`, `foniq-core/src/grid.rs`), une liste déroulante par famille (`ContextMenuTarget::GridFamily`, ouverte `AT_POINTER`). Nouveaux modules ADSR (Envelope sans courbe, `ModuleKind::is_envelope`) et Split (Left/Right/Mid). Cause du placement impossible à gauche : `place` bornait x et y à 0 (désormais -4000..4000) et `free_place_in` à `seen.x.max(0)`. Module Width (mid/side : Width 0 = mono, 1 = inchangé, 2 = élargi ; Level) ; module Merge (Left/Right vers une sortie stéréo) ; un module pressé est sélectionné (`Pick::Module`) et Suppr le retire (l'Output reste). Câble sélectionnable (`Wire`, `GridMsg::Select`) et retiré par `ShortcutAction::GridDeleteWire` (Suppr et Retour arrière, réglable dans Raccourcis → Grid ; groupe de conflit à part pour ne pas prendre la touche à « Delete »).

## Demande : manques face à Cubase 16 (16/12/2026)

Relevé dans le code (mots-clés) : pas de surround (rendu stéréo, `engine_graph_layout.rs`),
pas de MIDI 2.0 ni de sortie MIDI (`midir` en entrée seulement), pas de surface de
contrôle, pas de Control Room. Points 60 à 62 ajoutés à `docs/PRIORITES.md`.

## Demande : geler le format de projet (15/12/2026)

`foniq-project/src/format_policy.rs` : `schema_revision` dans le document (absent = 0),
chaîne `MIGRATIONS` appliquée au JSON brut avant `Project`, révision plus récente
refusée sans toucher le fichier ; `load_document_migrated` ; écriture toujours à la
révision courante. Règles et limites : `docs/PROJECT_FORMAT.md`. Tests :
`tests/format_freeze.rs` + `tests/compat/baseline.json` (jamais régénéré) + démos
de `assets/`. Les anciennes versions de FONIQ ignorent `schema_revision`.

## Demande : autres fichiers (16/12/2026)

Treize fichiers sous 1 000 lignes ; reste `engine.rs` (registre de `mod`).

## Demande : render_routing_graph scindée (16/12/2026)

`engine_graph_nodes.rs` : une méthode par étape de nœud, `NodePass` porte le contexte du bloc.

## Demande : quatre fichiers de plus (16/12/2026)

`shortcuts`, `helper`, `browser`, `audio_clip_detail` ; restent `engine.rs` et `engine_graph.rs`.

## Demande : six fichiers de plus, suite (16/12/2026)

`mixer`, `view`, `stems` (tests à côté) ; `update_media`, `grid_editor`,
`piano_roll/mod` répartis par sujet. 19 fichiers restent au-dessus de 1 000.

## Demande : six fichiers de plus (16/12/2026)

Tests de `project/lib.rs`, `track.rs` et `keyboard.rs` déplacés dans un fichier
voisin (`#[path]`) ; trois fichiers de tests découpés par thème.

## Demande : trois grandes fonctions scindées (16/12/2026)

Chargement de projet (`project_io_rebuild.rs`), `update` du piano roll
(`piano_roll_update.rs`, parties chaînées, dernière sans joker) et `App::new`
(`mod_new.rs`). Voir REVUE-UNWRAP-ET-FICHIERS.md.

## Demande : six fichiers de code découpés (16/12/2026)

Méthode : déplacer des blocs `impl` entiers dans des enfants (`use super::*;`,
méthodes privées passées en `pub(super)`), jamais le type : l'enfant voit les
champs privés du parent. Fichiers : voir REVUE-UNWRAP-ET-FICHIERS.md.

## Demande : six fichiers de tests découpés (16/12/2026)

Six fichiers de tests (moteur et interface) sous 1 000 lignes ; astuce : un
module déclaré sans `#[path]` (`mod audio_markers;`) cherche ses enfants dans
le dossier du même nom. Voir `REVUE-UNWRAP-ET-FICHIERS.md`.

## Demande : noyaux précalculés (16/12/2026)

`sinc::fast_kernels` (table par vitesse, pas d'un huitième) et `FilterWindow`
allégé ; mesures dans BUGS.md.

## Demande : filtre passe-bas à l'accélération (15/12/2026)

`sinc::read_filtered` / `DecodedAudio::sample_sinc_at_rate` ; le moteur estime
la vitesse sur le pas source (`playback_source.rs`, boucle de rendu des Clips).

## Demande : interpolation sinc (15/12/2026)

`foniq-core/src/sinc.rs` + `DecodedAudio::sample_sinc`, utilisé par le moteur et
le Drum Rack ; `sample_cubic` et `sample_linear` restent disponibles.

## Demande : qualité de la sortie audio (15/12/2026)

Interpolation cubique pour la lecture des Clips (`sample_cubic`, moteur et Drum
Rack) et tramage + plafonnement en sortie pour les périphériques entiers
(`output_dither.rs`, branché dans `build_converting_stream`).

## Demande : deux défauts (15/12/2026)

Note bloquée avec le Humanizer (`midi_effects.rs`, ordre note-off / note-on
retardé) et fige du tempo (`tempo.rs`, somme plafonnée à 65 536 battements).
Méthode : test jetable à propriétés (aucune note ne reste allumée après
`release_all`, avec réduction du cas) ; supprimé après correction.

## Demande : bouton Follow de la barre de transport (15/12/2026)

`app/follow_playhead.rs` (logique de défilement, testée), bouton dans
`app/views_transport.rs`, état `AppState::follow_playhead` et réglage
`UiSettings::follow_playhead` (par défaut allumé), message
`Message::ToggleFollowPlayhead`.

## Demande : six gros fichiers découpés, cinq défauts (15/12/2026)

Six fichiers découpés (journal dans `docs/REVUE-UNWRAP-ET-FICHIERS.md`) et cinq
défauts de valeurs extrêmes corrigés dans `foniq-core` (voir `docs/BUGS.md`,
chapitre 5). Méthode des défauts : un test jetable qui appelle les fonctions
publiques avec NaN, infini et `u64::MAX` en comptant les paniques ; on le
supprime après correction. Le routage des messages de `app/update.rs` est
protégé par `app/update_coverage_tests.rs`.

## Demande : revue des unwrap et découpe des gros fichiers (15/12/2026)

- Le compte de 1 292 `unwrap()` n'est pas celui du code de production : 57, tous remplacés ; reste 84 `expect(`. Suivi : `docs/REVUE-UNWRAP-ET-FICHIERS.md`, mesure par `scripts/compter_unwrap.py`.
- Un module enfant lit les éléments privés de son parent (`use super::*`) : pour découper un gros fichier, déplacer les fonctions dans un enfant et les passer en `pub(super)`.

## Demande : couleur par bande du Parametric EQ, 20 bugs, code mort (15/12/2026)

- Un test « `reset()` égale une instance neuve » sur chaque effet et chaque
  instrument a donné six défauts d'un coup (voir BUGS.md, chapitre 5).
- Fichiers orphelins : un script qui suit les `mod` depuis `lib.rs` trouve les
  fichiers jamais compilés (restes des Sections et de Note Repeat).
- DAWproject : `value="-inf"` en décibels est le silence, pas la valeur par défaut.
- Seuls dix défauts prouvés ; les balayages de propriétés n'ont rien trouvé d'autre.

## Demande : « Bounce In Place » et code mort (13/12/2026)

- Le bouton est dans le menu de l'en-tête de piste (`bounce_menu`).
- Un message que seule la suite de tests envoie est du code mort : faire passer
  le test par le geste réel (sélection puis raccourci, menu, clic).
- `cargo build -p foniq-plugin-host --all-targets` demande la fonction
  `test-support` du moteur ; la compilation du workspace le masquait.
- Doubler un clip écrase ce qu'il recouvre (`PianoRollAction::grown_clip`).

## Demande : retirer le code mort (13/12/2026)

- Perform est en Clips seuls : `PerformLayout::Sections` ne sert plus qu'à lire
  les anciens projets (`perform_clips_adoption.rs`).
- Piège : `AppState::default` était en mode Sections, et les tests avec lui.
  Ils couvraient un état que l'application n'atteint jamais, ce qui cachait un
  bug d'enregistrement. `test_support::app()` s'ouvre maintenant sur Arrange.
- Avant de supprimer des tests qui ne compilent plus, regarder ce qu'ils
  vérifient : beaucoup visaient une fonction active à travers une Section
  (`capture::test_sources` les fait maintenant passer par des clips).
- Comparer à la version d'avant : `git stash create`, puis `git archive` dans un
  dossier temporaire et les mêmes tests, pour distinguer régression et défaut
  antérieur.
- Moteur nettoyé : plus de lecture de Sections, de Note Repeat ni de mute
  quantifié. Les tests lancent la lecture avec `test_support::launch_row`.
- Différence à connaître : un Clip en une fois n'arrête pas le transport à sa
  fin (une Section le faisait) ; les tests envoient `Stop`.
- Piège : avant de supprimer un fichier de tests entier, lire la liste de ses
  tests ; le swing sur les Clips n'était vérifié que dans les tests de Note
  Repeat (rétablis dans `engine_swing_tests.rs`).

## Demande : listes déroulantes de Grid, 20 défauts (12/12/2026)

- Un réglage à choix d'un module Grid ouvre `ContextMenuTarget::GridChoice` au
  pointeur ; ce menu seul est opaque, pour que la molette ne zoome pas le patch.
- Un fichier venu d'ailleurs se lit derrière `contained` (`file_io.rs`) : la
  bibliothèque de format panique sur certains en-têtes abîmés.
- Valeurs lues d'un fichier : écarter `NaN` et `inf` avant `clamp`, qui les garde.
- Un nom de fichier se limite en octets, pas en caractères.
- Piège : ne supprimer que ses propres fichiers de sonde. `rm -r <crate>/tests` a
  effacé les tests suivis de `foniq-audio-io` (restaurés par `git checkout`).

## Demande : modules Wavetable et Sampler, 20 défauts (12/12/2026)

- Les tables d'onde sont dans `foniq-core::wavetables` (réexportées par
  `foniq-instruments`). L'échantillon d'un Sampler est dans `GridPatch::samples`
  (audio non sérialisé, rechargé à l'ouverture comme les autres médias).
- Borner une coordonnée d'affichage : `widgets::within`, jamais `f32::clamp`
  avec des bornes calculées (il panique quand elles se croisent).
- Un filtre à rebouclage remet son état à zéro si sa sortie n'est pas finie.
- Découpe, copie, jonction : rien de plus court que `SHORTEST_PIECE_BEATS`.
- Piège : `str.replace` avec une chaîne vide dans un script insère le texte
  entre tous les caractères ; vérifier la tranche avant de remplacer.
- Chasse aux défauts efficace : actions tirées au hasard avec invariants
  (identifiants uniques, durées non nulles, pas de chevauchement).

## Demande : couleur du bouton du clavier d'ordinateur (12/12/2026)

- Un bouton marche/arrêt des réglages passe son état à `action(.., primary)`
  (`app/views_settings_rows.rs`), sinon seul son texte change.
- Surface de Grid : `ScrollDelta::Pixels` (pavé tactile) déplace, `Lines`
  (molette) suit les raccourcis de zoom.
- Consigne : ne pas recompiler. À lancer : les tests de `grid_editor`.

## Demande : troisième série de défauts (11/12/2026)

- Verrous partagés lus par beaucoup de fils : toujours `unwrap_or_else(PoisonError::into_inner)`, jamais `unwrap()`.
- Un fichier étranger (DAWproject) peut donner des temps négatifs ou non finis : passer par `finite_beats`.

## Demande : 10 autres défauts (11/12/2026, seconde série)

- 9 corrigés (tableau « fichiers, rack, journal et saisies » de `docs/BUGS.md`) ; le code est déjà bien relu, le dixième n'a pas été trouvé.
- Écrire un fichier de l'utilisateur : `foniq_core::saved_file::replace_file`, jamais `std::fs::write` sur le fichier final.

## Demande : chercher au moins 10 défauts (11/12/2026)

- 10 corrigés (tableau « dialogues, rack, molette et Grid » de `docs/BUGS.md`).
- Une boîte de dialogue neuve s'ajoute à `confirmation_open` ou `keys_are_covered`
  (`app/keyboard.rs`), sinon les touches et la molette la traversent.
- Consigne : ne pas recompiler après chaque correction, une fois à la fin.

## Demande : pas de LFO sur la carte Grid ; zoom et panoramique (11/12/2026)

- LFO interne de l'instrument retiré (carte et moteur) : le LFO n'est plus qu'un
  module. Les réglages passent de 11 à 7 ; un projet enregistré avec la version
  de travail précédente, jamais publiée, relirait mal Env Pitch et Env Decay.
- Éditeur : molette = zoom (40 à 250 %) sous le pointeur, clic molette = déplacer.
  Réglables dans Settings → Shortcuts, groupe Grid. Ces gestes peuvent être les
  mêmes que ceux d'autres vues, car l'éditeur les recouvre.
- Vérifier à l'écran sans prendre la souris : `Xephyr :9`, l'application avec
  `DISPLAY=:9`, puis XTEST sur cet écran (donner le focus clavier à la fenêtre).

## 11/12/2026 — défauts, manuel et module Steps

- 13 défauts corrigés (liste au chapitre 5 de `docs/BUGS.md`).
- Piège iced 0.13 : une couche posée avec `stack!` ne cache pas le pointeur aux
  couches du dessous (sauf molette) ; les envelopper dans `widgets::covered`.
- Manuel complété (40 figures). Captures faites en pilotant la fenêtre par
  XTEST, l'application lancée avec un `HOME` et un `XDG_CONFIG_HOME` temporaires.
- Grid : module Steps, points de départ Sequence et Wind.
- Un réglage à choix ajouté à un effet doit être nommé dans
  `domains/rack_choices.rs` (sinon le rack montre un nombre).

## Demande : modules de Grid plus agréables et carte plus large (11/12/2026)

- Éditeur : modules arrondis, une couleur par famille (seule exception à la charte, demandée), écran (forme d'onde, LFO, réponse du filtre, saturation, échos, enveloppe), potards, câbles colorés, fond à points. Référence : The Grid de Bitwig.
- Carte de l'instrument (600 à 1300 px) : miniature du patch, Pitch, Fine, Glide, LFO interne (vibrato, tremolo), enveloppe de pitch, Velocity, Volume. Les valeurs par défaut ne changent pas le son d'un projet existant.
- Écarts avec Bitwig : modulateurs internes fixes (pas de modulateurs à brancher), pas de réglage de voix (mono, legato, nombre de voix).
- Images hors fenêtre : `FONIQ_CARD_SHOTS=<dossier> cargo test -p foniq-ui grid_pictures -- --ignored` (rouge et bleu y sont inversés).

## Demande : point 59 de PRIORITES.md (The Grid) et les deux défauts probables (11/12/2026)

- Instrument « Grid » et effet « Grid FX », patch édité par-dessus Arrange ou
  Session ; référence suivie : The Grid de Bitwig (écarts dans `BUGS.md`).
- Deux défauts probables corrigés, gain de piste aberrant borné, trois limites
  levées ; détail dans `BUGS.md`.
- `cargo clean`, compilation sans avertissement, 4 693 tests unitaires passés
  (8 ignorés) et les 3 tests d'allocation du thread audio.
- Application non lancée, Clippy non passé, rien commité.

## Demande : chercher au moins 5 bugs, corriger, compiler et tester (11/12/2026)

- Cinq bugs corrigés et trois limites levées ; détail dans `BUGS.md`.
- `cargo clean`, puis compilation sans avertissement ; 4 669 tests unitaires
  passés (8 ignorés), passe précédente comprise.
- Application non lancée, rien commité.

## Demande : chercher au moins 5 bugs et corriger (11/12/2026, après compilation)

- Cinq bugs corrigés ; détail dans `BUGS.md`. Aucune limite du chapitre 3 levée :
  celles qui restent demandent plus qu'une retouche sûre sans compiler.
- **Rien compilé, testé, vu à l'écran ni commité** depuis la dernière compilation.

## Demande : compiler, tester, chercher au moins 5 bugs (11/12/2026)

- Compilation sans avertissement et 4 561 tests réussis sur le travail des deux
  passes précédentes, qui n'est donc plus « non compilé ».
- Six bugs corrigés ensuite ; détail dans `BUGS.md`. Deux limites levées au lieu
  des trois demandées par `CLAUDE.md`.
- Rien vu à l'écran ni commité.

## Demande : chercher au moins 5 bugs et corriger, 2e fois (11/12/2026)

- Six bugs corrigés (retrait d'effet, d'instrument ou de retour ; « Slice to Drum
  Rack ») et trois limites levées ; détail dans `BUGS.md`.
- **Rien compilé, testé, vu à l'écran ni commité**, comme la passe précédente.

## Demande : chercher au moins 5 bugs et corriger (11/12/2026)

- Six bugs corrigés (enveloppe de gain, jonction de clips, export MIDI des scènes)
  et trois limites levées ; détail dans `BUGS.md`.
- **Rien compilé, testé, vu à l'écran ni commité** : la compilation se fait à la demande.

## Demande : retirer la vue MAP du browser, au moins 5 bugs, compiler (11/12/2026)

- Vue MAP retirée (code supprimé). Six bugs du navigateur corrigés, détail dans `BUGS.md`.
- Compilation réussie sans avertissement ; 3 940 tests unitaires et les tests
  d'intégration du moteur passent (changements d'hier compris). Rien commité, rien
  vu à l'écran ni écouté.

## Demande : en-tête du rack moins haut, chercher et corriger des bugs (11/12/2026)

- En-tête du panneau de détail : environ 28 px au lieu de 48.
- Corrigés : lancement « At End » resté bloqué après une prise de longueur libre,
  saut calé resté bloqué après une hausse de tempo, courbe des LFO en Perform.
- **Rien compilé, testé, vu à l'écran ni commité**, à la demande d'Antonin.

## Demande : chercher et corriger les bugs de l'engine (10/12/2026)

- Corrigés avec un test d'abord en échec : LFO figés en vue Clips, audio après la
  boucle, boucle plus longue que le morceau, tempo non numérique, lancement « At End »
  après édition. Limites levées : latence du décompte, modulation en Perform par
  tranches de 64 images, menu « Copy to » complet.
- Détails et cas probables dans `BUGS.md`. Rien commité, rien écouté ni vu à l'écran.

## Demande : supprimer le potard Swing du transport (10/12/2026)

- Retiré : seul le réglage de Swing du projet disparaît. Le Swing de piste reste
  (inspecteur de clip, Perform) et les projets gardent leur valeur.
- Place gagnée : barre sur une rangée dès 1554 px (au lieu de 1640), complète
  dès 1690 px (au lieu de 1776).
- Limites levées : largeur stéréo du filtre Vowel, latence du rack jusqu'à 32
  canaux, aimantation lors d'une copie par Alt. Rien commité.
- `demo-dnb` et `demo-jumpup` étaient abîmés (texte mêlé à du binaire, cause
  inconnue) : restaurés depuis le dernier commit, copie des fichiers abîmés dans
  `../foniq-demos-abimees-3B6c`.

## Demande : penser à la traduction et à un manuel illustré (10/12/2026)

- Écrit : plan dans `TRADUCTION_ET_MANUEL.md`, priorités 57 et 58. Aucun code.
- Validé ensuite par Antonin : Fluent, et le manuel en Word (chapitres 1 à 4
  écrits dans `manuel/Manuel_FONIQ.docx`, avec des cadres pour les images). Ne
  rien faire sans son accord.
- À décider par Antonin : le démarrage du socle de traduction.
- Suite : chapitres 5 à 12 écrits et 20 captures insérées (version 1.1.1 en
  debug, 874 × 491 sauf l'accueil, donc peu nettes en grand). Un défaut
  d'affichage noté dans `BUGS.md`, chapitre 1.
- Pour de futures captures : `computer-use` `open_application` lance une seconde
  instance si FONIQ est déjà ouvert ; ne lancer FONIQ qu'une fois.
- Captures refaites sans déranger Antonin (fenêtre hors écran, `PrintWindow`,
  préférences isolées en changeant `USERPROFILE`) : 11 images en pleine
  résolution. Les clics envoyés à cette fenêtre sont ignorés ; les 9 autres
  ont été refaites avec l'écran et la souris, après accord d'Antonin. Les
  20 images du manuel sont en pleine résolution (10/12/2026). Reste : relecture
  dans Word (mise en page jamais vue à l'écran).
- « Continue le manuel » (10/12/2026) : 16 chapitres, 21 images, d'après le code ;
  les gestes des chapitres ajoutés n'ont pas été essayés dans l'application,
  sauf les prises, le montage, le Sampler et le Drum Rack (24 images).
- Pour les captures : le zoom d'Arrange s'obtient en glissant sur la règle ;
  Ctrl + molette envoyée par computer-use fait seulement défiler. Pour essayer
  les prises sans micro : entrée `RS · piste`.
- Pas encore faits cette session : les 3 limites du chapitre 3 et la compilation.
  Rien commité.

## Demande : corriger le tempo doublé entre Raw et Warp (10/12/2026)

- Corrigé : longues boucles, fichiers déposés sans pré-écoute, longueur du fantôme.
- Choix : Warp reste toujours près de la vitesse de Raw (octave la plus proche),
  même pour une boucle d'une mesure.
- Compilation, clippy et les 2604 tests de l'interface réussis. Non écouté, rien commité.

## Demande : démo plus proche du mix et réglage Multi-core (10/12/2026)

- « Sand Throne » refaite sur des mesures de la référence : 6 scènes (Crown, Dusk,
  Mirage, Throne, March, Court), frappes courtes, 808 qui s'éteint, claquement au
  2e temps, niveau abaissé. L'oud est retiré.
- Pour rendre un aperçu : lire la fréquence de l'application de test (44,1 kHz).
- Réglages > Audio : les blancs de « Multi-core processing » sont retirés.
- Tests des démos et des réglages et clippy réussis. Rien commité.

## Demande : compiler, tester et faire une démo Perform (10/12/2026)

- Compilation complète sans avertissement ; core 287, moteur 867, interface 2604,
  tests de `foniq-plugin-host` réussis ; clippy et mise en forme propres.
- Démo « Sand Throne » (`assets/demo-throne.foniq`, `make_throne_demo`) dans le
  style de la 10e minute d'« Exotic Trap Mix 'THE PRINCE' » ; `THRONE_PREVIEW`
  écrit aussi les scènes à la suite dans Arrange pour les rendre en audio.
- Rien commité.

## Demande : collisions d'exécutables et suite de la recherche (10/12/2026)

- Exécutables de test de l'hôte renommés `foniq-host-bridge` et `foniq-host-scan` ;
  ceux livrés avec l'application ne changent pas (`cargo metadata` : plus de doublon).
- Aperçu de l'enregistrement libre à la signature de la scène.
- À faire : compiler, et lancer les tests de `foniq-plugin-host` et `foniq-ui`.
  Rien commité.

## Demande : compiler, puis continuer sans compiler (10/12/2026)

- Compilation complète réussie : core 287, moteur 867, interface 2604 tests.
- Après elle : le resampling ne suit plus un bounce sur place (`track_freeze.rs`),
  non compilé ni testé. Rien commité.

## Demande : lever la limite de l'import MIDI, sans compiler (10/12/2026)

- Import MIDI, clip MIDI neuf et longueur du morceau suivent la signature.
- `plan`, `GhostMedia::midi` et `MidiPreview::of` prennent la longueur de la mesure.
- Restent en 4 temps : mesures des sections, aperçu de l'enregistrement libre.
- À faire : compiler et tester `foniq-core` et `foniq-ui`. Rien commité.

## Demande : continuer sans compiler, overdub MIDI (10/12/2026)

- Corrigé : l'overdub ne reprend plus les notes d'un clip muet.
- À faire : compiler et tester `foniq-ui` (bounce sur place compris). Rien commité.

## Demande : continuer sans compiler, bounce sur place (10/12/2026)

- Corrigé : sidechains et contrôleurs MIDI suivent la piste bouncée (pas le
  resampling : une piste audio ne peut pas être rééchantillonnée).
- Choix d'Antonin : prévenir avant qu'un bounce sur place retire des Clips Perform
  ou des sections (fenêtre de confirmation, Échap annule).
- À faire : compiler et tester `foniq-ui`. Rien commité.

## Demande : continuer, plages de temps et mixeur (10/12/2026)

- Corrigé : suppression d'une plage audio hors des échantillons entiers ; lettre des
  nouveaux retours.
- Compilé et testé ensuite (moteur 867, interface 2600). Rien commité.

## Demande : continuer la recherche, saisies et piano roll (10/12/2026)

- Corrigé : saisie du tempo (« nan », virgule, décimales), déplacement de notes aux
  limites, « Double » après « Halve ».
- Laissé tel quel : Command+D copie les notes à leur place (un test le demande).
- Compilé et testé ensuite (moteur 867, interface 2600). Rien commité.

## Demande : continuer sans recompiler à chaque fois (10/12/2026)

- Corrigé : enveloppe de gain d'une plage copiée ; point d'automation sélectionné
  après une suppression.
- Compilé et testé ensuite (moteur 867, interface 2600). Rien commité.

## Demande : continuer la recherche, interface et moteur (10/12/2026)

- Corrigé : lecture lancée après la fin de la boucle.
- Décidé par Antonin : la tête de lecture suit le tempo (garde son temps musical).
  Fait ; 7 positions attendues par des tests du moteur ont été mises à jour.
- Rien écouté ; rien commité.

## Demande : bugs des effets MIDI et du routage (10/12/2026)

- Corrigé : solo d'un groupe (retours coupés, groupe imbriqué muet) et tonalité
  ignorée par l'aperçu d'un projet.
- Choix : un bus sans piste qui y sort (un retour, ou un groupe vide) mis en solo
  garde l'ancien comportement.
- `effect_spectrum.rs` a été remis en forme par `cargo fmt` (mise en forme seule).
- Rien écouté ; rien commité.

## Demande : continuer la recherche, avec le core (10/12/2026)

- Corrigé : l'enveloppe de gain (moteur pas prévenu après redimensionnement, points
  perdus ou accumulés pendant le glisser, ignorée par Join et par le son rendu).
- Choix : une enveloppe raccourcie puis rallongée dans le même glisser revient ;
  après le relâchement la coupe est définitive (Annuler la rend), comme avant.
- Rien essayé à la souris ni écouté ; rien commité.

## Demande : chercher et corriger des bugs dans le moteur et l'interface (10/12/2026)

- Corrigé : les clips désactivés qu'on entendait (lanceur, Sections, capture, Join,
  exports MIDI et DAWproject), la molette des potards après un Annuler, le scope
  resté sans bouton de fermeture, la zone morte de la voie de vélocité, l'enveloppe
  de gain perdue à la capture. Détail dans `BUGS.md`, chapitre 5.
- Choix : Join laisse en silence ce qui était désactivé, comme Consolidate de Live ;
  si tous les clips le sont, le résultat garde le son et reste désactivé.
- Choix : le scope sorti disparaît quand sa carte n'est plus à l'écran et revient
  avec elle.
- La ligne du chapitre 1 sur Raw et Warp (tempo doublé) n'a pas été touchée : elle
  date d'avant les corrections du 07/12 et reste à vérifier à l'oreille.
- Rien essayé à la souris ni écouté ; rien commité.

## Demande : scopes Wavetable d'après une image, sans point, plus de tables (10/12/2026)

- Fait, d'après l'image fournie : relief bas et allongé vu d'en haut, ondes d'un
  cycle en traits clairs, la frame jouée dans la couleur de la piste, sans grille,
  point ni ligne de position. Remplace la vue décrite plus bas.
- Glisser dans le scope règle toujours Position (le long de la profondeur, sans
  saut au clic) : plus rien de dessiné pour le dire, seul le curseur main.
- « Ajoute plus de wavetables » lu comme de nouvelles tables : Organ, Resonance,
  Comb, FM, Wavefold, Trapezoid, Steps (12 en tout), générées par calcul, ajoutées
  après les cinq anciennes pour que les projets et présets gardent les leurs. Le
  scope a aussi plus de lignes (12 à 22).
- L'oscillateur Wavetable du Hybrid Synth reste sur les cinq premières, sinon un
  Timbre enregistré changeait de son.
- Les tables prennent environ 24 Mo (10 avant). Pas écoutées, pas essayé à la
  souris. Une version antérieure ouvrant le projet jouerait Sync à la place d'une
  nouvelle table.

## Demande : perspective des wavetables du synthé Wavetable (10/12/2026)

- Fait : les scopes OSC A et OSC B dessinent la table en projection orthogonale
  (parallèle) : première frame devant, dernière au fond vers le haut et la
  droite, toutes de la même taille. La pile occupe 86 % du cadre. Un plancher en
  quarts remplace la grille plate.
- Position : le point est au départ de la frame jouée, sur un rail en
  profondeur ; il se glisse le long de ce rail (la projection du pointeur donne
  la valeur). La ligne verticale et la légende « 0% Position 100% », qui
  décrivaient un axe horizontal, sont retirées (l'en-tête dit déjà « Frame »).
- Images de la carte sans fenêtre : `FONIQ_CARD_SHOTS=<dossier> cargo test
  -p foniq-ui wavetable_pictures -- --ignored`.
- Pas essayé à la souris dans la vraie fenêtre.

## Demande : deux morceaux Trap dans le genre d'« Exotic Trap Mix » (09/12/2026)

- Fait : « Midnight Bazaar » (`assets/demo-trap-bazaar.foniq`, 140 BPM, ré,
  808 lourd et hats en doubles croches) et « Golden Minaret »
  (`assets/demo-trap-minaret.foniq`, 132 BPM, mi, hats en triolets, plus
  sautillant). Demi-temps (caisse claire au troisième temps), 808 qui glisse
  entre racines (notes qui se chevauchent, mode legato), grosse caisse tirée
  des notes longues de l'808, mélodie sur la gamme phrygienne dominante (seconde
  bémol, tierce majeure) au oud (Plucked), flûte (Subtractive, vibrato), cloches
  (Mallets) et nuage de chœur ou de cordes (Granular Synth). Générateur :
  `make_trap_demo` (les deux fichiers). Forme de 72 mesures : intro, couplet,
  refrain, pont, drop, fin.
- Le fichier de référence (`Exotic Trap Mix 'THE PRINCE'.mp4`, un mix) n'a pas
  été analysé : aucun décodeur n'est installé ici, les choix (tempo, gamme,
  instruments) viennent du genre, pas d'une mesure.
- Mesuré par rendu hors ligne : crête 0,89, aucune valeur non finie, intro
  autour de -17 dBFS RMS, couplet et refrain autour de -9, pont plus léger
  (-10,6 et -12,3). Pas écouté. Les deux démos passent
  `every_track_of_the_demo_projects_is_heard`.
- Ajoutées à `release.yml`, `Cargo.toml` (paquet deb), `foniq.iss` et au README.

## Demande : hauteur réglable de la barre vélocité / chance / répétition (09/12/2026)

- Fait : dans le clip MIDI du rack, le bord haut de la barre sous les notes
  (vélocité, chance, répétition) se glisse : vers le haut elle grandit, de 40 à
  240 px. La hauteur est gardée dans les réglages de l'interface
  (`note_lane_height`) ; le piano roll garde toujours quelques touches. Code :
  `PianoRollMsg::BeginLaneResize`, `PianoRollState::lane_height`,
  `piano_roll_framing.rs`, poignée dans `views_detail.rs`.
- Pas essayé dans la fenêtre.

## Demande : scope du Parametric EQ par-dessus la vue arrange (09/12/2026)

- Fait : un bouton « agrandir » dans l'en-tête des cartes Parametric EQ,
  Multiband Dynamics et Duck envoie leur scope seul (le tracé : bandes et
  spectre ; spectre et réduction par bande ; courbe de gain) sur toute la zone
  de travail, au-dessus de l'arrange. Les réglages, le tableau des bandes et les
  mètres restent sur la carte du rack, comme dans Bitwig ; les points se
  glissent sur le grand tracé. Un seul scope à la fois ; il se ferme par le même
  bouton de la carte (pas de croix sur le scope, qui masquerait un point) ou
  quand l'effet est retiré. Code :
  `Message::ToggleScope`, `App::scope`, `app/views_scope.rs`,
  `DeviceBody::scope`, pile dans `views_shell.rs`.
- Pas essayé dans la fenêtre. Le tracé reste aussi dans la carte. L'EQ natif à
  quatre bandes n'a pas le bouton (Advanced y occupe déjà la place). Cinq
  boutons d'en-tête au plus pour ces trois cartes (`MOST_ACTIONS_WITH_SCOPE`).

## Demande : point 54 de PRIORITES, synthé granulaire (09/12/2026)

- Fait : « Granular Synth », dixième instrument. Sources générées (pas de
  fichier), grains lus par interpolation cubique, fenêtre réglable, filtre et
  enveloppes ; carte aux couleurs de la piste, quatre affichages à points
  glissables (conforme au skill de conception). Détails : BUGS.md chapitres 3 et
  5, 09/12/2026.
- Pas écouté, pas essayé à la souris ; les réglages par défaut sont posés par le
  calcul (accord de six voix sous 0 dBFS, notes et octaves mesurées).
- Règle « 3 limites du chapitre 3 » : seulement deux fiches périmées retirées
  (Transient Shaper, Comb du Hybrid) ; les autres limites demandent un
  chantier (plusieurs pistes armées, groupe vide dans la liste, etc.).

## Demande : export DAWproject de l'enveloppe, édition sur la forme d'onde, spectre de l'EQ, couleurs du multibande (08/12/2026)

- DAWproject : l'enveloppe d'un clip audio est écrite en JSON dans l'attribut `comment` du `<Clip>` qui porte le fichier (`foniq-gain=`, `GAIN_COMMENT`), relue à l'import ; un clip rendu (`media.rendered`) n'en écrit pas, son fichier la contient déjà. Test `a_gain_envelope_round_trips_in_the_clip_that_holds_the_file`.
- La carte « Clip Gain » du rack est **supprimée** (`widgets/clip_envelope_device.rs`). L'enveloppe s'édite sur la forme d'onde de l'éditeur de clip audio (`widgets/audio_clip_envelope.rs`, état `AudioClipDetailState.envelope`) : Alt+clic ajoute un point sur la forme d'onde ou retire celui sous le pointeur, glisser un point le déplace, glisser un segment le courbe. Seulement pour un clip d'Arrange qui ne boucle pas (une boucle rejoue le contenu pendant que l'enveloppe suit le clip : deux axes différents) ; un clip lu à l'envers est dessiné retourné. La géométrie commune reste dans `widgets/timeline/envelope_edit.rs` (`hit`, `Plot`, `EnvelopeDrag`).
- Parametric EQ : carte refaite en une seule couleur (l'accent) sur le modèle d'un EQ à courbe : tracé avec spectre rempli, courbe de somme, courbe pâle et nœud numéroté par bande (`parametric_eq::band_response_db`), tableau par bande, vumètres In/Out (`Metered::Eq`), Pre/Post et gel. L'analyseur (`app/eq_devices.rs`, `is_native_parametric_eq`) l'écoute. Rangée de 10 bandes plus une libre (`shown_bands`), jusqu'à 24.
- Raccourci `ShortcutAction::EnvelopePoint` (Alt + bouton gauche par défaut, réassignable dans Réglages → Raccourcis) : ajoute ou retire un point d'enveloppe sur la forme d'onde de l'éditeur de clip audio ; `EnvelopeGesture` est passé à `AudioClipDetailWidget`.
- Multiband Dynamics : les trois bandes n'ont plus trois teintes (`th::eq_lf/hmf/hf`) mais l'accent de l'appareil, de plus en plus pâle du grave à l'aigu (`band_color(accent, band)`) ; les étiquettes LOW, MID, HIGH les distinguent.

## Demande : menu du clic droit d'Arrange trop loin du pointeur (08/12/2026)

- Cause réelle (trouvée après un premier correctif insuffisant) : les clics droits des pistes (`widgets/timeline/clips.rs`) et de l'éditeur de clip audio donnaient `bounds.y + pos.y`, or `bounds` est dans le contenu défilant : le menu s'éloignait du pointeur du décalage de la molette. Ils passent maintenant `AT_POINTER`. Test `a_right_click_in_a_scrolled_lane_asks_for_the_menu_at_the_pointer`. En plus, `anchored_sliding` garde le haut du menu près du pointeur. Bug récurrent : skill `menus-contextuels` (cité dans CLAUDE.md).

## Demande : options de lancement, points 55 et 56 de PRIORITES (08/12/2026)

- DAWproject : les options de lancement d'un clip (`ClipLaunchOverrides`) sont écrites en JSON dans l'attribut `comment` du clip (`foniq-launch=`), relues à l'import.
- Enveloppe de gain (55) : `GainEnvelope` (core, `Arc<[EnvelopePoint]>`, positions en fraction du clip, courbe en % comme les fondus) ; champ `gain_envelope` sur `ClipInfo`, `UiClip`, `EngineClip`, `AddClip` ; commande `SetClipGainEnvelope` + événement `RetiredGainEnvelope` (pas de libération sur le thread audio). **Édition dans le rack** : carte « Clip Gain » en tête de la chaîne d'appareils de la piste quand un seul clip audio est sélectionné (`widgets/clip_envelope_device.rs`, géométrie et gestes dans `widgets/timeline/envelope_edit.rs`) : clic = ajoute un point, glisser un point le déplace, glisser un segment le courbe, Alt+clic ou clic droit sur un point le retire. Le clip d'Arrange n'en montre que la ligne (plus aucun geste, Alt+clic y garde son rôle de placement exact).
- Parametric EQ (56) : `EffectType::ParametricEq`, 289 paramètres (sortie + 24 × 11 + 24 interrupteurs Spectral placés après les bandes pour ne pas déplacer les réglages), noms générés une fois par `parametric_eq::params()`. La carte utilise `CardPanelState.plot` comme numéro de la bande choisie. 10 presets (`parametric_eq_factory_presets`, clés `b1_on`, `b1_frequency_hz`, `b1_spectral`…), sélecteur dans la carte.
- Bandes spectrales : `parametric_eq_spectral.rs` (fenêtres de 2048 échantillons, racine de Hann, recouvrement 4, courbes |H| des bandes marquées Spectral, mid/side faits dans le spectre). Latence **exactement 2048 échantillons**, annoncée seulement quand l'étage existe : `reconfiguration_requested()` devient vrai quand une bande est passée en Spectral (ou la dernière retirée), le moteur reprend la chaîne existante de remplacement d'appareil (pause brève, `reconfigure_on_main_thread`, nouveau plan PDC). Avant la reconfiguration, la bande tourne en filtre ordinaire. Une bande Spectral n'est pas dynamique (gain fixe).
- Reste : export DAWproject de l'enveloppe.

## Demande : export MIDI des scènes Perform (08/12/2026)

- Menu Fichier > « Export Scenes as MIDI... » : `app/scene_midi.rs` (`scene_midi`) pose les lignes bout à bout ; durée d'une ligne = son plus long clip arrondi aux mesures de la signature en vigueur ; tempo et signature d'une scène valent jusqu'à la scène suivante qui en fixe un.
- `midi_file::write_marked` ajoute des repères (Marker) dans la piste de tempo ; `write_timed` l'appelle sans repère.
- Les clips audio du lanceur ne sont pas écrits.

## Demande : export DAWproject des scènes Perform (08/12/2026)

- `dawproject.rs` : le dessin des clips d'une timeline est un closure `clips_of(timeline, piste)`, partagé par l'arrangement et les emplacements du lanceur.
- Écrit `<Scenes><Scene name color comment><Lanes><ClipSlot track>` ; une ligne vide est écrite aussi, pour que les lignes gardent leur rang. Un emplacement = un clip (audio d'abord, sinon notes).
- Tempo et signature d'une scène : dans `comment` (`foniq-tempo=…;foniq-signature=n/d`), relus à l'import ; au plus 512 scènes lues.
- Non écrit : quantification, mode et action suivante des clips ; export MIDI des scènes.

## Demande : clips d'automation (08/12/2026)

- Menu au clic droit sur la barre (dupliquer, copier vers une piste, supprimer), Command+D sur le dernier clip pressé, copie vers une autre piste pour volume, pan, mute, swing et envois. Détails et limites : BUGS.md chapitres 3 et 5. Le clic droit ne supprime plus d'un coup.

## Demande : retard de piste et échelle du Visual Mix (08/12/2026)

- Retard de piste de 0 à 100 ms par potard dans chaque piste d'Arrange, de Mix et de
  Perform (pas sur les retours, groupes ni master). Il est posé avant le fader, donc
  envois compris, non compensé, et suit l'export. Détails, limites et tests : BUGS.md
  chapitres 3 et 5. Piège : le rendu multicœur (`engine_chains.rs`) duplique le
  traitement de nœud de `engine_graph.rs` ; tout changement du chemin audio d'une
  piste se fait aux deux endroits.
- Retouche : potard de retard plus gros (18 px en Arrange, piste minimale 68 px) ; Visual Mix lisible sans zoom (points et textes plus grands, plancher à -20 dB). « Performance Time » : mesures comptées par tronçon de tempo (`PerformanceClock`). Autres limites du chapitre 3 Perform examinées et non faites : un clip de la grille ne contient qu'un clip (agréger plusieurs clips audio demande un rendu), l'export DAWproject n'écrit aucun contenu de lanceur, les clips d'automation attendent une interface de sélection.
- Visual Mix : l'échelle verticale sous -40 dB est réduite à 4 % de la scène.
  Interprétation de « réduis l'échelle pour que la vue soit plus grosse » ; si vous
  vouliez plutôt agrandir le panneau, dites-le.

## Demande : remédier aux limites du chapitre 3 (08/12/2026)

- Faites : Duck en Beat sans colonne de source, accord du Key Finder écrit sur le
  cadran (`KeyMeter::tuning_cents`), note « No reading » sur les scopes vides de
  l'Imager. Détails et tests : BUGS.md chapitre 5, 08/12/2026.
- Peu de limites restantes se règlent en quelques lignes : la plupart sont des
  choix ou demandent un chantier (anticipation du Transient Shaper et sa
  compensation de latence, vrai fondu enchaîné des prises, mesure par bande du
  Vocoder). Non faites, par prudence. Ensuite faite à la demande : anticipation
  de 1 ms du Transient Shaper (latence compensée comme l'Exciter), puis mesure par bande du Vocoder
  (dessin de la carte rempli selon l'enveloppe de chaque bande ; à regarder dans
  l'application). Puis : fondu enchaîné des prises (`takes.rs`) et signature Ed25519
  des sommes de version (clé privée à mettre dans le secret `FONIQ_SIGNING_KEY`
  avant le prochain tag, sinon la CI de version échoue exprès).

## Demande : comparer avec loopcraft et reprendre ses deux idées (07/12/2026)

- Hook `compile-on-stop.sh` : il avait des fins de ligne CRLF dans la copie de
  travail (`.gitattributes` imposait déjà LF) ; converti en LF, `bash -n` passe.
- Isolation des plugins : déjà faite. Chaque instance tourne dans un process
  `foniq-plugin-bridge` (mémoire partagée, plantage = instance coupée). Seul
  repli : sans le binaire du pont, le plugin se charge dans le process
  (`BridgeError::HelperMissing`), voir BUGS.md chapitre 3.
- Découpage de `foniq-engine` : la prémisse était fausse. Sur 217 fichiers, 135
  sont des tests ; le moteur ne contient ni annulation ni session (elles sont
  dans `foniq-ui`) et ne dépend que de core, dsp et instruments. Pas de
  découpage fait : extraire l'annulation de l'UI serait un gros chantier à
  risque, à décider à part.
- Ajouté `scripts/check_layers.py` (dépendances internes autorisées par crate,
  lu dans `cargo metadata`) et le job CI `layers` ; section ajoutée à
  ARCHITECTURE.md.
- Non fait : la règle « remédier à 3 limites du chapitre 3 » de CLAUDE.md. Les
  limites restantes demandent chacune un vrai chantier (par ex. les lignes
  « Schema error » d'ONNX Runtime sont écrites par la bibliothèque avant tout
  réglage du niveau de journal).
- Suite (même jour) : une seule limite du chapitre 3 remédiée, Mute Clip (raccourci
  « 0 » + test de copier-coller d'un clip muet audio et MIDI). Les deux autres
  consignes de CLAUDE.md ne sont pas tenues : `COMB_LOWEST_HZ` (le Cutoff va de 20 Hz
  à 20 kHz, donc le plancher de 15 Hz ne se touche que par l'enveloppe), l'ordre
  des groupes vides (`placement`, `gather_groups`) et le dépôt de fichiers
  (`drop_batch_placement.rs`) demandent un vrai chantier chacun.
- Chantier « fichiers déposés ensemble » : ordre de sélection garanti par
  `DropGate` (file par dépôt, libération dans l'ordre, échec = place libérée).
  Les cibles `ArrangementClipAt` et `SectionClipAt` ont un champ `order` ;
  `BrowserSampleDecodeError` porte la place du fichier. Tests : 4 de la porte,
  4 au niveau de l'application. `foniq-ui` 2 502 tests, clippy propre.
- Suite du chantier : trou supprimé (`drop_origins`, `run_on` : chaque fichier suit
  la vraie fin du précédent, premier en échec compris) ; l'attente d'un fichier
  rapide derrière un lent est gardée comme choix, avec un message dans la barre
  d'état. `foniq-ui` 2 506 tests, clippy propre.
- Chapitre 2 : rien de ce qui demande l'oreille, la souris dans la vraie fenêtre,
  un autre système ou un vrai clavier n'a pu être vérifié ici. Vérifié par les
  tests : `cargo test --workspace --lib` (hors plugin-host) 4354 réussis, 0 échec ;
  `foniq-plugin-host` (pont, latence, compensation, sorties de notes) sans échec ;
  clippy `-D warnings` sur `foniq-ui` propre. `cargo clean` non lancé (build complet
  trop long) ; `compile-on-stop.sh` n'a pas pu tourner avant la correction du CRLF.

## Demande : vérifier la fiabilité du Key Finder (07/12/2026)

- Profils de Krumhansl et de Temperley, orientation des 24 tonalités, mémoire et
  silence : vérifiés, justes. Défaut trouvé en mesurant : le chroma sommait les
  bins de la FFT, donc le bruit (cymbales, distorsion) pesait selon la densité
  de bins (≈ ∝ fréquence) et faisait pencher vers le haut de la plage.
- Correction : `strongest[128]` (le bin le plus fort par demi-ton), moins
  `floor_around` (25ᵉ centile des demi-tons voisins, limités à `range`, la plage
  lue ; sans cette limite les zéros hors plage abaissaient le plancher aux
  bords). Mesuré avant/après sur des textures synthétiques + bruit blanc :
  0 dB 8/12 → 12/12, −6 dB 6/12 → 12/12.
- Accord automatique : `follow_tuning` (avant le repliement du bloc) cherche les
  pics tonals (3× le plancher local, 150 Hz à 4 kHz), place chacun au dixième de
  bin par parabole sur le log, et fait la moyenne des écarts au demi-ton de 440
  comme des angles, mémoire de Memory. L'accord ne bouge que si l'accord entre
  pics dépasse 0,5 ET 3/√(nombre effectif de pics) : sans cette seconde règle
  quelques pics de bruit « s'accordaient » par hasard (+16 centimes sur du bruit
  blanc). Nouveau réglage `AUTO_TUNE` (indice 4, défaut 1) : les projets
  enregistrés avec quatre valeurs prennent le défaut ; deux préréglages le
  coupent. `KeyFinderEffect::tuning_in_use()` donne l'accord employé.
- Défaut trouvé en chemin : `near` (poids d'un bin selon sa distance à la note)
  était une cloche calée sur le centre du bin ; un pic grave entre deux bins
  perdait jusqu'à 40 % selon la grille. Plateau de ±25 centimes.
- Reste : un bruit seul est encore nommé (confiance moyenne 44 %) ; pas de seuil
  sûr sans corpus annoté. Jamais essayé sur de la vraie musique, ni sur 44,1 ou
  96 kHz (à 96 kHz les bins font 5,9 Hz : les notes graves se confondent).
  Les tests de régression ont été vérifiés par les mesures avant/après ci-dessus,
  pas en relançant les nouveaux tests sur l'ancien code.

## Demande : la pré-écoute repart du début, gros WAV encore lents (07/12/2026)

- Bug : `start_browser_audition` reprenait `audition_position_frames`, la dernière position de l'ancienne voix (un événement du moteur la remet à jour tant qu'elle joue), et le nouvel échantillon démarrait donc au milieu. Ajout de `audition_start_at`, posé seulement par un curseur glissé à l'arrêt (`on_seek_browser_preview`) et par le changement de traitement du même échantillon (`continue_playing_here`) ; `select_source` le remet à zéro.
- Mesures sur vos WAV : tête de 3 s en 4 à 6 ms, mais 61 ms de rééchantillonnage quand le moteur n'est pas à la fréquence du fichier, et 4 à 5 s pour le fichier entier de 4 minutes. La tête de 3 s s'arrêtait donc avant l'arrivée du fichier converti. Étapes maintenant : 3 s, 30 s, fichier entier (`STAGE_SECONDS`), chacune glissée sous la précédente si elle est plus longue.

## Demande : barre de défilement horizontale dans l'Arrange, barres plus hautes (07/12/2026)

- `ArrangeScrollbar` (canvas, `widgets/timeline/arrange_scrollbar.rs`) est une ligne de plus sous la règle du temps de la vue Arrange ; le dessin et la poignée sont communs avec l'éditeur audio (`widgets/horizontal_bar.rs`). La hauteur minimale de l'Arrange (`ARRANGE_ONE_TRACK_VISIBLE_HEIGHT`) compte cette ligne.
- Épaisseurs : barres des listes `quiet_scroll::HORIZONTAL_THICKNESS` = 7 px (+3), canvas 15 px et poignée 9 px (+3). `CHAIN_BAR_W` suit, le jeu sous les cartes de la chaîne passe de 8 à 5 px.

## Demande : pré-écoute plus réactive (07/12/2026)

- Cause : le fichier entier était décodé (tâche de fond, pas sur le thread de l'interface) avant le moindre son : 330 ms pour un MP3 de 233 s. Le moteur lit déjà depuis la mémoire sur le thread audio.
- `decode_audio_file_head` (foniq-audio-io) s'arrête après N secondes (7 ms pour 3 s). `decode_for_audition` lance la tête et le fichier entier ensemble ; la tête démarre l'audition (`AuditionHead::Waiting` puis `Playing`), le fichier entier arrive par `LocalSamplePreviewReady` et `take_over_from_head` l'envoie par `EngineCommand::ReplaceAuditionAudio`, qui change l'audio de la voix en gardant la position. Le moteur renvoie l'ancien tampon par `RetiredAudioBuffer`.
- Un fichier entier qui arrive avant la tête, un Stop, ou un autre fichier choisi entre-temps (numéro de requête) : la tête n'est pas jouée ou le remplacement est abandonné.
- Pré-chargement : les flèches décodent la ligne suivante (`prefetch_preview`, un fichier à la fois) dans le cache existant (6 entrées).

## Demande : limites de la vue Pitch et barre de défilement de l'éditeur audio (07/12/2026)

- Barre de défilement horizontale : l'éditeur audio du rack n'en avait pas après un zoom. `ClipEditorView::scrollbar` et `scrolled_by_thumb` font le calcul (la barre représente tout ce qui se défile : longueur atteignable plus partie visible), `widgets/audio_clip_scrollbar.rs` la dessine en bas et prend le clic et le glissement.
- Vue Pitch éditable : glisser une barre déplace la note (`PitchEdit::MoveTo`), double clic la ramène au demi-ton (`Snap`), Maj + clic retire sa dérive (`Straighten`). `app/pitch_edit.rs` refait l'audio avec `correct` hors de l'interface, l'écrit en WAV flottant dans `renders/`, `apply_pitch_edit` le pose sous le clip (`ReplaceClipBuffer`) après une étape d'annulation. Refusé sur un clip warpé, étiré ou transposé (leur rendu repart de la source).
- Sauvegarde : `Project.pitch_view` (liste piste, clip), omise du fichier quand vide, relue à l'ouverture.
- Sections : l'éditeur est le même ; testé sur la timeline de Perform.
- Accords et bruit : `foniq-core/src/pitch_purity.rs` écarte une lecture dont le spectre n'est pas celui d'une voix (racine commune d'un accord, énergie entre les multiples). Une quinte ou une octave simultanées restent indiscernables d'une seule note.
- Essais : voix synthétique avec formants, souffle, gigue, vibrato et attaque en glissando (`pitch_correction_voice_tests.rs`). Pas d'enregistrement réel dans le dépôt.

## Demande : trois messages « skipping corrupt frame » à la console (07/12/2026)

- Ils viennent du décodeur MP3 de symphonia (`mpa: invalid audio buffer signal
  spec`, `invalid mpeg audio layer`, `huffman decode overrun`) : des trames
  abîmées ou de faux départs de trame dans des octets qui ne sont pas de
  l'audio (étiquettes, pochette, début de fichier). Ce n'est pas une erreur du
  projet : le fichier se charge. Ils ne sortent ni des tests de
  `foniq-audio-io` ni du test MP3 du projet (`stereo-44100.mp3` se décode
  sans une trame sautée) : c'est un fichier à vous, que je n'ai pas.
- Changé dans `decode_media_source` : une ligne par fichier (nom, nombre,
  place de la première) et la trame perdue devient du silence de sa durée une
  fois le son commencé, plafonné à 65 536 échantillons.
- Non résolu : un lecteur de conteneur qui se resynchronise perd la trame sans
  erreur de décodage, donc sans message ni silence (vu sur le MP3 de test avec
  300 octets à zéro : 1152 échantillons en moins).

## Demande : détection, séparation et correction de hauteur sur l'audio (07/12/2026)

- Le dépôt GitHub « celemony-melodyne-6 » n'a pas été repris : Foniq est
  clean-room et rien ne garantit l'origine ni la licence de ce code. Tout est
  écrit ici à partir de méthodes publiques (YIN, PSOLA).
- `foniq-core/src/pitch_correction.rs` : `analyze` lit la hauteur toutes les
  10 ms (le YIN de `audio_to_midi.rs`, rendu `pub(crate)` avec `mono`) et coupe
  en `PitchNote` avec leur courbe en MIDI fractionnaire (cents). Une note est
  coupée par un silence, un saut stable de plus de 0,8 demi-ton ou une
  attaque ; un vibrato qui bouge encore ne la coupe pas.
- `correct` applique une `Correction { target, center_amount, drift_amount }`
  par note, comme les outils Centre et Dérive de Melodyne, en PSOLA : la durée
  est gardée, le reste du son n'est pas touché, une note invalide est ignorée.
  `Correction::to_semitone` et `to_scale` donnent la cible.
- Interface (remplace la première version, un menu « Correct Pitch » qui
  rendait le son corrigé sur une nouvelle piste, retiré : ce n'était pas la
  demande). La demande est l'affichage de Melodyne sur l'audio d'origine : bouton
  PITCH à côté de TIMESTRETCH (`views_audio_clip.rs`), `Message::TogglePitchView`
  / `PitchNotesRead`, état dans `state.view.pitch` (`PitchView`, interrupteur par
  clip, résultat gardé avec une référence faible à l'audio lu pour ne pas le
  retenir), lecture dans `app/pitch_view.rs` (tâche de fond au clic, puis au tick
  quand l'audio du clip a changé), dessin dans `widgets/pitch_notes_overlay.rs`
  (barres arrondies à la hauteur de la note, courbe en trait fin, lignes de
  demi-tons et do nommés, forme d'onde atténuée dessous). Positions par
  `source_to_x`, comme les marqueurs de transitoires.
- Vérifié à l'image : `widgets/pitch_notes_render_tests.rs` dessine le vrai
  widget sans fenêtre (moteur logiciel de `tiny-skia`) ; `FONIQ_PITCH_PNG=<dossier>`
  garde les PNG. Ce rendu a montré un défaut de `analyze` : la 2ᵉ note était
  coupée en deux, l'attaque d'une note étant signalée ~60 ms après son début.
  Une ré-attaque ne coupe plus qu'après 120 ms de note (`REATTACK_AFTER`).
- Pas encore fait : choix d'une gamme, éditeur de notes façon Melodyne,
  annulation d'une analyse en cours, essai sur une vraie voix et à l'écran.
  `cargo clippy` s'arrête sur trois erreurs de `foniq-dsp` (`band_analysis.rs`,
  `rack.rs`), qui ne viennent pas de cette demande.

## Demande : Mute/trim de clip, scope Multiband, Key Finder (06/12/2026)

- Le mute vit dans le moteur (`muted` sur `EngineClip`/`EngineNoteClip`, filtré
  au rendu et dans `groove.rs`) et dans `PreparedClipInsertion`, pour que
  chaque chemin d'`AddClip` le respecte sans le répéter. Persisté par
  `ClipInfo.muted` / `NoteClipInfo.muted` (défaut faux). Ajouter un champ à
  `UiClip` ou à `TimelineClip` casse ~250 littéraux de tests : un script lisant
  les erreurs E0063 de `cargo check --tests` les corrige.
- Trim au playhead : `ArrangementMsg::TrimSelectedToPlayhead { end }` ; la fin
  passe par `op_resize_audio_clip` / `NoteClip::resize`, le début par
  `audio_start_trimmed` / `note_start_trimmed` + `replace_*_clip`.
- Key Finder : DSP sans allocation dans `process` (FFT 16 384, tables
  bin → classe de hauteur refaites sur place quand Tuning ou Low Cut change).
  Le cadran est un canevas sans état, la logique (ordre des quintes, cellule
  d'une tonalité) est testée à part.
- Le scope du Multiband réutilise `BandAnalysis` (partagé avec l'Imager).
- Non lancé : aucune de ces interfaces n'a été vue à l'écran.

## Demande : DSP Imager 4 bandes avec un scope par bande (06/12/2026)

- Effet `EffectType::Imager` (`foniq-dsp/src/imager.rs`) : trois croisements
  Linkwitz-Riley, une largeur mid/side par bande. Le spectre de chaque bande
  est mesuré dans le DSP (FFT 2048, une mesure par 1024 échantillons, 96 barres
  log) et envoyé au moteur par `take_band_spectra` → `EffectBandSpectra` →
  `CardPanelState::band_spectra`. Un seul canevas (`widgets/imager_display.rs`)
  dessine la courbe de largeurs et les quatre scopes alignés sur le même axe
  log, donc déplacer un croisement redimensionne les scopes.
- Les points de la courbe se déplacent à la souris (`plot_points`) : palier
  = Width, poignée de croisement = Xover (gardé entre ses voisins).
- Ajouter un paramètre à un effet existant (Tremolo Sync, DeEsser Listen) ne
  casse pas les anciens projets : les valeurs manquantes prennent le défaut.
- Trois limites du chapitre 3 levées : Tremolo Sync, DeEsser Listen, DeEsser
  vumètre de réduction.

## Demande : séparation IA sur les processeurs sans AVX2 (06/12/2026)

- `foniq-stem-worker` : `system-ort` devient la fonction par défaut,
  `bundled-ort` (bibliothèque téléchargée par `ort`, AVX2 requis) reste en
  option. Le worker cherche ONNX Runtime dans `ORT_DYLIB_PATH`, puis
  `../lib/foniq` (disposition du `.deb`), le dossier du worker, puis les
  dossiers système ; `libonnxruntime_providers_*` est écartée.
- `scripts/fetch_onnxruntime.py` (bibliothèque standard seule) tire la roue
  officielle de Microsoft 1.21.0 sur PyPI, vérifie sa somme SHA-256 et en
  extrait la bibliothèque et les licences (`ONNXRUNTIME-*.txt`). Utilisée par
  la CI (tests : `ORT_DYLIB_PATH` écrit dans `GITHUB_ENV`) et par `release.yml`
  (dossier `target/onnxruntime`). Un `cargo deb` local demande de lancer le
  script d'abord.
- Vérifié : la disposition du `.deb` (`usr/bin` + `usr/lib/foniq`) charge bien
  la bibliothèque livrée (lue dans `/proc/PID/maps`) et sépare 30 s ; le
  dépôt `microsoft/onnxruntime` répondait 404 depuis ce poste, d'où PyPI.
- Non vérifié : Windows, macOS, `cargo deb`, la CI, signature macOS de la
  bibliothèque.

## Demande : améliorer les stems IA par le calcul (05/12/2026)

- Cause du mauvais résultat : le modèle ne tournait pas. L'ONNX Runtime
  précompilé que `ort` télécharge exige AVX2 ; ce poste (Xeon E3-1245) n'en
  a pas, le worker mourait en SIGILL et FONIQ repassait sur la séparation
  intégrée en ne le disant que dans la barre d'état.
- `foniq-stem-worker` : fonction par défaut `bundled-ort` (comme avant, plus
  un test AVX2 qui renvoie une erreur claire) ; fonction `system-ort`
  (`load-dynamic`, API 21) qui charge `libonnxruntime.so*` du système ou
  `ORT_DYLIB_PATH`. Construire :
  `cargo build --release -p foniq-stem-worker --no-default-features --features system-ort`
  (un `cargo build --workspace` en mode release réécrit ce worker avec la
  version par défaut).
- Banc de mesure (temporaire, retiré) : 30 s de Meridian, Rainy Window,
  Fractal Bloom et Anthem rendues avec leurs stems vrais (batterie, basse,
  autres ; pas de voix). SDR moyen batterie / basse / autres :
  intégrée 0,1 / 4,4 / 4,1 (2,9) ; HT-Demucs 14,4 / 11,6 / 6,4 (10,8) ;
  HT-Demucs + Wiener multicanal 10,4 / 10,3 / 5,9 (8,9) ; + masques de la
  séparation intégrée 8,3 à 8,7. L'affinage hybride a donc été retiré :
  il rend des stems qui s'additionnent au mélange mais moins séparés.
- Fractal Bloom reste mal séparé par les deux (basse 1,3 dB) : l'acid et la
  basse roulante se partagent le même registre.

## Demande : démos Lofi, Psytrance et Minimal (05/12/2026)

- Trois générateurs dans `crates/foniq-ui/examples/` (`make_lofi_demo`,
  `make_psytrance_demo`, `make_minimal_demo`), sur le modèle de Meridian et
  avec `demo_kit`. Chaque générateur doit utiliser tout `demo_kit`, sinon
  Clippy signale du code mort.
- **Rainy Window** (Lofi, 80 BPM, la mineur, 64 mesures) : swing écrit à la
  main (doubles croches impaires +0,045 temps), piano FM, Tremolo et Chorus,
  vibraphone Mallets, pluie en bruit filtré, Bitcrush et Tape sur la
  batterie, Vinyl sur le master, salle par la Convolution (Studio).
- **Fractal Bloom** (Psytrance, 145 BPM, mi phrygien, 128 mesures) : basse
  roulante sur les trois doubles croches après chaque kick, acid Hybrid
  (ladder résonant, glissé) dont la coupure est automatisée, arpège en
  croches pointées, pad Wavetable, Convolution Hall.
- **Quiet Machinery** (Minimal, 124 BPM, la mineur, 96 mesures) : rims et
  blips placés par un brouillage fixe (`chance`), accord dub envoyé dans un
  écho dont le départ est automatisé, basse courte en contretemps.
- Mixage vérifié par mesure (rendu complet, crête et RMS par 8 mesures et
  par piste), pas à l'oreille : crêtes à −1 dB (Maximizer), sections calmes
  plus basses de 7 à 13 dB. Premier passage : basse du Lofi trop forte de
  6 dB, charleys et claps trop bas partout, crashs décalés des sections.
- Livrées dans les paquets (`.deb`, macOS, archives, Windows), le README, et
  couvertes par `every_track_of_the_demo_projects_is_heard`.

## Demande : Clippy sans aucun avertissement, ancien nom retiré (05/12/2026)

- `cargo clippy --workspace --all-targets --all-features` : zéro
  avertissement sous Linux (le code propre à Windows et macOS n'est vérifié
  que par l'intégration continue). Corrigés : boucles indexées
  (`hybrid_voice.rs`, `vocoder.rs`, `engine_chains.rs`, `convolution.rs`),
  `is_multiple_of`, `as_deref_mut` inutile (`render_execute.rs`), `matches!`
  sur `None` (`clip_slot.rs`), comparaison niée (`modulator_display.rs`,
  NaN toujours écarté), attributs `allow(dead_code)` en double, emprunts
  inutiles et type complexe dans les tests de `foniq-plugin-host`.
- Ancien nom : choix de l'utilisateur, **tout retirer** sauf un crédit à
  l'auteur d'origine dans la section Licence du README (exigé en esprit par
  la GPL v3, section 5a). Ne s'ouvrent plus : les projets `.vibez`. Ne sont
  plus repris : les réglages de l'ancien dossier. Le paquet `.deb` ne
  remplace plus l'ancien, l'installateur Windows ne retire plus ses
  fichiers. `.vzp` et `.fon` s'ouvrent toujours. Les tests qui prenaient
  `.vibez` comme projet JSON prennent `.json`.
- `effect_type_all` attendait 31 effets : 35 depuis la Convolution, le
  Tremolo, le DeEsser et le Transient Shaper.
- `silent_stopped_chains_stay_on_the_audio_thread_until_one_sounds`
  échouait sous charge (le thread audio faisait seul l'unique travail
  lent) : les trois chaînes sonnent, 1 ms chacune.

## Demande : tout le projet visible en Arrange à l'ouverture (05/12/2026)

- `App::frame_whole_song` (`app/update_view.rs`) cadre de 0 à la fin du
  dernier clip (`song_beats`) dans la largeur des pistes, appelé par
  `route_project_loaded`. Un projet vide garde sa vue.
- Un projet ouvert avant que la fenêtre ait donné sa taille (ouverture au
  lancement) est recadré au premier `WindowResized`
  (`frame_song_on_resize`, effacé par tout zoom ou défilement du
  producteur). Les redimensionnements suivants ne touchent plus la vue.
- Seul l'axe du temps est cadré : les hauteurs de pistes enregistrées sont
  gardées. Test : `an_opened_project_shows_whole_in_arrange`.

## Demande : reverb à convolution et effets de Cubase manquants (05/12/2026)

- Source : référence des plug-ins de Cubase Pro 15 sur steinberg.help
  (REVerence : Pre-Delay, Time Scaling, Size, ER Tail Split, ER/Tail Mix,
  Reverse, Auto Gain, EQ Low/Mid/Hi). L'ancienne adresse
  `/r/cubase-pro/14.0/en/plug_in_reference/...` répond 404 ; la bonne est
  `/r/cubase-pro/cubaseplugref/15.0/en/...`.
- Convolution : `convolution.rs` (moteur), `convolution_space.rs` (espaces).
  Tête directe de 64, partitions de 64 jusqu'à 2048, puis de 1024 dont la
  somme est étalée sur les 16 blocs de 64 qui précèdent leur écoute (les
  entrées nécessaires sont connues un bloc long à l'avance). Deux noyaux :
  `Swap::Armed` calcule le nouveau à côté de l'ancien pendant un bloc long,
  `Swap::Fading` les fond pendant le suivant. Le test d'exactitude compare à
  `tap()` passé dans l'EQ.
- Un effet coûteux à construire ne doit jamais l'être dans une vue : lire
  les paramètres par `foniq_dsp::factory::param_descriptors`.
- Galerie : `cargo run -p foniq-ui --features dev-gallery --example
  convolution_device` (Convolution, Tremolo, DeEsser, Transient Shaper),
  capture par `import -window root -crop ...`.
- Effets de Cubase encore absents, par intérêt : Shimmer, Octaver, Rotary,
  MultiTap Delay, GEQ (égaliseur graphique), Tuner (priorité 32), WahWah,
  Tube Compressor ; instruments : Padshop (granulaire). Import de RI par
  fichier pour la Convolution et le Cabinet.

## Demande : release 1.1 et captures du site (05/12/2026)

- Captures : FONIQ lancé avec `XDG_CONFIG_HOME` isolé, fenêtre démaximisée
  puis 1600 × 1000 par Xlib, clics XTest (ajouter 26 px de barre de titre),
  `import -window`. Les raccourcis avec Ctrl n'arrivent pas par XTest
  (clavier AZERTY) : zoomer en tirant le bord du cadre de la vue d'ensemble.
- Un clic sur une case de clip peut viser son bouton d'enregistrement :
  cliquer sur le nom du clip.
- Non versionnés exprès : `third_party/AI model/` (460 Mo, au-delà de la
  limite GitHub) et `assets/sample/` (licence de distribution inconnue).

## Demande : faire planter FONIQ et le fiabiliser (05/12/2026)

- Méthode : tests d'entrées hostiles qui rassemblent tous les échecs en un
  passage (`catch_unwind` par appareil), du plus bas (effets, instruments,
  analyse MIDI) au plus haut (projet abîmé ouvert dans `App`, vue, rendu,
  sauvegarde). Effets et instruments ont tout encaissé ; les défauts étaient
  dans le chemin des notes, l'analyse MIDI et l'hébergement des plugins.
- Une hauteur > 127 n'est filtrée qu'à la planification (`groove.rs`,
  `schedule_on/off`) et à l'entrée MIDI : le reste du moteur suppose 128
  touches. Ne pas ajouter de voie de notes qui contourne ces deux points.
- `cargo run` ne construit que `foniq` : avant ce jour les plugins tournaient
  alors dans le processus. `foniq --plugin-bridge` / `--plugin-scan` servent
  d'assistants intégrés ; `in_app_helper` exige que l'exécutable s'appelle
  `foniq` (un binaire de test ne peut pas se relancer ainsi).
- Gestes vers les plugins : `MidiExpression` (core), méthode `expression` sur
  `Instrument` et `PluginInstance`, commande `ExternalExpression`. Les
  instruments intégrés gardent `set_pitch_bend`/`set_modulation`. Le plugin de
  test CLAP renvoie chaque message MIDI comme une note (statut en hauteur,
  valeur en vélocité) ; celui en VST3 déclare `IMidiMapping` (ids 1001 à 1003)
  et expose `fixture_expression_value`.
- Non vérifié : un vrai clavier sur Surge XT ou Odin2 (chapitre 2 de BUGS.md).

## Demande : son seulement à 44,1 kHz sous Linux, mixeur tronqué en plein écran (04/12/2026)

- Banc de mesure : FONIQ lancé avec `XDG_CONFIG_HOME` isolé, touches
  envoyées par XTest, sortie enregistrée par `pw-record --target
  alsa_playback.foniq`. Attention : Ctrl+K bascule le métronome et l'état
  reste d'un lancement à l'autre ; mes premières mesures alternaient son et
  silence pour cette seule raison.
- À l'ouverture, toutes les fréquences sonnent (44,1 à 96 kHz, démo et
  projet de l'utilisateur). La sonde cpal confirme le changement à chaud.
- Cause : au changement à chaud, un projet sans audio n'était pas rechargé,
  ses appareils restaient à l'ancienne fréquence et le moteur les taisait
  (« Device was activated at a different sample rate »). Revenir à 44,1 kHz
  rendait le son. Corrigé dans `project_sample_rate.rs`.
- Sous gdb, lancé comme enfant (ptrace_scope = 1 autorise ses descendants) :
  `gdb -batch -ex run -ex 'thread apply all bt' --args target/release/foniq`.
- Mixeur sous Arrange : les tranches s'étiraient à la carte du Mix, plus haute
  que le panneau quand un appareil est affiché. Corrigé dans
  `mix_strip_height`.

## Demande : l'interface se fige par moments en lecture (04/12/2026)

- Instance ouverte non attachable (ptrace interdit) : état du thread de
  l'interface relevé par `/proc/<pid>/task/<pid>/wchan` toutes les 5 ms. Il
  attendait dans `jbd2_log_wait_commit`, juste après des écritures de
  `ui.json` et `plugins.json` ; le projet ouvert (`D&B.foniq`) fait 327 Mo et
  s'auto-sauvegarde.
- Sonde sans fenêtre sur ce projet (retirée ensuite) : une image de lecture
  coûte 2 ms en moyenne, préparer une sauvegarde moins de 0,2 ms.
- Corrigé : ces deux fichiers s'écrivent sur un thread à part
  (`background_save.rs`) ; journal des gels `ui-stalls.log` dans le dossier
  des préférences (`ui_stall.rs`) pour toute autre cause. L'instance ouverte
  tourne encore l'ancien binaire : il faut la relancer.
- Le binaire release de l'utilisateur n'a pas `foniq-plugin-bridge` : Surge XT
  est chargé dans le processus.
- Trois limites levées : enveloppe AD/AR du Hybrid Synth, LFO rapide
  (60 i/s, traînée), listes Carrier et Cabinet.

## Demande : un instrument comme Polymer de Bitwig (04/12/2026)

- **Hybrid Synth**, neuvième instrument intégré : un oscillateur (Classic,
  Swarm, Pulsar, Sines, Wavetable) réglé par Shape et Timbre, sub, bruit ; un
  filtre (Ladder, SVF, Comb, Vowel, Off) avec Character, Key Track et son
  enveloppe ; enveloppe d'amplitude ADSR, AD ou AR ; Poly, Mono, Legato, Glide.
- Nom et presets propres à FONIQ, rien de repris de Bitwig. Les modules de
  Polymer sont cités de mémoire : leur liste exacte varie selon les versions
  (Bitwig en ajoute). FONIQ en garde cinq de chaque côté.
- Carte refaite à la demande (« très moche ») : modules côte à côte comme
  Polymer, dans la mise en page du Subtractive Synth (onglets en largeur
  moyenne et compacte). Vérifiée par rendu logiciel en PNG
  (`FONIQ_CARD_SHOTS=dossier cargo test -p foniq-ui hybrid_card_pictures --
  --ignored`), puis dans la vraie fenêtre (Windows, piste de la démo
  Northern Signal passée en Hybrid Synth) : carte complète, glisser sur
  l'affichage Oscillator règle Shape et Timbre, potards à l'unisson. Swarm
  dessine la scie centrale et, en léger, les six scies désaccordées.
- Rendu par segments au bit près, aucune allocation au rendu, 14 presets
  testés. À écouter dans l'application (BUGS.md, chapitre 2).

## Demande : la charge CPU reste haute après l'arrêt (04/12/2026)

- Mesuré, pas estimé : application release sur Northern Signal, CPU du
  processus par thread ; avant/après, l'ancien comportement rejoué dans le même
  binaire. À l'arrêt : 62 % d'un cœur → 20 % ; en lecture : inchangé (≈ 80 %).
  Chiffre affiché par FONIQ à l'arrêt : 24 % → 17 %.
- Le moteur coûtait autant avant la lecture qu'après l'arrêt : ce n'est pas la
  lecture qui laissait quelque chose allumé, c'est l'arrêt qui coûtait trop.
- Trois causes : pool multi-cœur réveillé à chaque bloc pour rien, instruments
  intégrés appelés une fois par trame, effets à sidechain jamais au repos.
  Queues de réverbe et de delay, notes au clavier : inchangées.
- Sonde gardée : `render::measure_stop_load` et le test ignoré
  `stop_load_of_the_demos` (`cargo test --release -p foniq-ui stop_load --
  --ignored --nocapture`).
- Le chiffre CPU de la barre ne compte que le callback audio (chapitre 3 de
  BUGS.md).
- Suite acceptée « si la fiabilité n'en souffre pas » : en lecture aussi, les
  instruments intégrés sont rendus d'une note à la suivante (pas pendant un
  Note Repeat). Son identique au bit près, vérifié pour les huit instruments
  avec et sans arpégiateur. Gain faible en lecture (25,2 → 24,5 % d'un cœur
  pour Northern Signal) : le coût est le calcul des voix.

## Demande : modèle HT-Demucs et trois limites (04/12/2026)

- Le vrai HT-Demucs était refusé (nombre de stems non fixé dans le fichier) :
  le worker le lit dans la première réponse du modèle.
- Limites levées : file de Humanize (256 événements, ordre de chaque touche
  gardé : une note bloquée corrigée), rack sur plus de deux canaux (première
  paire travaillée, canaux 3 à 8 retardés), Panic remet les molettes au repos.

## Demande : du son joue tout seul avec un clavier Arturia branché

- Constaté sur la machine : Foniq sortait un do 4 continu, le MicroLab
  n'envoyant rien. Cause : tri des notes d'un plugin qui plaçait le
  relâchement avant l'appui à la même position ; une frappe brève restait
  tenue. Corrigé pour CLAP, VST3 et le pont (`sort_by_frame`).
- La note déjà bloquée dans l'instance ouverte se libère en rejouant la
  touche, ou en relançant Foniq avec la correction.
- Limites levées : pitch bend et vibrato d'Analog Drums, Tape, Exciter et
  Microshift sur huit canaux, aide au survol des actions des cases de clip.
- Bouton Panic ajouté ensuite (barre de contrôle, Ctrl+Alt+P), sur le
  modèle du Reset MIDI de Cubase : relâchement des 128 touches de chaque
  instrument, répétitions arrêtées, touches tenues oubliées.
- Reste : plugins sans pitch bend.

## Demande : écran d'accueil, points des courbes, navigation, noms de notes

- Piano roll : chaque touche est nommée (do plus grand).
- Aperçu d'accueil : clips warpés, étirés, transposés, Sampler, Drum Rack et
  audio DAWproject audibles. Restent muets : les plugins.
- Modèle par défaut suivi par son empreinte quand il est renommé dehors.
- Double-clic sur un clip : rouvre son éditeur ; repos des effets réglé par
  effet (Delay 20 s, Echo 10 s).
- Points à la souris : module `widgets/plot_points.rs` (trait `PlotPoints`) ;
  un nouvel affichage n'a qu'à dire où sont ses points et ce qu'un geste
  règle. Branché sur quinze effets et la Position de Wavetable.
- Saut calé sur la mesure pendant une Capture : attend la mesure, ferme la
  Capture au saut.
- Barre de contrôle : une rangée dès 1640 px (transport compact jusqu'à
  1776).
- Restent des choix : lecture la plus proche de Warp, chargement différé du
  modèle par défaut, piste muette après une panique, axes de temps sans point.
- Rien n'a été essayé dans la vraie fenêtre (chapitre 2 de BUGS.md).

## Demande : limites « Fichiers manquants, mises à jour et stems »

- Levées : pédale de Mallets (réglage Pedal), image stéréo des stems par
  tranches de 8 s, stems de plus de deux canaux, progression et annulation de
  la séparation, rendus d'un projet sans nom dans Documents/FONIQ, recherche
  des fichiers manquants sans plafond (Stop) et choix du bon fichier, « Save
  and install », sommes SHA-256 exigées après 1.0.0.
- Restent, avec leur raison dans BUGS.md : basse et grosse caisse tenue,
  une seule voix suivie, modèle tenu en mémoire, multi-core des pistes liées
  (ordonnancement en vagues à faire dans le code temps réel), paquets non
  signés (certificat ou clé de CI nécessaires), choix assumés (piste mise en
  sourdine, `/usr`, séparation sans modèle appris, attaques).
- Lignes « à vérifier » rangées au chapitre 2 (elles étaient tombées dans le
  chapitre 3).

## Demande : plein écran

- Icône en haut à droite de la barre (agrandir ; réduire et allumée en
  plein écran), aussi F11, réglable dans les raccourcis.
- Le mode réel de la fenêtre est relu à chaque clic ; il n'est pas gardé
  d'une session à l'autre.
- Non essayé dans la vraie fenêtre (chapitre 2 de BUGS.md).

## Demande : boutons sous l'Arrange, pré-écoute Raw/Warp, CPU à l'arrêt

- Deux boutons à droite de l'aide (barre du bas, vue Arrange seulement) :
  éditeur et rack, console. Un clic montre ce panneau, un second le masque ;
  les deux éteints, le séquenceur prend toute la hauteur. Le choix est gardé
  dans les réglages de l'interface.
- Raw → Warp doublait le tempo : la boucle était lue à moitié de son tempo
  (87 au lieu de 174) par la détection, qui préfère les tempos proches de 120.
  Warp prend maintenant la lecture (moitié, double) la plus proche du tempo
  du projet, sauf tempo écrit dans le nom.
- À l'arrêt, les effets natifs restés silencieux 4 s se reposent ; les
  instruments et les plugins sont toujours calculés (une note jouée sonne
  toujours) ; toute commande ou la lecture les réveille immédiatement.
- Non essayé dans la vraie fenêtre ni mesuré au gestionnaire des tâches
  (chapitre 2 de BUGS.md).

## Demande : aperçu, clips warpés au tempo, signature des scènes, onglets de Perform

- Aperçu de l'écran d'accueil (modèles, projets récents, DAWproject) :
  - une bande dessine les clips de chaque piste, à la couleur de la piste ;
  - le bouton Listen rend en arrière-plan les 20 premières secondes de
    l'Arrange, sans plugins (comme le Browser de Live qui écoute un Set),
    et les joue sur le bus d'écoute. Il s'arrête en quittant l'écran ;
  - un DAWproject a désormais son aperçu (`dawproject::preview` lit la
    structure sans extraire l'audio).
  - Restent muets : plugins, clips warpés ou étirés, samples du Sampler et
    des pads, audio d'un DAWproject (chapitre 3).
- Clip warpé et tempo changé en lecture : le moteur lit l'ancien étirement
  plus vite ou plus lentement (`EngineClip::tempo_rate`) jusqu'au nouveau.
  Le clip reste sur ses temps, avec une hauteur décalée quelques instants
  (Live étire en direct ; c'est l'écart restant). Dans la vue Clips, le
  moteur règle lui-même les clips warpés (`follows_tempo`).
- Signature d'une scène : décomptes, bornes des prises, longueurs
  d'enregistrement, follow actions et piano roll la suivent ; la capture
  vers l'Arrange écrit les signatures jouées.
- Perform : onglets Track Mutes et Instrument retirés, F1 à F3 aussi. Leur
  code interne reste, inaccessible.
- Rien n'a été écouté ni essayé dans la vraie fenêtre (chapitre 2).

## Demande : bugs de BUGS.md, moteur en multi-thread, recherche de bugs, conception des appareils

- Bugs du chapitre 1 de BUGS.md : aucun ne se corrige d'ici (sortie ALSA à
  essayer sous Linux, exécuteurs de GitHub, paquet macOS 0.9.0, vidéo).
- Moteur en multi-thread :
  - les fils de calcul héritent de l'échéance du bloc : un plugin du pont
    calculé sur un fil n'attend plus sans limite ;
  - une piste qui panique se tait, avec ou sans fils, et l'interface est
    prévenue. Avant, une panique sur un fil laissait un demi-bloc dans les
    tampons et, sans fils, elle arrêtait tout le moteur ;
  - le callback audio rattrape une panique du moteur : la sortie se tait et
    l'interface affiche de sauvegarder puis de relancer FONIQ. Relancer
    seulement la sortie ne suffit pas, le verrou du moteur reste empoisonné ;
  - CLAP sur les fils : le rôle « audio » est posé à chaque appel, donc
    correct.
- Recherche de bugs :
  - un NaN ou un infini sortant d'un plugin restait pour toujours dans
    chaque reverb ou delay placé après. Les sorties de plugin sont
    nettoyées, une alerte par instance ;
  - la sortie vers la carte ne reçoit plus jamais de NaN ;
  - un export qui panique rend désormais ses plugins au thread principal ;
  - le message d'échec d'un appareil nomme la piste au lieu de son
    identifiant.
- Conception des appareils (règle : « points à la souris sur toute courbe
  réglée par des potards ») :
  - enveloppes éditables dans Subtractive, Wavetable, FM et Sampler, y
    compris dans un pad de Drum Rack. L'éditeur partagé envoie maintenant au
    bon appareil ; avant, il visait toujours l'instrument de la piste ;
  - coupure du filtre déplaçable dans Subtractive, Wavetable et Sampler ;
  - Reverb : la fin de la ligne à −60 dB règle Size, le début de la queue
    règle Pre-delay (en ms) ;
  - Delay : le premier retour règle Feedback.
  - Restent sans points : Echo, Phaser, Auto-Pan, Drive, Limiter, Duck,
    Bitcrush, Chorus, Flanger et les autres effets simples, la position de
    Wavetable. Ils sont notés au chapitre 3.
- Rien de tout cela n'a été essayé à la souris ni écouté.

## Demande : une démo Drum and Bass avec une vraie mélodie

- « Amber Meridian » (`assets/demo-meridian.foniq`, 172 BPM, do mineur,
  128 mesures) : mélodie de huit mesures au clavier (intro, break, outro),
  puis au lead wavetable, doublée aux cloches FM dans le second drop ; plucks
  à trois contre quatre, nappes, sub et basse roulante, reese au second drop.
  Grille i, VI, iv, v (do m, la bémol, fa m, sol m), deux mesures par accord.
  Générateur : `make_meridian_demo`.
- Distincte de « Northern Signal » : autre tonalité (fa dièse mineur là-bas),
  autre grille (i, VI, III, VII), autre mélodie et autres basses.
- Seulement des instruments et effets intégrés (Analog Drums, Subtractive,
  FM, Wavetable ; Mallets, encore en cours, n'est pas utilisé), aucun
  échantillon.
- Listée avec les autres : test des démos, README, `Cargo.toml` (paquet
  Debian), `release.yml` (trois paquets) et installeur Windows.
- Non écoutée.

## Demande : remédier à toutes les limites de BUGS.md

Fait en une session, sur environ 150 limites ; les autres restent notées dans
BUGS.md (chapitre 3) :

- Sortie ALSA (chapitre 1, « plus de son hors 44,1 kHz sous Linux ») : non
  reproduite ici. Garde-fous dans `third_party/cpal-alsa` : fréquence prise
  par la carte relue et refusée si elle diffère, tampon « au plus proche ».
  **À essayer sous Linux** à 48 et 96 kHz ; non compilé sur ce poste (le
  backend ALSA ne se construit que sous Linux), signatures vérifiées dans
  `alsa` 0.9.1.
- Levées : nom « Samples » dans Results, titre des clips d'automation,
  témoin d'écrêtage maintenu jusqu'au clic, zoom du Visual Mix gardé, master
  et groupes dans le Visual Mix, repli de la carte Modulators, probabilité
  retirée à chaque tour de la boucle d'Arrange, suréchantillonnage de Tape et
  Exciter, trémolo et largeur stéréo de Mallets.
- Suite (« continue avec les limites restantes ») : plage Min/Max des
  macros de rack, aimantation en mesures selon la signature (Arrange et
  piano roll), longueurs comptées dans la signature, potards de Velocity et
  Humanize, pastilles superposées du Visual Mix écartées.
- Troisième passe : valeur haute des voies d'automation sous la barre des
  clips, trois largeurs pour la carte Modulators, renommage des voies de
  prise. Laissée : l'automation des paramètres internes d'un rack (moteur et
  renumérotation à reprendre).
- Quatrième passe : anneau de modulation sur les potards, décompte au clic
  droit du métronome, liens suivis par la recherche des fichiers manquants.
  Écartées après examen : le défilement automatique pendant un glisser
  (iced ne donne les bornes d'une zone défilante qu'après un défilement),
  « Performance Time » en temps écoulé (le moteur recalcule la position à
  chaque tempo, d'autres fonctions en dépendent), la comparaison d'un fichier
  retrouvé à l'original (le projet n'en garde ni taille ni durée).
- Bug trouvé en fin de session : une course dans le calcul multi-cœur
  (`render_pool.rs`) pouvait calculer une piste deux fois dans un bloc et
  finir le bloc avant elle. Corrigé, avec un test qui la reproduisait.
- Non faites, et pourquoi : un saut calé pendant une Capture touche aux
  bornes de la capture entendue (risqué sans essai) ; le groupe vidé qui
  descend en bas demande une ancre enregistrée dans le projet ; volume et
  panoramique par élément d'Analog Drums demandent 16 potards sur une carte
  pleine. La plupart des autres sont de vraies fonctions (pitch bend vers les
  plugins, enregistrement des contrôleurs, barre de progression ONNX, réponses
  impulsionnelles du Cabinet…).
- Rien de tout cela n'a été essayé à la souris ni écouté.

# Mémo du 02/12/2026

## Demande : calcul des pistes sur plusieurs cœurs

- Les pistes indépendantes (clips ou instrument, effets, fader) sont
  calculées en même temps ; groupes, retours et master ensuite, comme avant.
- Réglages > Audio > Multi-core processing, activé par défaut ; exports sur
  tous les cœurs.
- Mesuré : ×1,9 avec 3 threads, ×3,8 avec 15 sur 16 pistes chargées ;
  rendu identique au calcul sur un cœur, vérifié échantillon par
  échantillon.
- Pas écouté dans l'application ; à vérifier : charge, craquements, petits
  tampons, plugins.

## Demande : exécutable à part, lien de modèle, multithreading

- `foniq-stem-worker` (nouvelle crate) exécute le modèle avec ONNX Runtime
  (`ort`, lié statiquement) : découpage en segments, recollage, ordre des
  stems, aller-retour à 44,1 kHz. Separate Stems l'appelle, et revient à la
  séparation intégrée s'il manque ou échoue. Ajouté aux paquets.
- Vérifié avec un petit modèle ONNX réel, puis le 04/12/2026 avec le vrai
  HT-Demucs fp16 (sa sortie laisse le nombre de stems ouvert : le worker le
  lit dans la première réponse).
- Modèle proposé : StemSplitio/htdemucs-onnx (fp16, 166 Mo).

## Demande : meilleur compromis sans IA, préparer un modèle ONNX

- La séparation par défaut reste la méthode sans IA (hauteur de la voix,
  filtre de Wiener, excès des coups, harmoniques de la basse).
- Prêt : lecture d'un fichier ONNX sans dépendance (entrées, sorties,
  reconnaissance d'un séparateur Demucs), Réglages > Stems pour le choisir,
  gardé et relu au démarrage, message dans Separate Stems.
- Reste : exécuter le modèle (choix entre la crate `ort` et un exécutable à
  part, paquets, découpage et recollage) ; plan dans `SEPARATEUR_STEMS.md`.

## Demande : REPET-SIM

- Essayé : retire de la vraie voix (moyenne jusqu'à 1,8 dB au lieu de 4,4)
  ; limité aux trames sans voix, +0,01 à +0,06 dB pour une passe de plus et
  environ 60 Mo par trois minutes. Écarté, code retiré, mesures dans
  `SEPARATEUR_STEMS.md`.

## Demande : filtre de Kalman

- Essayé sur le suivi de la hauteur de la voix : de -0,03 à +0,06 dB selon
  le réglage et la chanson, rien de mesurable ; écarté, code retiré, mesures
  dans `SEPARATEUR_STEMS.md`.

## Demande : suivi de hauteur de la voix

- Erreur trouvée dans le banc d'essai : la voix de la chanson d'essai n'en
  était pas une ; chiffres de Vocals précédents faussés. Corrigée, un
  clavier au centre ajouté, tout remesuré.
- Gardé : hauteur de la voix trame par trame ; Vocals limité à ses
  harmoniques, et la basse ne les prend plus. Moyenne 3,53 à 4,37 dB, Vocals
  4,2 à 7,6 dB, Bass -0,1 dB. Le filtre de Wiener, l'excès des coups et les
  harmoniques de la basse restent utiles (remesurés).
- Trois minutes de stéréo : 15,8 s.

## Demande : filtre de Wiener multicanal

- Gardé avec les proportions des masques (puissance 1) : moyenne de 2,84 à
  3,44 dB, aucun stem moins bon, Other +2,1 dB, Vocals +0,2 dB.
- Le filtre classique (masques au carré) était moins bon sur Drums, Bass et
  Vocals, qui partagent la même image au centre.
- Trois minutes de stéréo : 13,5 s au lieu de 8,2 s.

## Demande : transients après séparation

- Mesuré d'abord : pas de pré-écho en trop, mais des attaques qui manquent
  dans Drums (3,4 dB trop bas après chaque coup), parties dans les stems
  tonals.
- Gardé : dans les trames d'un coup, ce qui dépasse l'estimation tonale va
  à Drums. Moyenne de 2,6 à 2,8 dB, attaques plus justes, Vocals -0,1 dB.
- Écartés après mesure : classe résidu, seconde passe courte, gate avant
  les attaques, rendu dans le temps (détail dans `SEPARATEUR_STEMS.md`).

## Demande : Mallets, réglages, stems et vérifications

- **Mallets**, nouvel instrument (modèle : Collision de Live) : une mailloche
  et un souffle frappent huit résonateurs accordés. Sept corps (Marimba,
  Vibes, Glock, Bell, Tine, Plate, Membrane), douze presets. Carte : Modes,
  Decay et Strike, chacun avec des points à la souris ; presser sur Strike
  joue un do 5, glisser déplace la mailloche.
- **Plucked String** : Position (où la corde est pincée), Brightness, Fine ;
  enveloppe et coupure du Loop Filter réglables à la souris.
- **Analog Drums** : Kick Pitch, Kick Click, Snare Tone, Hat Tone ; barres de
  Decay réglables à la souris ; potards rangés élément par élément. Les
  anciens projets gardent leur son (nouveaux réglages à la fin, valeurs par
  défaut identiques au son d'avant).
- **Stems** : réglages choisis sur une chanson aux stems connus, de 1,6 à
  2,6 dB de rapport signal sur distorsion, chaque stem meilleur.
- **Vérifications** : voir BUGS.md, « Vérifié le 02/12/2026 ». Corrigés :
  arbre de Samples dans le Browser, marge du menu contextuel, Voices en
  `8.00`.
- Rien n'a été écouté ; l'application n'a pas été lancée.

## Demande : idées de suhina et déplacement du Visual Mix

Code écrit pour FONIQ, sans rien recopier de suhina, qui ne livre d'ailleurs
ni modèle de stems ni mise à jour automatique terminée.

- Missing Files : à l'ouverture d'un projet, les fichiers audio introuvables
  sont listés et cherchés dans le dossier du projet et ceux du Browser ;
  « Search a folder... », « Locate... », puis « Apply » relie les clips. Aussi
  dans le menu File tant qu'il en manque.
- Mises à jour : « Install » dans l'avis de nouvelle version télécharge le
  paquet de la plateforme, vérifie sa somme SHA-256 si la version publie
  `SHA256SUMS.txt` (nouvelle tâche de `release.yml`), le met en place, puis
  « Restart now ». L'installateur Windows est lancé en silencieux et ferme
  FONIQ ; refusé tant que le projet n'est pas enregistré.
- Stems : « Separate Stems to New Tracks » sur un clip audio, sans modèle
  appris (voir `SEPARATEUR_STEMS.md`).
- Visual Mix : appui sur la molette et glisser pour se déplacer, raccourci
  « Move the Visual Mix view (mouse) » dans Settings > Shortcuts.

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
- Ménage de l'ancien nom fait (détail dans [BUGS.md](BUGS.md)). Hors dépôt, non
  touchés : l'ancien dossier de réglages de `%APPDATA%` (déjà copié) et des
  dossiers à l'ancien nom du dossier temporaire.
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
- Les deux anciens fichiers de plugin à l'ancien nom de `src/bin` ont été supprimés :
  `cargo build --workspace` réussit de nouveau.
- Dernière vérification : 4057 tests réussis, 4 ignorés, aucun échec sur tout le
  workspace ; Clippy et formatage réussis, après nettoyage de `target`.
- Restent d'avant le renommage, non suivis par git et sans effet sur la
  compilation : les anciens dossiers de crates, icônes, fichier `.desktop` et
  script d'installation Windows.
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
  affiche encore l'ancien nom.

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
- L'ancien nom remplacé par `foniq` dans le code ; réglages copiés, l'ancien
  dossier reste.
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
- L'ancien nom ne subsistait que pour lire les anciens projets et réglages,
  remplacer les anciennes installations et dans l'historique. Retiré le
  05/12/2026 (voir le haut de ce mémo).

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
  et tests du pont réparés (module `foniq-plugin-host` retesté avec 1.100.1).
- Entrée dessinée sur la carte Duck ; vu-mètre de sortie à zones et crête
  tenue ; démos ouvertes comme de nouveaux projets (la démo réécrite a été
  remise d'aplomb, copie dans `target/demo-dnb.avant-correctif.foniq`).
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

### 07/12/2026 : pré-écoute des gros WAV, retour au début, barres verticales

- Un WAV de 234 s s'arrêtait après la tête de 3 s : le fichier entier arrivait avant l'étape de 30 s et vidait l'état de la tête. L'état dure maintenant jusqu'au fichier converti ; étapes 3, 30, 120 s puis le tout ; repli sur le fichier depuis son début si la tête a fini avant lui.
- Un nouvel échantillon repart du début par tous les chemins (`begin_audition_load` remet `audition_start_at`, `audition_start_fraction` et la position à zéro). La bascule Raw/Warp garde la proportion jouée, pas un nombre d'images.
- Barres verticales de 4 à 7 px (`quiet_scroll::THICKNESS`) ; curseurs des barres dessinées de 9 à 7 px.
- Warp : un tempo du nom de fichier (« 86BPM ») est lu à l'octave la plus proche du projet comme les autres, et vaut pour un fichier qui n'est pas une boucle. Mesure sur la bibliothèque : le détecteur de tempo double 49 boucles sur 145 (61 à 99 BPM) ; ne pas s'y fier pour l'octave.
- Menus contextuels : ne jamais lire `cursor_x/cursor_y` dans une vue pour placer un menu (position périmée au clic) ; envoyer `AT_POINTER` et laisser `menu_at_the_pointer` la remplir à la mise à jour.
- MIDI en direct : `midir` réveille l'interface (`set_midi_wake`) au lieu d'attendre le tick ; pour mesurer, lancer avec `FONIQ_MIDI_LATENCY=1`. Fait ensuite : notes et pédale partent au moteur depuis le fil du pilote (`app/live_midi.rs`, `foniq-engine/src/live_midi.rs`) ; l'état des touches est partagé (`DirectMidi::keys()`), toute lecture de `held_pitches` passe par lui. Reste : horodatage à l'échantillon.
- Règle d'ordre du MIDI direct (`DirectMidi::unhandled`) : une touche ou la pédale laissée à l'interface (verrou des touches occupé, ou pédale assignée à autre chose / apprentissage MIDI) bloque le jeu direct jusqu'à ce que l'interface l'ait traitée, pour qu'une levée ne double pas un appui qu'elle n'a pas encore joué (note coincée). Impact : normalement nul ; au pire une ou deux notes avec la latence d'avant (réveil de l'interface, moins d'une milliseconde), plus longtemps si l'interface est occupée. Jamais pire qu'avant, jamais de note perdue ou coincée. Non mesuré avec un vrai clavier : lancer avec `FONIQ_MIDI_LATENCY=1` (n'affiche que ce qui passe par l'interface) ; beaucoup de lignes en jeu normal = revoir la règle.
- La préparation Warp augmente le jeton de la demande : les étapes de la tête se règlent donc sur `AuditionHead::Playing(génération)`, pas sur le jeton.
- Test sur le disque : `a_long_wav_on_disk_is_decoded_to_its_last_frame` (ignoré si le fichier est absent ; il vérifie 10 334 688 images).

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
  publication du site, identifiant macOS `io.github.ant25fr.foniq`.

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
- Démo **Drum and Bass** « Event Horizon » (`assets/demo-dnb.foniq`, 172 BPM,
  fa phrygien, 2 min 25), avec les instruments et effets intégrés ; générateur
  `crates/foniq-ui/examples/make_dnb_demo.rs`. Ajoutée aux paquets.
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
  inutile dans `foniq-project/src/dawproject.rs`, une méthode inutilisée
  (`wheel_action_for`) dans `foniq-ui/src/shortcuts.rs`, et la collision de noms
  des binaires `foniq-plugin-bridge` et `foniq-plugin-scan`.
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
- Les formats de fichier sont une crate chacun, hors du moteur : `foniq-project`
  (le modèle `Project`, sans format), `foniq-project-file` (`.foniq`, politique de
  format, sauvegardes), `foniq-dawproject`, `foniq-als`, `foniq-midi-project`,
  `foniq-flp` et `foniq-xml` (arbre XML commun). `scripts/check_layers.py` les
  borne : aucun ne voit le moteur, le dsp ni l'interface. Les tests de fichiers
  abîmés vivent dans chaque crate et partagent `foniq-project-file/tests/fuzz_support`.
- `foniq-session` est complète : elle se place entre le moteur et l'interface
  (elle voit le moteur, le dsp et audio-io ; l'interface la voit). Elle contient :
  le **lecteur de fichiers** `open_project` (tous les formats, utilisé par
  l'interface et la CLI), le **lecteur audio** `player::render_project` (rendu
  hors ligne par le mixeur du moteur, sans carte son ; l'aperçu de l'interface
  l'utilise avec une limite de 20 s), les **commandes de projet** JSON
  (`ProjectCommand` : undo/redo, nom, tempo, pistes, instrument, effets et leurs
  paramètres, clips de notes, notes, `generate_notes`, `save`, `save_as`, `render`),
  et l'**historique** (`ProjectSession`, une étape d'annulation par édition ; un
  rendu ou un enregistrement n'en est pas une). Chaque indice et chaque nombre est
  vérifié ; une commande refusée ne change rien. `foniq-cli` les expose :
  `foniq-cli <fichier> -c '{"command":"set_bpm","bpm":128}' --save out.foniq`
  (ou `--stdin`, `--info`). Sortie : 0 ok, 1 commande refusée, 2 erreur d'usage ou
  de fichier. **Limites** : les plugins tiers sont muets au rendu (dit dans la
  réponse) ; pas de lecture en temps réel ni de transport (cela demande une carte
  son) ; pas de commandes sur les clips audio, l'automation, les sections ni le
  lanceur ; les commandes de fichier prennent des chemins sans restriction (la CLI
  est un outil de l'utilisateur, pas un service).
- **Transport temps réel** (`foniq_session::Transport`) : le moteur d'un projet
  est fabriqué par `foniq_engine::render::live_project`, avec la même préparation
  que le rendu hors ligne (`render_execute::prepare_routing` / `prepare_channels`),
  donc ce qu'on entend est ce qu'on exporte. Commandes JSON : `play`, `stop`,
  `seek{beats}`, `set_loop{start,end}`, `clear_loop`, `metronome{on}`. Deux modes :
  carte son (`open_device`, le flux audio fait tourner le moteur ; la carte doit
  tourner à la fréquence du transport, `Transport::default_device_rate`) ou à la
  main (`pump(frames)`, sans carte, pour les tests). Les commandes passent par
  l'anneau sans verrou du moteur : anneau plein = `Busy`, jamais d'attente.
  CLI : `foniq-cli p.foniq --play 30 --from 16 --loop 16,32 [--metronome]` (`--dry`
  sans carte). **Essayé sur une vraie carte son** : la tête de lecture avance en
  temps réel. **Édition en direct** (`LiveSession` = `ProjectSession` + `Transport`) :
  un réglage que porte une seule commande du moteur (gain, panoramique, mute, solo,
  tempo, paramètre et bypass d'un effet) est entendu aussitôt, sans coupure ; toute
  autre édition, et chaque undo/redo, refait le moteur du projet
  (`Transport::rebuild`) et le remplace dans le flux (`AudioOutputStream::replace_engine`),
  en gardant la tête de lecture, la boucle, le métronome et l'état lecture/arrêt.
  Un rebuild relit les médias (durée = ouverture du projet) et une carte son entend
  un bloc de silence au remplacement. Anneau plein → rebuild au lieu de perdre
  l'édition. CLI : `--live` lit des commandes JSON (projet ou transport) sur l'entrée
  standard pendant la lecture. **Essayé sur une vraie carte son** (pistes ajoutées,
  tempo changé, undo, pendant la lecture). **Limites** : plugins tiers muets ; pas de
  décompte, d'enregistrement ni de lanceur de clips ; les battements affichés sont
  calculés avec le tempo courant (ils sautent quand le tempo change) ; une édition
  qui échoue côté moteur est dite dans `detail` (« edited, but not heard »).
- **`foniq-flp` ne lit que l'en-tête** (version, titre, tempo) ; les ids 156 et 66
  du tempo viennent de la documentation du format, **aucun vrai fichier FL Studio
  n'a été essayé**. L'interface ne l'offre pas encore dans Ouvrir.

## Pistes pour la suite

- Les huit bugs ouverts de la console de mixage (voir BUGS.md), surtout les
  craquements possibles au mouvement d'un fader ou d'un send, le solo sans fondu
  et le fader automatisé impossible à reprendre à la main.
- Dans une section, les fichiers déposés ensemble restent empilés.
- Liens du README, du site et de l'installateur vers le dépôt d'origine, à changer
  quand `ant25fr/Foniq` publiera ses versions.
- Essais à faire à l'oreille et à la souris : liste « À vérifier dans
  l'application » de BUGS.md.
- Proposé sans réponse : définir `foniq` comme binaire par défaut, pour que
  `cargo run` suffise. En attendant :

```bash
cargo run --bin foniq
```

- 11/12/2026 (4e série) : les exports audio/WAV passent par `replace_file` ; les tâches `spawn_blocking` de Section passent par `prepare_playback_source_in_background` (pas de `expect`) ; noms de fichiers de stems bornés à 100 caractères.

- 11/12/2026 : Grid compte 19 modules ajoutables. Nouveaux : Clock, Random (échantillonneur-bloqueur), Slew, Folder, Crusher, Pan. Ajouter un module = `grid.rs` (descripteurs, ports), `grid_voice.rs` (tick), `grid_art.rs` (couleur, écran) et un test dans `grid_tests.rs`.

- 12/12/2026 (version 1.2.0) : vue 3D des tables dans Grid, interrupteur du
  clavier d'ordinateur, manuel avec page de garde, 20 défauts corrigés. La
  vidéo est retirée du site. Un nom de fichier s'allonge avec
  `saved_file::with_file_extension`, jamais `set_extension` (il coupe au dernier
  point). La branche `dev` garde l'ancien site : un envoi sur `dev` qui touche
  `site/` remettrait la vidéo en ligne.

- 12/12/2026 : dans Grid, une sortie se câble sur tout réglage (`GridPatch::mods`,
  une source par réglage). Profondeur de -100 à +100 % de la plage, par rapport
  pour les fréquences et les temps (`ModuleKind::modulated`). Référence :
  Bitwig (modulation par glisser sur un potard). La profondeur s'envoie en
  direct à l'index `amount_param`. Compilé et testé le 12/12/2026, pas encore essayé dans l'application.
  Le manuel n'en parle pas encore.

- 12/12/2026 : tout ce qui remplace le projet (`clear_project_runtime`,
  `replay_snapshot`) doit aussi défaire ce que le moteur garde hors des pistes
  (automation du master, boucle) et annuler ce qui attend (bounce, Capture,
  apprentissage MIDI). Un effet à construction différée se termine dans
  `AudioEffect::settle`, sinon l'export prend ses réglages par défaut.

- 12/12/2026 : une commande qui peut ne rien changer a sa règle dans
  `app/unchanged_edits.rs`, sinon elle laisse une étape d'annulation vide et
  efface le rétablissement. Un résultat différé qui recharge le projet vérifie
  `save_runtime.project_revision().0`.

- 12/12/2026 : une édition de piste (couleur) classée « message d'éditeur de
  clip » est ignorée dans Perform sans clip ouvert (`update_timeline.rs`). Le
  test `app()` démarre en disposition Sections, pas l'application : poser
  `perform.layout = Clips` pour tester Perform comme à l'écran.

- 13/12/2026 : priorités 26 (`foniq-project/src/backup.rs`), 31 (patchs de
  Grid, `app/grid_presets.rs`) et 47 (contrôleurs dans les clips MIDI : tout ce
  qui découpe ou réunit des notes passe aussi par `visible_controllers`).
- Les temps lus d'un fichier pilotent des boucles : les borner à la lecture
  (`bounded_beats`), sinon un projet abîmé fige l'application.

- 13/12/2026 : DAWproject — tout réglage sans champ dans le format passe par un
  commentaire `foniq-…=` (piste, notes, tempo, maître) ; tout ce qui s'écrit à
  l'export doit avoir son test de relecture. Un fichier étranger compte parfois
  le volume en dB, le panoramique de −1 à 1 et les notes en secondes.

- 14/12/2026 : onglet « Step Sequencer » (`domains/piano_roll/steps.rs`,
  `widgets/step_sequencer.rs`, `app/views_step_sequencer.rs`) : il n'a pas de
  données propres, il édite les notes du clip. Ce qui agit sur le piano roll ou
  relève un appareil passe par `clip_tab_shown` ou `rack_shown` (un panneau
  masqué ne reçoit rien). Une opacité hors de 0 à 1 fait paniquer le rendu
  logiciel : passer par `theme::with_alpha`. Les deux tests de
  `foniq-stem-worker` (`tiny_model`) échouent sur cette machine faute d'ONNX
  Runtime. Compilé et testé le 14/12/2026, sans compilation de version ni essai
  dans l'application.
- 14/12/2026 (suite) : tout ce qu'un fichier apporte doit être borné au
  chargement (réglages, boucles, câblage, identifiants) : `hostile_project_tests`
  ouvre des projets abîmés et dessine l'écran au rendu logiciel, y ajouter les
  cas nouveaux. L'Imager a un réglage Solo (hors presets, pour garder les
  anciens presets chargeables). Testé, non essayé dans l'application.
- 14/12/2026 (pads) : `drum_pad_labels` rend « Pad N » pour un pad vide, jamais
  une chaîne vide : pour savoir si un pad est garni, lire `source`, `audio` et
  `name`.
- 14/12/2026 (gel) : un message qui change les appareils d'une piste sans être
  un `DevicesMsg` doit être ajouté à `refuse_frozen_edit`. Un geste qui peut ne
  rien changer doit l'être à `changes_nothing`.
- 14/12/2026 (cibles) : quand un appareil disparaît, passer par
  `retarget_targets` (automation, Perform, mappings MIDI, modulateurs).
- 14/12/2026 (scènes) : le moteur prend lui-même le tempo d'une scène. Tout
  refus de tempo ajouté dans l'interface doit aussi filtrer `scene_change`.
- 16/12/2026 (`expect`) : `clippy::expect_used` est en `warn` (0 avertissement hors tests). Un `expect()` nouveau se remplace par `let … else { return }` ou une valeur de repli ; la CI (`-D warnings`) refuse tout nouveau. Garder un `#[allow(clippy::expect_used, reason = …)]` seulement pour un invariant de démarrage.
- 16/12/2026 (fichiers) : plus aucun fichier propre au projet > 1 000 lignes (`engine.rs` 877). Un `impl AudioEngine` peut s'étendre dans un enfant `use super::*;` sans changer les chemins `super::` des tests ; `third_party/` n'est pas concerné.
- 16/12/2026 (panic) : `clippy::panic/unreachable/todo/unimplemented` en `deny` hors tests. Un message de routage inattendu ne fait rien (`_ => {}`) ; pas d'`assert!` sur le thread audio, `debug_assert!` à la place.
- 16/12/2026 (unsafe) : tout `unsafe` hors tests exige `// SAFETY:` (clippy `deny`) ; les tests mettent `#[allow(clippy::undocumented_unsafe_blocks)]`.
- 16/12/2026 (sortie MIDI) : le moteur écrit des `MidiOutMessage` (bloc, image, fréquence) dans un anneau (`foniq-engine/src/midi_out.rs`) ; un fil de `foniq-audio-io` les envoie à l'heure. Horloge, Start/Stop, SPP et MTC viennent de `foniq-core/src/midi_sync.rs` (pur, testé sans moteur). Une piste sans port ne coûte rien (`hardware_notes` vidé) ; `flush_notes()` demande la libération des notes tenues. Une commande moteur nouvelle doit figurer dans `engine_command_allocation_tests.rs`. Dans un test de moteur, un `Play` envoyé avant le premier bloc est perdu : lancer un bloc d'abord.
- 16/12/2026 (plugins) : tout pointeur brut de plugin gardé hors de son instance (`PluginStatePtr`, `PluginRawPtr`, `PluginGuiHandle`) porte un `PluginLife` et le vérifie avant usage ; une nouvelle poignée de ce genre doit faire pareil. `PluginRawPtr` n'est plus `Copy` (`.clone()`).

- 17/12/2026 (MPE) : `foniq-core/src/mpe.rs` (pur : `MpeTracker`, `MpeSettings`, `SharedMpe`). `midi_input::translate_mpe` lit la zone basse (canal 1 maître, 2 à 16 membres) : bend, CC 74 et pression d'un canal deviennent `MidiEvent::NoteExpression` de la note tenue ; un geste envoyé avant la note l'accompagne. Chemin : `HardwareKeys` -> `EngineCommand::ExternalNoteExpression` -> `Instrument::set_note_expression` (seul `SubtractiveSynth` : bend par voix, slide = coupure +-2 octaves, pression = niveau +50 %). Réglage dans Réglages > MIDI (`ui_settings.mpe`, `#[serde(default)]`). Non essayé sur un vrai contrôleur MPE.

- 17/12/2026 (multi-échantillons) : le `Sampler` garde, en plus de son échantillon principal (zone 0, réglé par les paramètres), jusqu'à `MAX_ZONES` (96) zones `sampler_zones.rs` (échantillon, racine, touches, vélocités) ; place réservée à la création, donc ajouter n'alloue pas. Toutes les zones qui couvrent la note jouent (couches). `sampler_layout::layout` place un dossier d'après les noms (`Piano_C4_v80.wav` : racine, couche de vélocité ; do central = C4). Chemin : `EngineCommand::AddSamplerZone/RemoveSamplerZone` -> `Instrument::add_sample_zone/remove_sample_zone` (le retrait remet les voix à zéro : leurs zones sont comptées par rang). Projet : `InstrumentStateInfo::Sampler.zones` (`#[serde(default)]`, absent si vide), médias stagés comme la source principale. UI : bouton « Multi » de la carte Sampler, `track.sample_zones` ; l'export lit `SamplerMedia` (`sampler_audio`).

- 17/12/2026 (Link) : `foniq-audio-io/src/link.rs` enveloppe `rusty_link` (SDK Ableton, GPL-2.0-or-later, source fournie ; compile avec cmake + libclang). `reconcile` (pur) décide ce qui traverse : un changement d'un côté passe à l'autre, la session gagne si les deux ont bougé, jamais d'écho. `LinkSession::sync` est appelé au `Tick` (`app/link.rs::poll_link`) ; le tempo passe par `TransportMsg::BpmChanged/BpmSubmit`, le départ par `Play`/`Stop`. Réglage `ui_settings.link` (`#[serde(default)]`), interrupteur dans Réglages > MIDI. Pas de phase ni de quantum.

- 17/12/2026 (mesures de charge) : `cargo run --release -p foniq-engine --example engine_threads` joue N synthés dans le moteur en direct et chronomètre chaque bloc de 512 images (part des 10,7 ms), avec 0, 1, 3 et 7 fils de rendu. Pièges : `SetSampleRate` avant les pistes, `PreparedRouting::prepare(.., taille du bloc)`, et les effets doivent aussi figurer dans `RoutingChannel.effects` sinon ils ne tournent pas. **Ne pas mesurer avec `render_offline`** : il utilise tous les cœurs (`suggested_render_threads`), son temps est un temps mural multicœur, pas la charge d'un fil audio. Core i7-10875H, 0 fil : 32 synthés nus 17 %, 64 : 34 %, 128 : 71 % ; avec EQ+Compresseur+Delay+Reverb par piste : 32 pistes 90 %, 64 : 156 %. 64 pistes à 4 effets : 3 fils 69 %, 7 fils 42 %. Coût fixe d'une piste muette : environ 5 µs par bloc (fader, mesure, copies), un synthé de 4 voix : environ 46 µs par bloc.
- 17/12/2026 (démo Halcyon Run) : `make_halcyon_demo.rs` dérive de `make_liquid_demo.rs` ; tempo (175), tonalité (Fa majeur) et forme (16 mesures d'intro, trois drops, deux breakdowns, fin ambiante) viennent d'une mesure du fichier de référence de l'utilisateur (tempo, chroma, énergie par tranche de 2 s), jamais de ses notes. Mélodie, accords, motifs et sons sont écrits pour le projet. Une mesure de ce genre se fait avec `detect_bpm` de `foniq-core` et un banc de Goertzel ; en profil `release`, la compilation d'`asio-sys` échoue sur cette machine (SDK ASIO en double dans le dossier temporaire), utiliser le profil dev.
- 17/12/2026 (synthé, `fract`) : sur la cible x86-64 de base, `f64::fract()` appelle la libm (pas d'instruction d'arrondi) ; dans la boucle par échantillon du synthé soustractif c'était environ un quart du coût. `synth_oscillator::fract` (`x - (x as i64) as f64`, même valeur pour toute phase finie) le remplace : `instrument_cost` 0,90 % → 0,65 % (réglages par défaut), 2,07 % → 1,7 % ; dans le moteur, 32 synthés : 17,6 % → 14,5 % d'un bloc. À faire de même ailleurs si un profil le justifie : `fm_voice`, `wavetable_voice`, `hybrid_voice` (phases en f32, un autre assistant `fract`), `analog_drums`, `echo`, `tremolo`.
- 17/12/2026 (mixage de Halcyon Run) : le niveau relatif par bande (sub 30-60, basse 60-150, bas-médium 150-500, médium 500-2k, 2-6k, air) et la largeur (côté/milieu) se mesurent en rendant le master d'un morceau et du fichier de référence sur la même fenêtre, avec des filtres biquad en cascade. Écarts restants sur le drop (démo moins référence) : bas-médium -2,7 dB, 2-6 kHz -1,9 dB. La basse sustain (couche « Reese ») a plus apporté que la distorsion. Un rendu de fenêtre se fait avec `BounceMode::Master` et `render_offline` depuis un test de `foniq-ui`.
- 17/12/2026 (Wavetable) : le coût de la voix Wavetable suit le nombre de lectures d'unisson, environ 9 ns chacune (8 voix, 512 images : défauts 1,9 %, un oscillateur à 8 unissons 4,4 %, deux 8,3 % d'un cœur). Remplacer `fract`/`floor` en f32 par des conversions entières (voix et `Frames::read`) n'a rien changé (A/B sur 15 passages, bruit de ±5 %) : contrairement au synthé soustractif (phases en f64), ces appels ne sont pas le coût. Un gain demanderait un travail de structure (lire les unissons par lots, SIMD).
- 17/12/2026 (Halcyon Run, batterie) : les trois pistes de batterie sont des Drum Racks chargés du kit 808 d'usine (`rack_808` dans `make_halcyon_demo.rs`), les mêmes notes General MIDI (36 kick, 38 snare, 39 clap, 42/46 hats, 49 cymbale). Les enregistrements voyagent dans le projet : `save_project_v1` (conteneur) à la place de `save_to_file`, car un JSON ancien ne peut pas les embarquer. Le Drum Rack 808 a moins de corps que la batterie analogique entre 150 et 500 Hz (environ -4 dB sur le drop, mesuré) : à compenser par les basses et les accords. Lead : tables FM et Sync, résonance, Bitcrush et Saturator.
- 17/12/2026 (i18n) : `foniq-ui/src/i18n.rs` + `locales/{en,fr}.ftl` (Fluent). Langue = `ui_settings.language` (`Language::{System,English,French}`), appliquée par `i18n::set_language` (au chargement des réglages et par `Message::SetLanguage`). `set_use_isolating(false)` est obligatoire (les marques d'isolation s'affichent en carrés). Les textes affichés passent par `tr`/`tr_args` ; ce qui est enregistré ou comparé reste en anglais. En test, « Auto » = anglais, sinon les tests qui lisent un texte échoueraient sur une machine en français. Une clé ajoutée à `en.ftl` doit l'être à `fr.ftl` (test des clés et des variables). Pilote : écran d'accueil seulement ; plan et reste dans `TRADUCTION_ET_MANUEL.md`.
- 17/12/2026 (manuel) : `docs/manuel/*.docx` se modifient avec `python-docx` (`pip install --user python-docx`) : copier un paragraphe du même style et refaire ses runs (le gras sert aux noms de l'interface), ne pas renuméroter les titres (ajouter en fin de chapitre : 10.3). Les deux versions (FR, EN) se modifient ensemble.
- 20/12/2026 (fuzz de l'engine) : `crates/foniq-engine/tests/command_fuzz.rs` tire des suites aléatoires d'`EngineCommand` (pistes, bus, clips, transport, tempo, taux d'échantillonnage, gains, envois ; ids périmés inclus), rend des blocs de 1 à 512 images et vérifie : aucune panique, échantillons finis et sous 1e4. Générateur xorshift maison (pas de dépendance) : chaque échec affiche sa graine et les 12 dernières commandes. 200 graines par défaut (environ 2 s) ; `FONIQ_FUZZ_SEEDS=5000 cargo test -p foniq-engine --test command_fuzz --release` pour une passe longue. Second test : NaN et infinis dans gains, pans, tempo (panique seulement). Résultat au premier passage : 3 000 graines, 0 échec, des blocs audibles (le test le vérifie). Pas couvert : effets, instruments, automation, notes MIDI, projets abîmés (chargement dans `foniq-project`). À brancher en CI de nuit.
- 20/12/2026 (fuzz de fichiers abîmés) : `crates/foniq-project/tests/damaged_files.rs`, même générateur xorshift que `foniq-engine/tests/command_fuzz.rs`, mêmes réglages (`FONIQ_FUZZ_SEEDS`). Quatre entrées abîmées : conteneur `.foniq` (SQLite : troncature, bits inversés, bloc à zéro, ajout, en-tête), document JSON (valeur remplacée par null, texte géant, -1, u64::MAX, 1e308, vide ; clé ou élément retiré) passé par `migrate_document` puis serde, ancien JSON `Project`, archive `.dawproject` (zip abîmé, ou XML abîmé dans un zip sain). Chaque lecteur est appelé sous `catch_unwind` : seule une panique échoue. Un test vérifie que les originaux se chargent. Résultat : 5 000 graines (soit 50 000 documents), 0 panique. Ce que ça ne couvre pas : un projet bien formé mais absurde (durée de clip énorme, tempo NaN) qui passe le chargement puis atteint l'UI et l'engine ; la lecture de l'audio embarqué (décodage) ; les fichiers audio abîmés (`foniq-audio-io`).
- 20/12/2026 (fuzz du chemin complet) : `foniq-ui/src/app/damaged_project_fuzz_tests.rs`. Part de démos réelles (`assets/demo.foniq`, `-perform`, `-minimal`, `-lofi` ; conteneur ou ancien JSON), met 1 à 6 champs numériques hors plage (0, -1, 1e-9, 1e30, 1e308, 255, 4 294 967 295…), réécrit le fichier, puis : `load_project_async` -> `rebuild_from_loaded_project` avec un vrai `AudioEngine` -> dessin d'Arrange, Mix et Perform (rendu logiciel) -> 64 blocs, `Play`, 64 blocs -> rendu hors ligne -> `project_for_save`. Échec = panique ou échantillon non fini ; un refus avec message est une réponse correcte. Garde-fou : au moins les trois quarts des fichiers abîmés doivent encore s'ouvrir, sinon le test réussirait en refusant tout. 12 graines par base par défaut (environ 12 s en dev) ; `FONIQ_FUZZ_SEEDS=150` : 600 projets, 138 s, 0 échec. `FONIQ_FUZZ_WHY=1` affiche pourquoi un fichier est refusé. Complète `hostile_project_tests.rs` (cas écrits à la main). Ne touche ni aux effets de plugin externes, ni aux médias embarqués (rangés hors du conteneur de test).
- 20/12/2026 (fuzz instruments et notes) : `command_fuzz.rs` tire aussi, dans 45 % des pas, `SetInstrument` (les 11 `InstrumentKind`, au taux courant), `RemoveTrackInstrument`, `AddNoteClip`/`RemoveNoteClip`/`MoveNoteClip`/`SetNoteClipBounds`/`SetNoteClipLoop`, `AddNote`/`RemoveNote`/`EditNote` (hauteurs jusqu'à 255, vélocités jusqu'à 255, temps négatifs, 1e12, 1e-9), `SetInstrumentParam`, notes externes et d'audition, pitch bend, modulation, `AllNotesOff` et `Begin/EndContentRebuild`. `EndContentRebuild` sans `Begin` est un `debug_assert` voulu de l'engine (test `should_panic` dans `engine_content_rebuild_tests.rs`) : le fuzz tient donc un compte et n'envoie la fin qu'après un début. 3 000 graines en release : 0 panique, 0 échantillon non fini ni au-delà de 1e4. Test de contrôle : une note externe sur un synthé soustractif et un FM sonne. Avec `FONIQ_FUZZ_STRICT=1`, le test NaN/infini réclame aussi des échantillons finis et échoue (voir BUGS.md ch. 3, « Engine : valeurs non finies »). Pas couvert : effets (`insert_built_in_effect`, `SetEffectParam`…), Sampler chargé d'un échantillon, zones de multi-échantillons, pads de Drum Rack, automation, effets MIDI (`SetMidiEffects`).
- 20/12/2026 (fuzz des effets) : `command_fuzz.rs` tire aussi `InsertEffect` (les `EffectType::all()` sur pistes, bus et master, parfois un propriétaire absent), `RemoveEffect`, `SetEffectParam` (indices 0 à 300, valeurs 0 à 2), `SetEffectBypass`, `MoveEffect`. Piège : un effet ne tourne que s'il figure dans `RoutingChannel.effects`, donc `World` tient `chains` (ordre par canal) et republie le routage à chaque ajout, retrait ou déplacement. Test de contrôle : chaque effet intégré, seul sur une piste qui sonne (synthé, note 127), est pris en compte (`engine.tracks()[0].effects.len() == 1`) et reste fini. 2 000 graines en release : 0 panique, 0 échantillon non fini ni au-delà de 1e4 (91 s, les effets à grande mémoire coûtent : 200 graines en dev font 7 s). Pas couvert : plugins externes (`InsertEffect` avec un hôte), sidechains, racks, automation d'effets, Sampler chargé, pads de Drum Rack.
- 20/12/2026 (fuzz Sampler, pads, racks) : `command_fuzz.rs` tire aussi `LoadSamplerSample`, `AddSamplerZone` (racine, touches et vélocités en `u8` libres, bornes inversées), `RemoveSamplerZone`, `LoadDrumRackPadSample` (pads 0 à 1000), `ClearDrumRackPad`, `SetDrumRackPadState`, `SetDrumRackPadParam`, et `InsertEffect` d'un rack peuplé (1 à 3 chaînes de 0 à 4 appareils, macros hors plage) fabriqué par `create_effect_from_info`. Les échantillons ont des formes tordues : 0 image, 0 canal, 6 canaux, 1 Hz à 384 kHz. Test de contrôle : un Sampler chargé sonne, un rack peuplé est pris en compte. 1 500 graines en release : 0 panique, 0 échantillon non fini ni au-delà de 1e4 (93 s). Pas couvert : plugins externes (hôte), sidechains, Grid (instrument et effet), automation (`SetAutomationLane`), effets MIDI (`SetMidiEffects`), lanceur de clips (`QueueClips`, `QueueScene`), capture.
- 20/12/2026 (fuzz lanceur et capture) : `command_fuzz.rs` tire aussi, dans 20 % des pas, `QueueClips`, `QueueClipsAt`, `QueueScene` (tempo et signature de scène, y compris absurdes), `ResetPerformMeter`, `BeginClipPerformance`, `ArmClipRecord`, `StopClipRecord`, `RefreshClip`, `EditClip`, `StartPerformanceCapture`, `StopPerformanceCapture` et `UnloadAudio`. `World::prepared_clip` fabrique des `PreparedClipPlayback` tordus : arrêt (`clip_id` absent), source qui nomme un autre Clip, `length_samples` de 0 à 2^40, `tempo_rate` nul, négatif ou 1e9, bornes de boucle et décalages hors de l'échantillon, requêtes réutilisées, pistes absentes, les trois modes de lancement et les neuf quantifications. Test de contrôle : un Clip lancé en `Immediate` sonne. 2 000 graines en release : 0 panique, 0 échantillon non fini ni au-delà de 1e4 (75 s). Pas couvert : l'ordre des événements rendus (`ClipTransitioned`, accusés de capture) n'est pas vérifié, seulement l'absence de panique et d'échantillon fou ; ni automation (`SetAutomationLane`), effets MIDI, plugins externes, sidechains, Grid. Un autre assistant a commité les fichiers de fuzz (`cbf09dee`) avant ce ajout : ce dernier est donc une modification non commitée de `command_fuzz.rs`.
- 20/12/2026 (fuzz automation et effets MIDI) : `command_fuzz.rs` tire aussi, dans 14 % des pas, `SetAutomationLane` (cibles : gain, pan, mute, swing, paramètre d'effet et d'instrument, envoi, tempo ; 0 à 7 points aux temps et valeurs extrêmes, courbes hors -1..1, et 15 % du temps des points non triés poussés à la main comme le ferait un fichier abîmé), `RemoveAutomationLane`, `SetAutomationOverride`, `UpdateAutomationGesture`, `EndAutomationGesture` et `SetMidiEffects` (accord, gamme, arpégiateur, forme de vélocité, humanisation, tous champs `u8` libres de 0 à 255). Contrôles : une voie de gain à zéro rend un clip muet (le même clip sans voie sonne) ; une note passant par accord + arpégiateur sonne. 2 000 graines en release : 0 panique, 0 échantillon non fini ni au-delà de 1e4 (63 s). Pas couvert : plugins externes, sidechains, Grid, `AutomationClip` (les `clips` d'une voie restent vides), `UpdateAutomationRouting`, MIDI sync et sortie MIDI matérielle.
- 20/12/2026 (NaN et infinis bornés à la porte de l'engine) : `EngineCommand::has_non_finite_number` (commandes qui ne portent que des nombres : le refus ne libère rien sur le fil audio) est testé dans `drain_commands` juste après `pop_next_command` ; `clean_non_finite_payload` remet à neutre, sur place, les nombres des commandes à données en tas (gain d'`AddClip`, tempo de `QueueScene`, note d'`EditNote`). Les constructeurs, qui tournent sur le fil d'envoi (donc peuvent allouer), nettoient le reste : `PreparedAutomationLaneInsertion` retire les points sans temps ou valeur finis, remet les courbes à 0 et trie ; `PreparedNoteInsertion` et `PreparedNoteClipInsertion` lisent un temps non fini comme 0 ; `PreparedPlaybackSource::new` remet le gain d'un clip non fini à 0 et son `tempo_rate` à 1. Piège : refuser une commande qui porte un `Vec` ou un `Box` obligerait à le libérer sur le fil audio, donc ne jamais ajouter de telle commande à `has_non_finite_number`. Vérifié : sans le correctif, les 3 tests de `tests/non_finite_commands.rs` échouent ; avec, le fuzz strict `non_finite_numbers_never_reach_the_output` passe 3 000 graines (il exige maintenant des échantillons finis, plus seulement l'absence de panique). Engine : 804 tests de bibliothèque passent.
- 20/12/2026 (fuzz de nuit) : `.github/workflows/nightly-fuzz.yml`, tous les jours à 02:17 UTC et à la demande (`workflow_dispatch`, trois entrées : graines de l'engine, des fichiers de projet, des démos). Trois jobs en parallèle sur `ubuntu-latest`, sans `fail-fast` et sans lien avec la fusion : engine (`command_fuzz`, release, 10 000 graines, 60 min), fichiers de projet (`damaged_files`, release, 20 000 graines, chaque test les multiplie par 2 à 10, 30 min), démos abîmées (`damaged_project_fuzz`, dev, 300 graines par démo, 90 min). Chaque nuit tire d'autres graines : `FONIQ_FUZZ_FIRST` (ajouté aux trois fichiers de test, 1 par défaut ; `seed_range`) vaut `jours depuis 1970 × 1 000 000 + 1`, donc un bloc par jour. Rejouer un échec : `FONIQ_FUZZ_FIRST=<graine> FONIQ_FUZZ_SEEDS=1 cargo test ...` (la graine est dans le message). Non testé : le workflow lui-même n'a jamais tourné sur GitHub (YAML relu, commandes essayées en local avec de petits nombres de graines). Durées estimées d'après les passes locales (engine 3 000 graines : 92 s en release) ; à ajuster après la première nuit. Les démos abîmées n'ont pas besoin d'ONNX Runtime (non récupéré dans ce workflow).
- 20/12/2026 (fuzz de l'interface) : `foniq-ui/src/app/message_fuzz_tests.rs` envoie 150 messages d'édition au hasard (pistes, bus, clips, notes, effets, instruments, tempo, boucle) à une vraie `App` avec un moteur réel, depuis un projet vide, `demo.foniq` ou `demo-perform.foniq`. Après chaque pas : valeurs finies, projet sauvegardé qui se recharge à l'identique (nombres à 1e-9 près), sélections existantes ; un pas qui a laissé une étape d'annulation est défait puis refait (`undo` rend le projet d'avant, `redo` celui d'après). Un garde-fou exige plus de 20 de ces pas (sinon le fuzz ne prouve rien). Réglages : `FONIQ_FUZZ_SEEDS`, `FONIQ_FUZZ_FIRST`, `FONIQ_FUZZ_STEPS`, `FONIQ_FUZZ_TRACE=1`, `FONIQ_FUZZ_HOSTILE=1` (NaN, infinis, valeurs absurdes). Aucun bug d'annulation trouvé (17 000 pas défaits et refaits). Trouvés et corrigés : NaN et infinis (routeur), sélection d'une piste absente. Les messages couverts sont une centaine sur plus de 300 ; ni les menus, ni le navigateur, ni l'enregistrement, ni les plugins. Quatrième job du workflow de nuit (`Interface messages`, `FONIQ_FUZZ_HOSTILE=1`, 200 pas, 300 graines par départ ; jamais lancé sur GitHub, environ 45 min estimées d'après 520 s pour 60 graines).
- 20/12/2026 (fuzz des fichiers audio et MIDI) : `foniq-audio-io/tests/damaged_audio.rs` abîme les six fixtures (WAV, AIFF, FLAC, MP3, Ogg, M4A) et une trentaine de fichiers écrits à la main (taux 0, 1, 8, max ; canaux 0, 2000 ; bits 0, 3, 64 ; données déclarées à 4 Go ; flottants NaN ; chaque format sous l'extension d'un autre), puis exige : décodé avec des échantillons finis, taux non nul, canaux de même longueur, moins de 50 millions d'images, changement de taux vers 48 kHz borné en temps et en taille ; ou refusé. Il passe aussi par `decode_audio_file`, `decode_audio_file_head` et `probe_seconds` sur disque, et compte les paniques de Symphonia que `contained` attrape (un crochet de panique à drapeau par thread : les autres paniques s'affichent). `foniq-core/tests/damaged_midi.rs` fait de même pour `MidiFile::read` (notes entre 0 et 127, débuts et durées finis, pas plus de notes que d'octets). Réglages : `FONIQ_FUZZ_SEEDS`, `FONIQ_FUZZ_FIRST`. Deux trouvailles corrigées (échantillons non finis, étirement de taux démesuré) ; MIDI : rien sur 300 000 fichiers. Deux jobs de plus dans le workflow de nuit (jamais lancé sur GitHub). Pas fuzzés : SoundFont, SFZ, presets, plan d'import MIDI de l'interface (`midi_file_import`).
- 20/12/2026 (fuzz des petits fichiers d'utilisateur) : `foniq-ui/src/app/user_files_fuzz_tests.rs` abîme, par octets (coupés, retournés, répétés) et par valeurs (un nombre à 1e308, un champ d'un autre type), les préférences (`UiSettings::read`), les thèmes (`themes::read_theme`), les racks (`rack_presets::read`), les patchs Grid (`read_patch`), les kits de batterie (`read_kit_folder`) et la liste des plugins (`PluginSettings::load_from`), et exige : lu en quelque chose qui s'enregistre et se relit, ou refusé. Un second test fait lire un fichier MIDI abîmé comme le fait un dépôt, puis le planifie (`MidiFileImport::plan`) : clips de longueur finie et positive. Réutilise `Rng` et `damage` de `damaged_project_fuzz_tests.rs` (devenus `pub(super)`) ; `read_patch`, `read_kit_folder`, `PatchFile` et `UiSettings::read` ont été élargis en conséquence. Le test ne met jamais le thème global (`set_theme`) : d'autres tests dessinent avec. Trouvaille corrigée : un nombre trop grand donnait un fichier enregistré qui ne se relit pas (préférences, thème, rack). Septième job du workflow de nuit (`Damaged user files`, 30 000 graines).
- 21/12/2026 (fuzz, suite) : `user_files_fuzz_tests.rs` couvre aussi les raccourcis des préférences (cible `shortcuts`, avec un seed qui en contient) et la mise à jour (`a_damaged_update_is_refused_and_leaves_the_install_as_it_was` : sommes/signature, puis paquet zip abîmé installé sur un dossier portable ; un refus laisse `foniq.exe`, le projet de l'utilisateur et l'absence de `.foniq-update`). 30 000 graines, rien trouvé. Build local : si le lien échoue sur des symboles `ASIO*` non résolus, `cargo clean -p asio-sys --release` puis relancer avec `CPAL_ASIO_DIR=.asio-sdk`.
- 21/12/2026 (`foniq-session`, première tranche) : nouvelle crate `crates/foniq-session`, sans dépendance interne (`scripts/check_layers.py` à jour). Elle porte `UndoHistory<S>` (générique sur le cliché), `UndoGestureId`, `HistoryCommand` (`{"command":"undo"}` / `redo`, JSON) et `HistoryOutcome` (`Restored` / `NothingToDo` / `Busy`). `foniq-ui/src/state/snapshot.rs` n'en garde que `pub type UndoHistory = foniq_session::UndoHistory<ProjectSnapshot>` et la ré-exportation de `UndoGestureId` ; `ProjectState::update` passe par `history.run(HistoryCommand::…, snapshot_now)`. Comportement inchangé (2 671 tests de `foniq-ui` passent). Le tableau modèle / session / vue de chaque champ de `Project` est dans `docs/ARCHITECTURE.md` (« Model, session and view ») ; trois champs du modèle restent hors cliché : `cue_markers`, `key`, `midi_mappings`. Suite : sortir `ProjectSnapshot` puis un sous-ensemble de `Message`.
- 21/12/2026 (mode hors ligne) : `--offline` ou `FONIQ_OFFLINE=1` (`foniq_core::offline`, lu au début de `main`). Hors ligne, la vérification de version, le téléchargement de la mise à jour, l'ouverture d'un lien dans le navigateur et Ableton Link (session créée, jamais activée : aucun socket) n'ouvrent aucune connexion ; la vérification répond `None`, le reste une erreur « Foniq is offline ». Vérifié par `crates/foniq-core/tests/offline_guard.rs` : un fichier source qui emploie une API réseau (`reqwest::`, `TcpStream`, `UdpSocket`, `AblLink::new`, `open::that`…) doit appeler `offline::`, et une crate ne peut prendre une dépendance réseau (`reqwest`, `ureq`, `hyper`…) que si elle est sur la liste. Ne couvre pas les bibliothèques tierces ni `third_party/` ; le test sous strace de LYNX n'a pas d'équivalent sous Windows. Ajouter une API réseau : appeler `ensure_online` et, si c'est un nouveau fichier, rien d'autre (le test le trouve).
- 21/12/2026 (ouvrir `.als` et `.mid`, générateur) : `foniq_project::als` (gzip + XML, `quick-xml` via `dawproject::parse_xml`, devenu `pub(crate)` avec `XmlNode`) et `foniq_project::midi_project` ; `MidiFile::read_tempo` lit le premier tempo. `app/tasks/project.rs` : `read_project_with_notes_async` renvoie en plus les lignes d'avertissement (les clips audio d'un `.als` non repris), ajoutées aux `warnings` du chargement ; `project_io_rebuild.rs` ouvre ces fichiers comme un projet non enregistré (`dirty`, sans chemin). Filtres « Ableton Live Set » et « MIDI file » dans Ouvrir. Fuzz : `damaged_live_sets_import_as_errors`, `damaged_midi_files_open_as_errors_or_sound_projects`. Générateur : `foniq_core::melody_generator` (`generate`, déterministe selon la graine, tout dans la gamme, une note à la fois, finit sur la tonique) ; `PianoRollMsg::GenerateNoteClip { kind, seed }` (graine `None` = nouvelle à chaque demande), entrées « Generate melody » et « Generate bass line » sous « Quantize » du menu d'un clip MIDI (placement du menu non regardé à l'écran : lignes ajoutées en bas, les premières ne bougent pas).

## Cartes d'instruments (22/12/2026)

- Une section prend la même couleur sur chaque synthé :
  `widgets/section_hue.rs` (les cartes à bandes passent par
  `BandCard::title_hue`).
- Une animation de lecture passe par `Instrument::playheads` (sans allocation,
  32 têtes au plus) et `device_meters.playheads` ; le canal n'est mesuré que
  pour le Sampler et le Granular.
- Fuzz à graines : `hostile_input_tests.rs` des instruments et des effets,
  `FONIQ_FUZZ_SEEDS` (un dixième des graines par type).

## Vérifier comme la CI (29/12/2026)

- La CI utilise `dtolnay/rust-toolchain@stable`, donc une version plus récente que
  celle de la machine. Pour la reproduire : `rustup toolchain install <version>
  --profile minimal --component clippy`, puis
  `cargo +<version> clippy --workspace --all-targets --exclude foniq-plugin-host -- -D warnings`
  et `cargo +<version> clippy -p foniq-plugin-host -- -D warnings`.
- `cargo test -p <crate> --lib` ne suffit pas : les tests d'intégration
  (`tests/`, dont `foniq-plugin-host/tests/recovery_processing.rs`) ne tournent
  qu'avec `cargo test --workspace`.

## Captures du README (01/01/2027)

- `docs/arrange-capture.png` et `docs/mix.png` : `assets/demo-anthem.foniq`
  (Northern Signal), second drop ; `docs/perform-clips.png` :
  `assets/demo-perform.foniq`, scène « Drop II ».
- Application en `--release` dans `Xephyr :9 -screen 1600x1000`, avec des
  `XDG_*_HOME` à part (`ui.json` : anglais, sans écran d'accueil), puis
  `import -window root`.
- Pour lire sans son : `pactl load-module module-null-sink sink_name=...`,
  `PIPEWIRE_NODE` et `PULSE_SINK` vers ce nom, et `pactl unload-module` après.
- Dans Perform, cliquer sur le nom d'un clip le sélectionne ; plus à droite dans
  la cellule, le clic lance un enregistrement.
