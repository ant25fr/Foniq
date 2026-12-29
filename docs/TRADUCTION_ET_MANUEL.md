# Traduction et manuel illustré (plan du 10/12/2026)

Fluent et le manuel Word sont validés. Socle et pilote de la traduction codés le 17/12/2026 (voir « État de la traduction »).

## État actuel

- Aucune traduction : les textes de l'interface sont en anglais, écrits dans le
  code. Compte approximatif (recherche par motif dans `foniq-ui`, hors tests) :
  2 200 chaînes distinctes dans 268 fichiers, dont environ 375 lignes à
  paramètres.
- Aucun manuel utilisateur.

## État de la traduction (17/12/2026)

- **Fait** : socle `crates/foniq-ui/src/i18n.rs` (Fluent, `fluent-bundle` concurrent, isolation
  Unicode désactivée), textes dans `crates/foniq-ui/locales/en.ftl` et `fr.ftl`, réglage
  `UiSettings.language` (`Auto` / `English` / `Français`, `#[serde(default)]`, une valeur inconnue
  se lit « Auto »), rangée « Language » dans Settings > Appearance. `tr("clé")` et
  `tr_args("clé", |a| a.set("count", n))` ; clé absente d'une langue : repli sur l'anglais, puis sur
  la clé elle-même.
- **Traduit** : écran d'accueil (titre, titres de colonnes, boutons, aide, modèles et leurs
  descriptions, résumé d'un projet avec pluriels) ; menu Fichier (entrées, exports, projets
  récents) ; fenêtre des réglages (titre, noms et aides des dix pages) ; page Apparence, sauf les
  choix Vivid / Medium / Soft et Auto (étiquettes du contrôle `segmented`, qui prend des `&str`
  empruntés : à passer en `String` pour les traduire). Le reste de l'interface est en anglais.
- **Tests** : mêmes clés et mêmes `$variables` dans toutes les langues, aucun texte vide, pluriels
  (en français 0 est singulier), valeur de langue inconnue. Dans les tests, « Auto » se lit
  anglais quelle que soit la machine.
- **Pour ajouter un texte** : mettre la clé dans `en.ftl` ET `fr.ftl`, appeler `tr`. Ne pas
  traduire ce qui est enregistré ou comparé (`ProjectTemplate::name()` reste le nom du projet ;
  `name_key()` donne le texte affiché).
- **Traduit (22/12/2026)** : pages Audio et MIDI (sorties MIDI comprises). Laissés tels quels : noms
  de pilotes et de ports, cadences du time code, « Sync », noms des touches, messages de la barre
  d'état. Non vérifié en images (largeurs en français).
- **Traduit (26/12/2026)** : menu Édition et aide des zones.
- **Reste** : contenu des autres pages de Settings (Plugins est en anglais), puis transport, Arrange, Mix,
  Perform, éditeurs, appareils ; largeurs fixes à vérifier en images (français plus long) ;
  espagnol et allemand.

## 1. Traduction

### Choix proposés

- **Outil** : Fluent (`fluent-bundle`, licence MIT/Apache), qui gère les pluriels
  et les paramètres. Un fichier par langue, `locales/<langue>.ftl`, embarqué dans
  le binaire.
- **Langues** : anglais (référence) et français d'abord ; puis espagnol et
  allemand ; japonais et chinois ensuite. Pas d'écriture de droite à gauche pour
  l'instant.
- **Réglage** : Settings > langue, « Système » par défaut, repli sur l'anglais
  pour toute clé absente.
- **Termes de métier** (Clip, Warp, Send, Sidechain…) : un glossaire par langue,
  pour suivre l'usage des autres DAW dans cette langue.

### Points de vigilance

- Ne jamais traduire ce qui est enregistré ou comparé : clés de projet, de preset
  et de raccourci, noms de fichiers, noms donnés par l'utilisateur.
- Largeurs fixes : l'allemand et le français sont plus longs que l'anglais ;
  cartes d'appareils, barre de contrôle et menus sont à vérifier en images.
- Polices : le texte à mise en forme simple n'a pas de police de repli
  (`typography.rs`) ; les écritures absentes d'IBM Plex donneraient des carrés.
- Thread audio : aucune traduction côté moteur ; il renvoie des codes, l'interface
  les met en phrases.

### Étapes

1. Socle : module `i18n`, réglage de langue, tests (mêmes clés dans toutes les
   langues, mêmes paramètres).
2. Pilote : menus, Settings, écran d'accueil et aide au survol (`area_help.rs`),
   en anglais et en français.
3. Le reste, une zone à la fois : transport, Arrange, Mix, Perform, éditeurs,
   appareils.
4. Autres langues, avec relecture par quelqu'un qui les parle.

## 2. Manuel utilisateur illustré

- **Format** (choix d'Antonin) : Word, `docs/manuel/Manuel_FONIQ.docx`, pour y
  insérer les images puis l'exporter en PDF.
- **Fait** (10/12/2026) : chapitres 1 à 12 et 20 captures, rédigés d'après le
  code et l'écran ; les gestes n'ont pas tous été essayés.
- **Fait** (10/12/2026) : les 20 captures sont en pleine résolution.
- **Fait** (10/12/2026) : ajout des chapitres Browser, Enregistrement et prises,
  Gérer son projet, Glossaire, et des parties Sampler, Drum Rack et presets
  (16 chapitres).
- **Fait** (10/12/2026) : captures des prises, du Sampler et du Drum Rack
  (24 images) ; prises et montage essayés dans l'application.
- **Fait** (11/12/2026) : synthétiseurs, corde, maillets, boîte à rythmes,
  effets MIDI, Grid et Grid FX, Effect Rack, modulateurs et clips d'automation
  (40 figures). Captures prises dans l'application ; mise en page vérifiée sur un
  rendu LibreOffice, pas dans Word.
- **Fait** (12/12/2026) : page de garde pleine page (mot-symbole et fond de la
  fenêtre About, image dessinée d'après `about_banner.rs`), modules Wavetable,
  Sampler et les sept qui manquaient à Grid, listes déroulantes, interrupteur
  du clavier d'ordinateur, limite de 64 modules (et non 32). Vérifié sur un
  rendu LibreOffice, pas dans Word.
- **Fait** (12/12/2026) : modulation des réglages de Grid, couverture en
  « Version 1.2 », retrait de la bascule LIST / MAP du texte, et version anglaise
  `docs/manuel/Manuel_FONIQ_EN.docx` (35 pages, mêmes figures). Les deux
  fichiers se modifient ensemble. Vérifié sur un rendu LibreOffice, pas dans Word.
  La modulation n'est pas dans la 1.2.0 publiée.
- **Fait** (17/12/2026) : MPE (7.3), Multi du Sampler et son placement par noms (9.1), Parametric EQ
  (10.3), Ableton Link (12.1), langue (Settings), menu et couleur des scènes (4.2), trois termes au
  glossaire ; version française et anglaise. Texte seulement, pas de nouvelle figure ; mise en page
  non vérifiée (ni Word ni LibreOffice sous la main). Le MPE n'a pas été essayé sur un vrai
  contrôleur.
- **Fait** (26/12/2026, nuit) : effet Distortion (10.4 et 10.6).
- **Fait** (26/12/2026, soir) : formes de dessin (7.1), arrêt de la pré-écoute (2.2), Key Match (10.4 et 10.5), cartes Gain et Cabinet recapturées.
- **Fait** (26/12/2026) : cartes d'instruments recapturées, section 10.4 (une carte par
  effet), couleurs de vélocité, Step Sequencer, barre de contrôle, menu Fichier, pages
  Plugins et Apparence (46 figures numérotées). Vérifié sur un rendu LibreOffice. La
  couverture dit encore « Version 1.2 » (image).
- **Reste** : la figure du Browser montre encore LIST / MAP ;
  refaire la capture de l'éditeur de Grid (sans la vue 3D ni les
  nouveaux modules), relecture dans Word, refaire la capture des listes d'instruments et
  d'effets (Grid et Grid FX y manquent), puis les traductions.
- Textes et images propres à FONIQ : rien de repris d'autres manuels.
