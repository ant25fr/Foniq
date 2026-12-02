# Suivi des bugs

Organisation du fichier : ce qui reste à faire en tête, puis les limites assumées
et l'historique. Un bug corrigé quitte « À corriger » et s'ajoute en tête de
l'historique. « Confirmé » demande un test qui échoue ou une trace claire dans le
code ; sinon « Probable ».

1. [À corriger](#1-à-corriger)
2. [À vérifier dans l'application](#2-à-vérifier-dans-lapplication)
3. [Limites connues](#3-limites-connues)
4. [Zones relues](#4-zones-relues)
5. [Historique des corrections](#5-historique-des-corrections)

## 1. À corriger

### Intégration continue

| Effet | Piste | Statut |
|---|---|---|
| `Test (windows-latest)` s'est arrêté une fois sur une violation d'accès (0xc0000005) pendant les tests de `vibez-ui` (fbbca889), sans nommer le test. La même erreur a été reproduite ici le 30/11/2026 : la bibliothèque d'étirement lisait au-delà d'un son court, ce qui est corrigé | [run 46406415903](https://github.com/ant25fr/Foniq/actions/runs/46406415903) ; au prochain arrêt, lire la pièce jointe `windows-crash-dumps` | Probablement corrigé : tests Windows réussis sur `0c2afd30` et `0f2d6a1d` (01/12/2026) |
| Des tâches macOS arm64 sont annulées faute d'exécuteur chez GitHub | « Re-run failed jobs » ; rien à changer dans le dépôt | Manque de capacité de GitHub |

### Distribution

| Effet | Piste | Statut |
|---|---|---|
| La version 0.9.0 n'a que six paquets sur sept : l'image macOS arm64 manque. La publication du site la réclame et échoue : le site en ligne garde le titre « vibez » (vérifié le 30/11/2026, et à l'adresse `/Foniq/` le 01/12/2026 ; l'ancienne `/Vybe/` répond 404) | [run 46414708279](https://github.com/ant25fr/Foniq/actions/runs/46414708279), « Re-run failed jobs » avec un compte du dépôt ; la publication du site suit | Confirmé |
| La vidéo du site et du README montre la v0.6.0, sous l'ancien nom ; le site le dit désormais | Tourner une vidéo avec la version actuelle | À refaire |

## 2. À vérifier dans l'application

| À vérifier | Piste |
|---|---|
| Cartes Vocoder, Cabinet et Vinyl : dessins à la souris et au rendu GPU (le disque tourne pendant la lecture), carte Plucked String | `widgets/picture_fx_device.rs`, `widgets/plucked_device.rs` |
| Effect Rack : liste des racks, flèches, dossier et disquette ; le rack dans Browser > FX sur une autre piste ; Annuler | `app/rack_presets.rs` |
| Browser : Library > Samples aligné, FX sans plugins, Plugins > Instruments et Effects | `app/views_browser_places.rs` |
| Visual Mix au rendu GPU : couleurs des pastilles, mire de la piste choisie | `widgets/visual_mixer.rs` |
| Browser > Library > Samples : dossiers, écoute et glisser vers une piste | `app/views_browser_places.rs` | OK mais pas aligné verticalement au reste
| Visual Mix : molette pour zoomer, glisser le fond pour se déplacer, double-clic pour tout revoir | `widgets/visual_mixer.rs` |
| Clips d'automation dans Arrange : Maj + glisser en haut d'une voie, déplacer, répéter, supprimer | `widgets/automation_lane_clips.rs` |
| Projet enregistré en Arrange, Mix ou Perform : rouvert dans sa vue | `app/project_io.rs` |
| Souffle sous Linux après la lecture : disparu avec un Echo usé (Wear) ? Sinon, noter les appareils du projet | `echo.rs` |
| Perform avec un limiteur ou un plugin à latence sur le master : tempo baissé puis remis pendant la lecture, curseurs des clips et du panneau du bas | `engine_clip_tempo.rs` |
| Vocoder (voix + scie, bruit, sidechain), Cabinet (cinq baffles, micro, distance), Vinyl (craquements à l'arrêt et en lecture) : à l'oreille | `vocoder.rs`, `cabinet.rs`, `vinyl.rs` |
| Velocity et Humanize dans la carte MIDI Effects : jouer au clavier, enregistrer, arpège | `midi_effects.rs`, `app/midi_effect_devices.rs` |
| Mix > Visual Mix : glisser les pastilles, double-clic, Échap, Annuler ; fenêtre étroite | `widgets/visual_mixer.rs` |
| Molette sur le BPM (souris et pavé tactile), noms tournés des cartes repliées, carte MIDI Effects repliée | `app/views_transport.rs`, `widgets/device_chrome.rs` |
| Presets ajoutés (environ 200) : à écouter appareil par appareil | `domains/device_presets_extra.rs` |
| Export MP3 V0 et V2 : lecture dans d'autres lecteurs, durée affichée | `export_encode.rs` |
| Écran d'accueil : affichage au démarrage, à l'ouverture d'un fichier par l'explorateur et par File > New Project, chaque modèle (son des retours compris), projets récents, « Open a project... », « Show at startup », Échap | `app/welcome.rs`, `app/views_welcome.rs` |
| Modèles personnels : « Save as Template » (nom, « Replace »), renommage dans l'écran (Entrée, Échap), suppression, « Set default » puis redémarrage | `app/welcome.rs`, `domains/welcome.rs` |
| Aperçu au survol d'un modèle ou d'un projet récent, dont un gros projet ; flèches et Espace sans effet derrière l'écran, le piano roll compris | `app/welcome.rs`, `app/keyboard.rs` |
| Démo « Northern Signal » (`demo-anthem.foniq`) : à écouter ; niveaux, équilibre grave et aigu, tonalité et absence de clips superposés vérifiés | `examples/make_anthem_demo.rs` | OK
| Tempo changé pendant la lecture de clips (scène, saisie, Tap) : à l'oreille, avec MIDI, audio warpé, métronome, follow actions et plugins synchronisés | `engine_clip_tempo.rs` |
| Signature de scène (7/8, 3/4) : accents du métronome, départ à la mesure, compteur | `engine_clip_tempo.rs`, `engine_metronome.rs` |
| Scènes à la souris : glisser un nom pour déplacer, insérer, dupliquer, supprimer pendant la lecture, puis annuler | `app/views_session.rs`, `domains/perform/scenes.rs` |
| Groupes dans Perform : lancer et arrêter depuis leur colonne, replier, mixer ; sends PRE/POST ; touches du clavier avec un groupe replié | `app/views_session.rs`, `state/project_tracks.rs` |
| Petite fenêtre : rangées visibles, mixeur compact, hauteur du panneau du bas (vu sur des images à 1280 × 760) | `app/views_detail.rs` |
| Vue Clips de Perform à la souris : lancer, arrêter, enregistrer, boucler et supprimer depuis la case ; renommer ; glisser et copier ; scènes ; « Stop all » ; titre de piste (clic, double-clic, clic droit) | `widgets/clip_slot.rs`, `app/views_session.rs` |
| Mini-mixeur de Perform : fader, panoramique et sends à la souris, activateur, Solo, armement d'une piste audio et MIDI, pendant la lecture ; bouton « Mixer », réglage de la hauteur par le bord haut, hauteur retrouvée au redémarrage, petite fenêtre | `app/views_session.rs` |
| Pistes de retour dans Perform : « + Return », sends A à F, renommage et « Delete Return » au clic droit (aussi dans Mix) | `app/views_session.rs`, `app/views_overlays.rs` |
| Scènes : double-clic pour renommer, clic droit (couleur, tempo), tempo pris au lancement à l'arrêt, enregistrement et réouverture | `domains/perform/scenes.rs` |
| Démos sombres « Black Furnace » (`demo-jumpup.foniq`, `demo-perform.foniq`) : à écouter et à jouer ; seuls les niveaux ont été mesurés | `examples/make_jump_up_demo.rs` | OK
| Affichage logiciel dans une vraie fenêtre, après la correction de la découpe (vérifié sur des images) | `third_party/iced_tiny_skia` |
| Vue Clips avec beaucoup de pistes (flèches), en modes Track Mutes et Instrument, et lisibilité dans les autres thèmes (Charcoal et Porcelain vus sur images) | `app/views_clip_launcher.rs` |
| « Convert Drums / Melody to MIDI » depuis le menu d'un clip audio d'Arrange | `app/views_overlays.rs` |
| Hauteur d'une voie d'automation à la souris dans l'éditeur de clip (Arrange vérifié) | `app/views_automation.rs` |
| Annuler un déplacement ou un groupement de pistes avec des plugins chargés, pendant la lecture | `state/same_channels.rs`, `app/project_replay.rs` |
| Décompte : à l'oreille, avec une prise audio puis MIDI, à différents tampons ; Stop pendant le décompte ; calage de la prise audio sur la mesure | `engine_count_in.rs`, `audio_input.rs` |
| Pièce jointe `windows-crash-dumps` : jamais produite, les tests Windows n'ayant pas replanté | `.github/workflows/ci.yml` |
| Boîte « Save / Discard / Cancel » à la souris, avec la fenêtre de choix du fichier (la suite après Save est couverte par un test) | `app/update_project.rs`, `app/views_close_confirm.rs` |
| `.foniq` : enregistrer, rouvrir et rouvrir un ancien `.fon` par les boîtes de fichiers (couvert par des tests) | `foniq-project/src/extension.rs` |
| Export WAV avec titre et artiste, relu par un lecteur du commerce | `export_tags.rs` | OK
| Glisser un en-tête : plusieurs pistes sélectionnées, voies d'automation ou de prises ouvertes, groupe replié, pendant la lecture avec des plugins | `app/header_drag.rs` |
| Glisser un effet dans Mix, avec un plugin, vers la fin de la chaîne ou devant l'instrument, et pendant la lecture | `app/device_drag.rs` |
| Clic droit « Add Audio/MIDI Track » sur une voie de prises et dans l'éditeur de Section | `views_overlays.rs`, `view_add_track_menu` |
| Poignée d'étirement d'Arrange : résultat à l'oreille, et gêne éventuelle avec le redimensionnement du bord droit (prise à la souris vérifiée) | `widgets/timeline/stretch_handle.rs` |
| Bouton « TIMESTRETCH » : clip bouclé, inversé ou avec des marqueurs de warp ; liste des modèles (repère vérifié sur un clip simple) | `widgets/audio_stretch_marker.rs`, `app/views_audio_clip.rs` |
| Écoute des six modèles (Complex, Complex Pro, Beats, Tones, Texture, Re-Pitch) à 50, 150 et 200 %, seuls et avec une transposition | `foniq-dsp/src/stretch_modes.rs` |
| Quantification audio d'un clip bouclé, inversé ou warpé : résultat à l'oreille ; « Re-warp all » avec des Sections et un lanceur, puis un seul Annuler | `app/audio_tasks.rs`, `app/media_import.rs` |
| Export DAWproject d'un projet avec warp, étirement, fondus et inversion, relu par Bitwig ; export MIDI avec tempo automatisé et changement de mesure relu par un autre logiciel | `dawproject.rs`, `app/daw_export.rs`, `midi_file.rs` |
| Clavier d'ordinateur sur un vrai AZERTY : octave et vélocité ; molette de modulation et aftertouch sur un vrai clavier | `app/computer_keyboard.rs`, `pitch_bend.rs` |
| Enregistrement MIDI en overdub et en boucle, décalage réglé, piste armée relue à l'ouverture (dessin de la prise vérifié) | `app/midi_recording.rs`, `app/views_arrangement.rs` |
| Enregistrer un kit de batterie sur un dossier déjà rempli : la question native « Replace Drum Kit Files? » | `app/drum_kits.rs` |
| Settings > Shortcuts : le geste « clic qui duplique » et Échap (réassignation et Reset du glisser vérifiés) | `app/views_settings_shortcuts.rs`, `shortcuts.rs` |
| Copie : simple Ctrl + clic droit, Ctrl + glisser à gauche, plusieurs clips, d'une piste à l'autre, dans une Section (Ctrl + glisser droit vérifié) | `widgets/timeline/clips/copy_drag.rs`, `leave_copies` |
| Dossiers de plugins : ajouter puis retirer un dossier dans l'application (scan et chargement d'un VST3 en un seul fichier vérifiés hors interface) | `app/plugins.rs`, `scanner.rs` |
| FONIQ 0.9.0 : installer chaque paquet publié et lancer l'application (scan et plugins isolés compris, avec les nouveaux noms d'exécutables) | `release.yml`, `packaging/` |
| Passage d'une version installée à la 0.9.0 sous Windows (anciens programmes et raccourcis retirés) et Linux (`.deb` `foniq` remplaçant `vibez`) | `packaging/windows/foniq.iss`, `Cargo.toml` |
| Tests macOS sur GitHub après la correction des deux tests de molette (30/11/2026), reproduite sous Windows en simulant le modificateur de macOS | `widgets/timeline/minimap_tests.rs`, `app/wheel_zoom_view_tests.rs` |
| La vidéo et le texte « under-it-all » du site montrent la v0.6.0 : à retourner avec la version actuelle | `site/index.html` |
| macOS : les images de la v0.8.1 sont construites ; les installer et lancer l'application sur un Mac | `release.yml` |
| Enregistrement MIDI avec un vrai clavier : calage des notes à l'oreille et à différents tampons, boucle, pédale, débranchement puis rebranchement | `app/midi_recording.rs`, `midi_ports.rs` |
| Option « One extra buffer » avec un plugin lourd du commerce, et repos d'un VST3 du commerce, éditeur ouvert et fermé | `bridge/pipeline.rs`, `vst3_host/sleep.rs` |
| Écoute du Maximizer avec Density ; crête vraie et LRA comparées à `ebur128` de ffmpeg ; étiquettes relues par un lecteur du commerce | `maximizer.rs`, `loudness.rs`, `export_tags.rs` |
| Charge avec la démo Drum and Bass sur le bureau réel : avant le repos des cinq derniers effets, 48 % affichés sur le drop et 63 % d'un cœur pour le fil de l'interface en affichage logiciel ; ni la charge ni la part de l'interface n'ont été remesurées | `foniq-engine`, interface |
| Pont des plugins : export depuis l'application avec un plugin, et un plugin vraiment lourd | `bridge/shm.rs`, `remote_instance.rs` |
| Pont des plugins sous macOS : l'attente interroge toujours la mémoire par petites siestes ; sa charge n'y a pas été mesurée. Sous Linux, le passage de `wait.rs` à `Signal` n'est pas compilé sur ce poste | `bridge/wait.rs` |
| Kickstart 2 isolé, dans l'application, à ton réglage de tampon : charge affichée avec la correction | `bridge/wait_windows.rs` |
| Timestretch : écoute à 50, 150 et 200 % (batterie et voix), champ « STRETCH % » et boutons « :2 » et « ×2 » dans la rangée Warp | `app/views_audio_clip.rs`, `warp.rs` |
| Écoute de Duck, calé sur le temps et déclenché par sidechain, en lecture et à l'export | `foniq-dsp/src/duck.rs` |
| Écoute de Tape, Exciter, Microshift, Maximizer et Analog Drums ; cartes Duck et Maximizer en thème clair ; loudness affichée pendant la lecture d'un vrai morceau | `foniq-dsp`, `analog_drums.rs` |
| Écoute des glissements de fader, de send et du fondu de solo ; reprise d'une automation avec un contrôleur MIDI | `mixer/glide.rs`, `app/automation_takeover.rs` |
| En thème sombre, le texte clair paraît un peu plus fin et les voiles transparents plus faibles : à juger sur un écran réel | `Cargo.toml` |
| Pas à pas avec un contrôleur MIDI, écoute de la probabilité et des répétitions | Fonctions du 27/11/2026 |
| Forme d'onde d'un enregistrement en boucle (demande une entrée audio) | `domains/audio_recording.rs` |
| À la souris : les poignées de fondu d'un clip survolé prennent une bande de 7 px en haut de son corps, auparavant au curseur et au redimensionnement | `widgets/timeline/fade_drag.rs` |
| Éditeurs de plugins (Odin2, VIBE FM, Synth MultiBand 3) sur le bureau réel, au clavier compris | `bridge/helper.rs` |
| Première ouverture d'un éditeur isolé, qui a dépassé 20 s une fois sans se reproduire : l'attente est portée à 60 s et Xlib est préparé pour plusieurs fils | `bridge/x_errors.rs`, `GUI_OPEN_TIMEOUT` |
| Nombre de périodes de la sortie à l'oreille, à 1 et petit tampon | `stream_config.rs` |
| Sortie audio sous Windows et macOS avec la copie de CPAL (non modifiée pour eux) | `third_party/cpal-alsa` |
| Saut vers un repère calé sur la mesure : à l'oreille, avec une automation de tempo et une boucle | `engine_tempo.rs` |
| Saisie pas à pas au clavier d'un vrai AZERTY ; voies CHA et REP à la souris | `app/step_input.rs`, `velocity_lane.rs` |
| Export DAWproject (repères, tempo, signatures) relu par Bitwig | `dawproject.rs` |
| Dither « Shaped » à l'écoute | `export_encode.rs` |
| Pont : priorité temps réel donnée par rtkit sur un poste sans droit direct ; paramètres bougés dans un éditeur CLAP et VST3 ; plugin CLAP qui s'endort et se réveille | `bridge/helper.rs`, `clap_host/instance.rs` |
| Éditeurs GTK (XEmbed) hors isolation (corrigés dans le pont) : aucun plugin GTK installé pour l'essai | `xembed.rs` |
| Redimensionnement demandé par un plugin CLAP dans le pont : aucun plugin installé ne le demande | `bridge/helper.rs` |
| Écoute de la démo Drum and Bass `demo-dnb.foniq` : mesurée, jamais écoutée | `examples/make_dnb_demo.rs` |
| Spyglass à l'oreille et comparé à un autre analyseur ; témoins d'écrêtage avec un vrai signal d'entrée et sur la barre de contrôle | `spyglass.rs`, `widgets/level_meter.rs` |
| Molette sur les voies d'Arrange avec un pavé tactile ; cinq vues de Spyglass dans les thèmes clairs | `clips.rs`, `spyglass_device.rs` |
| Export depuis l'application : la boîte de dialogue ne s'ouvre pas sur l'affichage de vérification | `app/update.rs`, `ExportProject` |
| Coupures audio avec ton propre projet : aucune sur le projet d'essai | `stream_config.rs` |
| Paquets à la prochaine publication : `cargo deb`, AppImage, installateur et image macOS | `Cargo.toml`, `release.yml`, `foniq.iss` |
| Messages d'erreur du pont sous Windows ; compilation de LAME, isolation et rappels de descripteurs CLAP sous macOS | `Cargo.toml`, `bridge/`, `clap_host/host_impl.rs` |

### Vérifié par vous le 01/12/2026

| Vérification | Résultat |
|---|---|
| Hauteur d'une voie d'automation dans Arrange | OK |
| Perform en Clips seuls | OK ; aucun ancien projet à Sections à essayer (conversion couverte par des tests) |
| Clips d'automation à la souris | OK |
| Convert Drums / Melody to MIDI | OK, mais absent du menu d'Arrange (corrigé depuis) |
| Aide au survol | OK |
| Cartes repliées | OK |
| « Re-warp all » et changement de tempo avec des prises warpées | OK |

### Vérifié le 01/12/2026

Sous Windows 11, sans l'interface : aucun outil de pilotage du bureau n'était
disponible. Rien n'a été écouté.

| Vérification | Résultat |
|---|---|
| Binaires de publication (`cargo build --release -p foniq --bins`) | Les trois sont produits |
| Scan isolé des dossiers VST3 et CLAP installés | 58 VST3 et 4 CLAP trouvés, sans plantage ; seule la version 32 bits de TDR Nova est écartée |
| Pont : Odin2 en CLAP (`FONIQ_TEST_CLAP`) | Chargement, note, paramètre, état et fermeture réussis |
| Pont : Kickstart 2, Odin2, Vital et ShaperBox 3 en VST3 | Chargés en moins de 0,4 s, 200 blocs traités sans erreur, état rendu, fermeture propre |
| Reprise des réglages : `%APPDATA%\vibez` et `%APPDATA%\foniq` | Copiés (`plugins.json` identique) |
| Explorateur Windows : associations | `.foniq` n'en a aucune ; `.fon` appartient aux polices (`fonfile`) |
| CI de `d48bce73` sur GitHub | Tests Windows et Linux réussis, étape « Keep crash dumps » comprise ; tâches macOS arm64 annulées |
| Publication 0.9.0 | Six paquets sur sept en ligne ; le site échoue à l'étape qui réclame le septième |

### Vérifié le 30/11/2026

Sur un affichage séparé de 1600 × 900, avec des réglages isolés, la démo, un
projet neuf et un son de synthèse. Rien n'a été écouté.

| Vérification | Résultat |
|---|---|
| Glisser une carte d'effet devant une autre ; glisser un appareil dans une chaîne de l'Effect Rack | L'ordre change, la barre orange montre la place sur la chaîne |
| En-têtes : insertion au clic droit, réordre, entrée dans un groupe, ajout au clic droit dans le groupe, repli | Conformes |
| Poignée d'étirement (150 %) et repère TIMESTRETCH (169 %) | La longueur et le pourcentage suivent |
| Ctrl + clic droit glissé sur un clip | Une copie est posée, l'original reste |
| Réassigner « Copy clip by dragging » avec Alt, puis Reset | Libellés et message justes |
| Nouveau projet avec des modifications, puis Discard | La question apparaît, le projet neuf s'ouvre |
| Thème Porcelain, menu Edit, logo | Lisibles, menu aligné sous son bouton |
| Ctrl+Alt+K, armement, prise au clavier d'ordinateur | Notes dessinées pendant la prise, clip « Take » à l'arrêt |
| Anciens réglages dans `.config/vibez` seulement | Copiés vers `.config/foniq` (thème et projets récents repris) |

Restent à faire ailleurs : écoute, vrai clavier MIDI, Windows, macOS, Bitwig,
paquets publiés et GitHub. Les boîtes de dialogue de fichiers (enregistrer,
exporter, kits, dossiers de plugins) n'ont pas été essayées.

### Vérifié le 28/11/2026

Sur un affichage séparé de 1600 × 900 (puis 1280 × 800 et 1600 × 1300), avec un
projet d'essai : groupe, prises, boucle, automation de tempo, de volume et de
panoramique, nouveaux effets, Analog Drums et Odin2. Rien n'a été écouté.

| Vérification | Résultat |
|---|---|
| Les 20 thèmes, vue Arrange et appareils | Lisibles |
| Cartes Tape, Exciter, Microshift et Analog Drums en thème Porcelain | Correctes |
| Encadrement des groupes avec voies de prises, thème Porcelain | Correct |
| Règle des secondes et position sous automation du tempo | Justes, comparées au calcul |
| Reprise à la souris d'un fader automatisé | La courbe est suspendue ; voir les deux défauts de signalement ci-dessus |
| Échelle 80 % | Correcte ; 150 % en défaut (ci-dessus) |
| Réglages de follow action | Corrects en 1600 px ; en défaut à 1280 px |
| Pads d'Analog Drums dans Perform | Nommés par élément |
| Éditeurs d'Odin2 et VIBE FM : ouverture, glissement d'un potard, fermeture par la fenêtre, réouverture | Fonctionnent dans le pont ; hors isolation, VIBE FM s'ouvre à sa taille |
| Lecture du projet d'essai avec Odin2, sortie muette, 55 s à 512 puis à 256 | Aucun message « underrun » (quantum PipeWire non forcé ce jour) |
| Exports WAV, FLAC et MP3 à 44,1, 48 et 96 kHz, relus par ffmpeg | Sans erreur, titre présent, MP3 à 48 kHz depuis 96 |
| Loudness intégrée comparée à `ebur128` de ffmpeg | Écart d'au plus 0,1 LU, la précision affichée par ffmpeg |
| Binaires de publication (`cargo build --release -p foniq --bins`) | Les trois sont produits et listés par les paquets |
| Réponse audio de mauvaise taille du pont | Sans objet depuis la mémoire partagée : la taille est fixée par la demande |

## 3. Limites connues

### Écran d'accueil et modèles

| Effet | Piste | Statut |
|---|---|---|
| L'aperçu est un texte (tempo, pistes, retours, scènes, clips), sans image ni écoute ; les fichiers DAWproject n'en ont pas | `app/welcome.rs` | Limite connue |
| Un modèle par défaut qui contient du son se charge après l'apparition de l'écran ; choisir autre chose entre-temps annule ce chargement | `app/welcome.rs` | Choix |
| Un modèle renommé ou déplacé hors de l'application n'est plus le modèle par défaut au démarrage suivant | `app/welcome.rs` | Choix |

### Perform, clips d'automation et conversion en MIDI

| Effet | Piste | Statut |
|---|---|---|
| Changement de tempo pendant la lecture : un clip audio warpé joue sa version à l'ancien tempo, depuis la position recalculée, jusqu'à la fin de son nouvel étirement | `engine_clip_tempo.rs`, `app/media_import.rs` | Limite connue |
| Le tempo d'une scène est appliqué au début du bloc audio qui contient sa limite : la fin de la scène précédente, moins d'un bloc, est jouée au nouveau tempo. Une scène avec tempo ou signature lance toutes ses pistes sur la quantification la plus longue | `engine_clip_tempo.rs`, `app/clip_launcher.rs` | Choix |
| Le tempo reste fixe pendant une Section, une prise de clip ou une capture (F5) | `engine_clip_tempo.rs` | Choix |
| La signature d'une scène règle le métronome, la quantification en mesures et le compteur « Bar Beat » ; décomptes, longueurs d'enregistrement, follow actions et piano roll comptent encore en 4/4, et la capture vers Arrange ne la reporte pas | `engine_clip_tempo.rs` | Limite connue |
| « Performance Time » est recalculé à chaque changement de tempo : il suit la position musicale, pas le temps écoulé | `app/views_transport.rs` | Limite connue |
| Les scènes ne sont pas exportées en DAWproject ni en MIDI | `domains/perform/scenes.rs` | Limite connue |
| Les pistes de retour qui ne tiennent pas à côté de deux colonnes sont masquées ; au-delà de six retours, les sends défilent dans le mixeur | `app/views_session.rs` | Limite connue |
| Sur une petite fenêtre le mixeur passe en forme compacte (volume, activateur, Solo, armement) pour garder six rangées ; tirer son bord haut rend le mixeur entier avec trois rangées au moins. La place est estimée | `app/views_session.rs`, `mixer_height` | Choix |
| Les actions d'une case (enregistrer, boucle, supprimer) ne se montrent qu'au survol, sans bulle propre | `widgets/clip_slot.rs` | Choix, comme une vue Session |
| La grille montre au plus 128 rangées à partir de la première choisie ; les flèches atteignent les suivantes | `app/views_clip_launcher.rs` | Choix |
| Le code des Sections reste dans l'application, sans accès depuis l'interface ; les Sections d'un projet converti sont gardées dans le fichier | `domains/perform` | Choix, pour ne rien perdre |
| Conversion d'une Section : une piste n'y garde qu'un clip audio, le premier, ramené au début ; les notes sont réunies en un clip | `app/perform_clips_adoption.rs` | Limite connue |
| Un clip d'automation répète son premier passage : seules ses retouches y durent. Déplacer des clips d'Arrange, Capture ou effacer du temps change les points sans déplacer le clip d'automation | `foniq-core/src/automation_clip.rs` | Limite connue |
| Les clips d'automation se manient dans leur voie : pas de copie vers une autre piste, ni de menu, ni de raccourci | `widgets/automation_lane_clips.rs` | Limite connue |
| Conversion en MIDI : clips d'Arrange seulement ; une voix à la fois en mélodie ; trois éléments de batterie ; pas de mode Harmonie | `audio_to_midi.rs` | Limite connue |

### Quantification et exports DAWproject

| Effet | Piste | Statut |
|---|---|---|
| La quantification écrit dans le nouveau son la boucle, l'inversion et le warp : le clip obtenu n'est plus bouclé ni inversé en tant que réglage ; gain, fondus et couleur restent réglables | `app/audio_tasks.rs`, `played_audio.rs` | Choix |
| DAWproject : un clip warpé, étiré, transposé, inversé, avec gain ou fondus est exporté comme un WAV rendu de sa longueur : sa boucle et ses réglages ne se retrouvent pas dans l'autre logiciel | `app/daw_export.rs` | Choix, le format ne les dit pas tous |
| Ces rendus sont gardés en mémoire le temps de l'export | `dawproject.rs`, `ExportMedia` | Limite connue |
| MIDI : un tempo automatisé est écrit en paliers d'au plus un quart de temps | `app/stem_export.rs`, `midi_export_timing` | Choix |

### Timestretch des clips audio

| Effet | Piste | Statut |
|---|---|---|
| De 25 à 400 %. Le son n'est calculé qu'au relâchement : pendant le geste, seule la forme d'onde suit, sans écoute | `stretch_handle.rs`, `audio_stretch_marker.rs` | Choix de conception |
| Les modèles portent les noms de Live sans en reprendre les algorithmes : Complex et Complex Pro viennent de Signalsmith, les autres sont plus simples, sans réglages (grain, découpage, formants) | `stretch_modes.rs` | Limite connue |
| Complex Pro ne diffère de Complex que par une analyse plus fine et le maintien des formants sous transposition | `time_stretch.rs`, `signalsmith_fine` | Limite connue |
| Beats découpe aux attaques détectées à la sensibilité par défaut, pas aux marqueurs de transitoires du clip | `stretch_modes.rs`, `beats` | Limite connue |
| Un seul repère, à la fin de l'audio ou de la boucle : il étire tout le clip, sans points intermédiaires (les marqueurs de warp en jouent le rôle) | `audio_stretch_marker.rs` | Limite connue |
| La poignée prend le coin inférieur droit du clip, qui redimensionnait auparavant | `stretch_handle.rs` | Choix |
| Un geste de copie réglé sur Alt ignore aussi l'aimantation, qu'Alt suspend pendant un glissement | `shortcuts.rs`, `drag_steps.rs` | Limite connue |
| Un geste de copie demande Ctrl (Cmd sur macOS) ou Alt : un clic simple ou avec Maj reste une sélection | `shortcuts.rs`, `KeyCombo::pointer` | Choix |
| Le rendu se fait en arrière-plan : une sauvegarde demandée pendant ce temps attend sa fin, l'autosauvegarde aussi | `app/update_project.rs` | Choix |
| Un clip raccourci puis rallongé ne rend pas aux clips voisins ce qu'il avait recouvert ; Annuler le fait | `overwrite.rs` | Choix, comme tout clip allongé |

### Maximizer, loudness et formats d'export

| Effet | Piste | Statut |
|---|---|---|
| Au-delà de deux canaux, le Maximizer limite chaque paire séparément (quatre paires au plus) ; Density ne suréchantillonne pas, son gain étant trop lent pour replier le spectre | `maximizer.rs` | Choix de conception |
| La loudness mesure la paire principale, sans le métronome ni l'écoute du navigateur, comme l'export | `engine.rs` | Choix de conception |
| FLAC n'a pas d'échantillons flottants : 16 ou 24 bits. MP3 à débit constant (128 à 320) ou variable (V0, V2), sans réglage plus fin | `export_encode.rs` | Limite du format ou choix |

### Nouveaux appareils (priorité 35) et mixeur visuel (priorité 40)

| Effet | Piste | Statut |
|---|---|---|
| Les dessins du Vocoder, du Cabinet et de Vinyl suivent les réglages, pas le son : ni niveaux par bande, ni vu-mètre ; Carrier et Cabinet se choisissent par un potard à crans | `widgets/picture_fx_device.rs` | Limite connue |
| Les samples fournis (Clark Audio) apparaissent dans Library > Samples depuis le dossier source ou à côté du programme, mais ne sont pas ajoutés aux paquets de version : leur licence de diffusion n'est pas connue | `state/browser_state.rs` | À décider |
| Le zoom du Visual Mix n'est pas gardé quand on change d'onglet ou de vue | `widgets/visual_mixer.rs` | Limite connue |
| Un clip d'automation porte le titre « Automation », pas le nom du paramètre ; un point en haut de la voie passe sur sa barre de titre | `widgets/automation_lane_clips.rs` | Limite connue |
| Cabinet : cinq réponses intégrées, calculées ; pas de chargement d'un fichier de réponse impulsionnelle | `cabinet.rs` | Limite connue |
| Vocoder : porteuse bruit, scie ou sidechain (entrée « Carrier »), sans suivi de hauteur du modulateur ni porteuse stéréo | `vocoder.rs` | Limite connue |
| Humanize ne fait qu'avancer le retard : une note n'arrive jamais en avance ; au-delà de 64 notes retenues à la fois, les suivantes ne sont pas décalées | `midi_effects.rs` | Choix |
| Velocity et Humanize se règlent par menus à pas fixes, pas par potards | `app/midi_effect_devices.rs` | Limite connue |
| Visual Mix montre les pistes et les retours, pas le master ni les groupes ; deux pastilles au même endroit se recouvrent | `widgets/visual_mixer.rs` | Limite connue |

### Repos des appareils

| Effet | Piste | Statut |
|---|---|---|
| Un VST3 placé en effet qui jouerait seul sans se déclarer « Generator » resterait muet après 10 s de silence, jusqu'au prochain son, réglage ou départ de lecture, éditeur fermé | `vst3_host/sleep.rs` | Choix de conception, comme la suspension de Cubase |
| À l'arrêt, l'Echo ne pose plus de souffle sur sa bande : ses répétitions s'éteignent puis il se repose. Le dithering de Bitcrush se coupe après 10 s de silence | `echo.rs`, `bitcrush.rs` | Choix de conception |
| Plugins d'instrument : ni pitch bend, ni molette de modulation, ni aftertouch ne leur parviennent (aucune voie de contrôleurs MIDI vers CLAP, VST3 et le pont) | `foniq-plugin-host` | Limite connue |

### Pont des plugins

| Effet | Piste | Statut |
|---|---|---|
| Sans l'option « One extra buffer », le thread audio attend le calcul du plugin au plus ce qu'il reste du bloc | `remote_instance.rs` | Réglage |
| L'option ajoute un tampon de délai (celui réglé au chargement), vaut pour les plugins chargés ensuite et jusqu'à 32 canaux | `bridge/pipeline.rs` | Limite connue |

### Enregistrement MIDI, clavier et aide

| Effet | Piste | Statut |
|---|---|---|
| Seules les notes sont enregistrées : ni molette de pitch, ni contrôleurs ; la pédale allonge les notes. Enregistrer les contrôleurs demande qu'un clip les contienne, les rejoue et les montre | `domains/midi_recording.rs`, `NoteClipInfo` | Limite connue |
| La molette de modulation et l'aftertouch de canal donnent un vibrato fixe (5,5 Hz, un demi-ton au plus) aux instruments intégrés qui ont une hauteur ; les plugins ne les reçoivent pas, l'aftertouch par touche et les changements de programme sont ignorés | `pitch_bend.rs`, `midi_input.rs` | Limite connue |
| Le décompte ne vaut que pour les prises d'Arrange lancées à l'arrêt ; il se règle dans Settings > MIDI et non sur le métronome comme dans Live ; ses clics ne sont pas retardés de la compensation de latence | `engine_count_in.rs` | Limite connue |
| La carte Modulators ne se replie pas ; replier ne s'annule pas, comme dans Live | `app/views_devices.rs`, `app/device_drag.rs` | Limite connue |
| En overdub, les clips repris sont réunis en un seul, leurs boucles écrites passage par passage | `domains/midi_recording.rs`, `Landing::take_in` | Choix |
| La quantization s'applique à l'arrêt de la prise, avec le réglage du moment ; elle déplace le début des notes, pas leur fin, sur une grille comptée depuis le début du morceau | `domains/midi_recording.rs`, `quantize` | Comme Live |
| La barre de contrôle ne tient sur une rangée qu'à partir de 1700 px depuis l'ajout du bouton Q (1600 auparavant) | `app/views_control_bar.rs` | Choix |
| La prise se dessine pendant l'enregistrement, mais en boucle les passages ne sont pas rejoués avant la fin | `app/midi_recording.rs` | Limite connue |
| Une seule piste armée | `domains/midi_recording.rs` | Limite connue |
| Le délai propre au clavier et au pilote n'est pas mesuré : il se règle à la main (Settings > MIDI) | `app/midi_recording.rs`, `lead` | Limite connue |
| Le clavier d'ordinateur joue les pistes d'Arrange une fois activé ; ses touches ne servent alors plus de raccourcis simples | `domains/computer_keyboard.rs` | Choix, comme Live |
| L'aide au survol ne couvre pas encore toutes les fenêtres | `widgets/help.rs` | Limite connue |

### Duck

| Effet | Piste | Statut |
|---|---|---|
| Six courbes fixes : pas d'enveloppe dessinable ni de conversion d'un fichier audio en courbe (Duck 2 le propose) | `duck.rs` | Limite connue |
| Une seule bande basse, séparée en 12 dB par octave ; pas de multibande à trois voies | `duck.rs` | Limite connue |
| Pas de déclenchement MIDI | `duck.rs` | Limite connue |
| En mode Beat, la source de sidechain reste proposée mais ne sert pas ; à l'arrêt, le signal passe sans atténuation | `duck.rs`, `widgets/effect_slot.rs` | Choix de conception |
| Dans un rack, le mode Sidechain ne reçoit que le signal du rack | `rack.rs` | Limite connue |

### Tape, Exciter, Microshift et Analog Drums

| Effet | Piste | Statut |
|---|---|---|
| Tape et Exciter ne suréchantillonnent pas : un Drive élevé sur un signal aigu replie des harmoniques | `tape.rs`, `exciter.rs` | Choix de conception |
| Les trois effets ne traitent que deux canaux | `foniq-dsp` | Choix de conception |
| Analog Drums : une voix par élément, pas de volume ni de panoramique par élément, pas de pitch bend | `analog_drums.rs` | Choix de conception |

### Navigation, repères et piano roll

| Effet | Piste | Statut |
|---|---|---|
| La barre de contrôle ne tient sur une rangée qu'à partir de 1700 px : la resserrer demande une seconde présentation du transport | `app/views_control_bar.rs` | Choix assumé, non levé le 29/11 |
| Les tirages de probabilité sont les mêmes à chaque tour de la boucle d'Arrange (ils changent d'un passage de boucle de clip à l'autre) | `foniq-core/src/note_play.rs`, `sounds` | Limite connue, venue de l'export identique à l'écoute |
| Un saut calé sur la mesure demandé pendant une Capture est immédiat | `engine_transport_commands.rs`, `command_queue_jump` | Limite connue |

### Exports

| Effet | Piste | Statut |
|---|---|---|
| Le format DAWproject n'a pas de champ pour la tonalité du projet : elle n'est pas écrite | `foniq-project/src/dawproject.rs` | Limite du format |

### Tempo, signatures et modulateurs

| Effet | Piste | Statut |
|---|---|---|
| Sous automation du tempo, l'audio suit en changeant de hauteur (comme Re-Pitch) : pas d'étirement en direct, et les clips non warpés suivent aussi | `mixer/channel_strip.rs`, `render_repitched` | Limite connue (écart avec Live) |
| L'automation du tempo interdit l'enregistrement audio, le freeze et le bounce d'une piste | `app/audio_recording.rs`, `app/track_freeze.rs` | Limite connue |
| L'aimantation « Bar » et les barres du piano roll restent tous les quatre temps | `state/ui_types.rs`, `widgets/piano_roll/draw.rs` | Limite connue |
| Les libellés de longueur et l'inspecteur de clips comptent en 4/4 | `foniq-core/src/time.rs` | Limite connue |
| Perform, le lanceur de clips et le décompte comptent en 4/4 au tempo du projet | `engine_metronome.rs` | Limite connue |
| Les potards d'un paramètre modulé montrent sa valeur centrale, sans animation | `widgets/device_controls.rs` | Limite connue |
| Dans Perform, la modulation est mise à jour une fois par bloc audio | `engine_section_queue.rs`, `engine_clip_launcher.rs` | Limite connue |
| Les plugins, sends, mute et swing ne sont pas modulables ; 4 modulateurs et 8 cibles par canal | `foniq-core/src/modulation.rs` | Limite connue |
| La carte Modulators a une largeur fixe, sans les quatre largeurs de la charte | `app/modulator_devices.rs` | Écart à la charte |
| La courbe du LFO suit la lecture d'Arrange ; à l'arrêt ou dans Perform, sa phase peut différer de celle du moteur (la vitesse est la même) | `app/modulator_devices.rs` | Limite connue |
| La courbe du LFO se rafraîchit à 30 images par seconde et ne montre pas fidèlement les fréquences au-delà d'environ 10 Hz | `app/mod.rs` | Limite connue |

### Racks et follow actions

| Effet | Piste | Statut |
|---|---|---|
| Un rack ne contient que des effets intégrés : ni plugins, ni instruments, ni racks imbriqués | `foniq-core/src/rack.rs` | Limite connue |
| Un rack d'une voie de plus de deux canaux laisse passer le signal non traité | `foniq-dsp/src/rack.rs`, `process` | Limite connue |
| Ajouter, retirer, déplacer ou contourner un effet du rack, ou changer un mapping, reconstruit le rack : les queues de delay et de reverb sont coupées | `domains/rack.rs` | Limite connue (écart avec Live) |
| Seuls les macros et les volumes de chaîne sont automatisables, pas les paramètres internes | `domains/rack.rs` | Limite connue |
| Une macro couvre toute la plage du paramètre : pas de réglage de plage | `domains/rack.rs`, `Map` | Limite connue |
| Pas de sidechain ni d'indicateurs de réduction de gain pour les effets d'un rack | `app/views_devices.rs` | Limite connue |
| Depuis le Browser, un rack enregistré s'ajoute en fin de chaîne ; depuis la barre d'un rack, il remplace son contenu. Ses étiquettes du Browser sont celles de l'Effect Rack | `app/rack_presets.rs` | Choix |
| Les follow actions sont déclenchées par le rafraîchissement de l'interface : une interface bloquée peut les retarder d'un pas | `domains/perform/follow_actions.rs` | Limite connue |

### Prises, groupes, gel et MIDI

| Effet | Piste | Statut |
|---|---|---|
| Pas de renommage, déplacement ou rognage dans une voie de prise | `widgets/timeline/take_lane.rs` | Limite connue (écart avec Live) |
| La voie d'un groupe ne montre ni les prises en cours d'enregistrement ni la sélection de temps, et n'accepte pas de dépôt d'échantillon | `widgets/group_lane.rs` | Limite connue |
| Pas de prises MIDI : Arrange n'enregistre que l'audio | `app/audio_recording.rs` | Limite connue |
| Les parties montées se raccordent par deux fondus de 4 ms, pas par un fondu enchaîné | `domains/arrangement/takes.rs` | Limite connue |
| Une version antérieure à la gestion des prises ouvrant le projet jouerait les prises par-dessus le montage | champ `take_lane` du fichier de projet | Limite connue |
| Une piste gelée ne joue pas ses clips figés dans Perform : elle rejoue ses instruments | `engine_graph.rs` | Limite connue (Live fige aussi la vue Session) |
| La molette de pitch et le vibrato n'agissent pas sur les plugins ni sur Analog Drums | `foniq-plugin-host`, `analog_drums.rs` | Limite connue |

### Spyglass et témoins d'écrêtage

- Le spectrogramme montre les niveaux mesurés, sans la pente Tilt, pour que ses
  couleurs correspondent à son échelle (de -80 à 0 dB).
- Le piano roll cadre les notes d'après la hauteur estimée du panneau ; une
  étendue plus haute que la grille est centrée, ses extrêmes hors de vue.
- Le spectrogramme et les crêtes maintenues couvrent les six dernières secondes
  reçues par la carte : ils repartent de zéro quand on change de piste.
- Le spectre mesure la somme des deux côtés : ce qu'ils portent en opposition
  n'y paraît pas, la corrélation le signale.
- Dans un rack, la carte de Spyglass ne reçoit aucune mesure.
- La mesure intégrée court depuis le dernier Reset, pas depuis le début de la
  lecture ; Reset compte comme une modification du projet.
- Le témoin s'éteint après trois secondes, sans maintien jusqu'au clic comme
  dans Live. Celui d'un appareil n'existe que tant que sa carte est affichée, et
  peut rester ces trois secondes quand une autre piste prend sa place.

### Petits écrans et grandes échelles

- Sous 700 px de hauteur d'interface, les pads de Perform sont aplatis et
  n'affichent que leur numéro ou leur nom, sans titre de surface.
- Quand le panneau du clip est bas, la voie de vélocité s'efface devant les
  notes, et le piano roll peut ne montrer que deux ou trois touches.
- La construction de section disparaît quand l'espace ne laisse pas 260 px à
  côté des pads.

### Fichiers déposés ensemble

- Quand les durées sont inconnues ou changées par le warp, les clips ne se
  chevauchent plus mais peuvent se suivre dans l'ordre de leur préparation
  plutôt que dans celui de la sélection.

### En-têtes de piste

| Effet | Piste | Statut |
|---|---|---|
| La liste des pistes et la chaîne d'appareils ne défilent pas seules quand un élément glissé atteint leur bord ; la molette reste utilisable | `app/views_arrangement.rs`, `app/views_devices.rs` | Limite connue |
| Un effet se déplace dans sa chaîne, pas vers une autre piste ni entre chaînes d'un rack | `app/device_drag.rs` | Limite connue |
| Un groupe vidé de ses pistes passe au bas de la liste | `views_arrangement.rs`, groupes sans piste | Limite connue |
| Le glisser n'existe que dans Arrange, pas dans l'éditeur de Section ni dans Mix | `app/header_drag.rs` | Choix |

## 4. Zones relues

Export DAWproject, effets intégrés, entrée MIDI, sends, groupes, freeze, démarrage,
transport du moteur, rendu hors ligne, métronome, autosauvegarde, navigateur
(recherche, résultats, sélection, tags, scan des racines, 27/11/2026), cartes des
effets simples et menu contextuel des clips (27/11/2026), ordonnancement des notes
par bloc, application des warps et éditeur de clip audio (27/11/2026).

En partie : lanceur de clips (lancement, édition des cases), enregistrement audio
(aperçu en boucle, finalisation, suivi de l'entrée, enregistrement de clips),
navigateur (ni la carte des sons ni l'audition en détail).

La console de mixage et le pont des plugins CLAP ont été revus le 27/11/2026.

Le 28/11/2026 : follow actions du lanceur (domaine, file, moteur), racks
(domaine, carte, noyau et DSP), carte des modulateurs et poignées de gain,
Perform (sections, Capture, Section Record), protocole du pont (mémoire
partagée, attente, fils), marqueurs de warp. Il ne reste plus de zone jamais
relue. Repris ensuite : faders et potards de la console (molette, double-clic)
et découpe aux marqueurs d'un clip inversé. Repris avec la quatrième série :
rejeu du projet à l'ouverture (marqueurs de warp), retrait de chaînes de rack
et dépôt multi-fichiers sur une piste, refus d'édition pendant un Section
Record, relâchement de touche au débordement de l'anneau du pont.

Le 28/11/2026, les vérifications du chapitre 2 ont ajouté : intégration continue,
export face à l'automation suspendue, affichage à d'autres tailles et échelles,
projet de démonstration.

Le 29/11/2026, quatrième série : probabilité et exports (MIDI, DAWproject,
dither), saut quantifié du transport, saisie pas à pas, mémoire partagée et
paramètres du pont, repos des effets restants et des plugins CLAP.

Le 29/11/2026 : surveillance des dossiers du navigateur, fenêtres des éditeurs
de plugins sous X11 (isolées ou non), molette le long de la timeline, liens de
distribution.

Le 30/11/2026, recherche d'ensemble, par sondages dans le code et non fichier par
fichier : ouverture, nouveau projet et enregistrement ; préférences et
raccourcis ; exports DAWproject, MIDI et audio ; suppression d'une piste ;
quantification audio, warp et étirement ; gestes de la timeline ; chargement des
kits ; routeur des messages (marquage et annulation). Le moteur audio, les DSP,
le pont des plugins, l'enregistrement et Perform n'ont eu qu'un survol par
recherche de motifs : ils restent à relire.

Le 30/11/2026, MIDI : analyse des messages reçus, touches tenues et pédale,
MIDI learn, branchement des ports, saisie pas à pas, enregistrement. L'import
et l'export de fichiers MIDI et le pont des plugins n'ont pas été relus.

Le 01/12/2026 : glisser des en-têtes et des appareils (annulation, pistes
gelées, groupes repliés), re-warp des prises, étiquettes des exports.

Le 30/11/2026 : ordre des pistes et des groupes dans Arrange (ajout,
sélection, glisser des en-têtes, menus contextuels, annulation).

## 5. Historique des corrections

Du plus récent au plus ancien. Dernier lancement complet des tests : 4179 réussis,
4 ignorés, aucun échec (02/12/2026, workspace complet).

### 02/12/2026 : retours sur le Browser, le Cabinet, le Visual Mix et le rack

| Effet corrigé | Où |
|---|---|
| Après Mix > Visual Mix puis une autre vue, le panneau des appareils se redimensionnait, contre la hauteur fixe décidée le 29/11/2026 : l'onglet repasse sur Devices et garde 320 px, Visual Mix compris | `domains/view.rs`, `app/views_detail.rs` |
| Les pastilles du Visual Mix pouvaient perdre la couleur de leur piste : elles étaient dessinées dans une zone découpée, abandonnée | `widgets/visual_mixer.rs` |
| Samples n'était pas aligné avec Instruments, FX et Plugins | `app/views_browser_places.rs` |

Changements demandés : FX ne liste que les effets intégrés et les racks
enregistrés ; Plugins a deux sous-catégories, Instruments et Effects ; micro du
Cabinet vu de face ; mire et valeurs de la piste choisie dans le Visual Mix ;
barre de presets complète sur l'Effect Rack.

### 02/12/2026 : cartes dessinées, presets de rack, Samples, clips d'automation

| Effet corrigé | Où |
|---|---|
| Un projet s'ouvrait dans la vue affichée à ce moment : il s'ouvre dans celle où il a été enregistré (Arrange pour un ancien fichier, sauf s'il n'a que des clips de Perform) | `app/project_io.rs` |
| En rendu logiciel, les traits droits verticaux ou horizontaux disparaissaient (grilles, cordes et frettes) : leur boîte d'élimination n'avait pas de largeur | `third_party/iced_tiny_skia/src/engine.rs` |

Ajouts : cartes Vocoder, Cabinet (baffle d'ampli et micro) et Vinyl (disque qui
tourne) ; carte Plucked String redessinée ; presets de rack (Save Rack, Add
Rack, Browser > FX) ; Library > Samples ; zoom du Visual Mix ; clips
d'automation dessinés comme des clips MIDI. Chaque défaut a son test.

### 02/12/2026 : curseurs de Perform, souffle, priorités 35 et 40, presets, limites

| Effet corrigé | Où |
|---|---|
| Avec une latence sur le master (limiteur, plugin), les curseurs des clips de Perform restaient figés après un tempo baissé puis remis, aussi longtemps que la moitié du temps déjà joué : les positions encore à entendre gardaient l'ancien tempo | `engine_clip_tempo.rs`, `compensation_clock.rs` |
| Souffle après la lecture (signalé sous Linux) : un Echo usé réinjectait son propre souffle à -50 dB, au-dessus du seuil qui l'arrête, et ne se reposait jamais | `echo.rs` |
| Le preset « Harmony +12 » du Pitch Shifter réglait un Mix que l'appareil n'a pas : renommé « Smooth Octave », ce qu'il fait | `domains/device_presets.rs` |
| Annuler pendant le rendu d'un étirement laissait le clip en attente ; une sauvegarde pendant ce rendu écrivait un pourcentage sans la longueur | `audio_clip_inspector.rs`, `app/update_project.rs` |
| Re-Pitch appliquait la transposition : elle est mise de côté, comme dans Live | `stretch_modes.rs`, `app/views_audio_clip.rs` |
| La carte MIDI Effects ne se repliait pas ; un instrument remplacé restait replié | `app/views_devices.rs`, `app/actions.rs` |

Ajouts : Vocoder, Cabinet, Vinyl ; Velocity et Humanize dans les effets MIDI ;
onglet Visual Mix sous le mixeur ; molette sur le BPM ; noms tournés des cartes
repliées ; environ 200 presets ; MP3 V0 et V2. Chaque défaut a son test.

### 01/12/2026 : notes coincées dans un plugin (échec de la CI)

| Effet corrigé | Où |
|---|---|
| La file de notes d'un plugin CLAP ou VST3, une fois pleine, jetait aussi les relâchements : des notes restaient tenues. La CI l'a montré (`notes_reach_the_plugin_and_its_notes_come_back`) quand le processus isolé vidait l'anneau avant le bloc ; reproduit ici par un test | `foniq-core/src/note_output.rs`, `queue_note` |

### 01/12/2026 : hauteur des voies d'automation

| Effet corrigé | Où |
|---|---|
| La hauteur d'une voie ne se réglait que par une bande de 6 px au bas de la courbe : le bas de son en-tête se tire aussi, comme pour une piste | `app/views_automation.rs`, `domains/automation.rs` |

### 01/12/2026 : limites de l'écran d'accueil

| Effet corrigé | Où |
|---|---|
| « New Project » créait le projet vide sans proposer les modèles : le menu ouvre l'écran d'accueil | `app/views_file_menu.rs` |
| Un modèle ne se nommait que dans la fenêtre d'enregistrement et se renommait dans l'explorateur de fichiers : nom et renommage dans l'application | `app/welcome.rs` |
| Ni modèle au démarrage ni aperçu : « Set default » et aperçu au survol | `domains/welcome.rs` |
| Les raccourcis agissaient derrière l'écran d'accueil et About, flèches du piano roll comprises | `app/keyboard.rs`, `app/views_detail.rs` |
| Pendant l'ajout : un modèle par défaut encore en chargement pouvait remplacer le projet choisi entre-temps | `app/update_project.rs` |
| Pendant l'ajout : fermer l'écran pendant un renommage aurait laissé le clavier bloqué | `domains/welcome.rs` |
| Pendant l'ajout : l'aperçu ne comptait que les scènes nommées | `domains/welcome.rs` |

### 01/12/2026 : écran d'accueil (priorité 34)

| Effet corrigé | Où |
|---|---|
| Pendant l'ajout : un modèle enregistré sous le nom d'un modèle existant, depuis un autre dossier, l'aurait remplacé sans le demander | `app/welcome.rs` |
| Pendant l'ajout : partir d'un modèle aurait laissé enfoncées les touches tenues sur le projet quitté | `app/welcome.rs` |

### 01/12/2026 : démo « Northern Signal »

Ajout sans bug corrigé. La revue de la nouvelle démo (notes dans la tonalité,
clips sans chevauchement, chaque piste audible) n'a rien trouvé à corriger dans
l'application.

### 01/12/2026 : revue, dépôt renommé et démos assombries

| Effet corrigé | Où |
|---|---|
| Changer de tempo pendant la lecture pouvait sauter un instant d'un clip, et donc un relâchement de note | `engine_clip_tempo.rs`, `moved_playhead` |
| La signature d'une scène encore en attente restait appliquée après le lancement d'une scène sans signature | `app/clip_launcher.rs` |
| Valider sans le changer un nom de scène contenant « 174 BPM » remettait un tempo retiré depuis | `domains/perform/clip_launcher.rs` |
| Un nom comme « Verse 1/2 » réglait une signature 1/2 | `domains/perform/scenes.rs` |
| Après le repli d'un groupe, la grille de Perform pouvait n'afficher aucune piste | `state/project_tracks.rs`, `app/keyboard.rs` |
| Tempo changé par les flèches ou Tap : le projet n'était pas marqué modifié et Annuler ne le rendait pas | `app/update.rs` |
| Liens vers l'ancien dépôt (application, vérification des mises à jour, site, paquets) : ils pointent vers `ant25fr/Foniq` ; identifiant macOS `io.github.ant25fr.foniq` | `about.rs`, `update_check.rs`, `site/index.html`, `Info.plist` |

Les cinq premiers défauts et celui du tempo non marqué ont chacun un test qui
échouait avant la correction. Le tempo d'une scène marque le projet modifié sans
créer d'étape d'Annuler.

Relu : `engine_clip_tempo.rs`, `engine_clip_batch.rs`, les scènes, les colonnes
de groupes et le routage des changements de tempo.

### 01/12/2026 : tempo et signature en lecture, groupes et sends dans Perform

| Effet corrigé | Où |
|---|---|
| Le tempo ne pouvait pas changer pendant la lecture de clips ; il le peut, positions musicales conservées, et une scène l'apporte à sa limite de lancement | `engine_clip_tempo.rs`, `app/clip_launcher.rs` |
| Un clip audio warpé du lanceur ne suivait aucun changement de tempo, même à l'arrêt | `app/media_import.rs`, `follow_tempo_change` |
| Perform sans groupes, sans choix pré/post-fader, sends limités à six | `app/views_session.rs` |
| Scènes sans signature, ni déplacement, insertion, duplication ou suppression | `domains/perform/scenes.rs` |
| Petite fenêtre : deux ou trois rangées de clips ; au moins six à 1280 × 760 | `app/views_session.rs`, `app/views_detail.rs` |

### 01/12/2026 : retours et scènes dans Perform, découpe logicielle, démos jump-up

| Effet corrigé | Où |
|---|---|
| En affichage logiciel, les formes d'un canvas placé dans une zone découpée loin du coin de la fenêtre n'étaient pas dessinées | `third_party/iced_tiny_skia` (VENDORED.md) ; `app/software_canvas_tests.rs` échouait avant |
| « Delete Track » au clic droit sur une piste de retour ne faisait rien, dans Mix comme ailleurs ; l'entrée est « Delete Return » et supprime le retour | `app/views_overlays.rs` |
| Pendant l'ajout : le contenu dessiné d'un clip barrait son nom | `widgets/clip_slot.rs` |

Ajouts : scènes nommées, colorées et avec tempo, rangées qui suivent le
contenu ; sends et pistes de retour dans Perform ; hauteur du mini-mixeur
réglable et gardée, comme son masquage ; démos `demo-jumpup.foniq` (Arrange) et
`demo-perform.foniq` (Clips et scènes).

### 01/12/2026 : vue Clips de Perform comme une vue Session

| Effet corrigé | Où |
|---|---|
| « Convert Drums / Melody to MIDI » manquait au menu d'un clip audio d'Arrange : il n'était que dans l'éditeur de forme d'onde | `app/views_overlays.rs` |
| Cases de clip trop hautes et colonnes étirées sur toute la largeur | `widgets/clip_slot.rs`, `app/views_clip_launcher.rs` |

Ajouts : cases d'une ligne à la couleur du clip, colonne des scènes avec
« Stop all », rangée d'arrêt par piste, mini-mixeur (panoramique, fader,
activateur, Solo, armement) sous chaque colonne, titres de piste colorés qui
sélectionnent et ouvrent le menu. Les réglages de lancement d'une piste passent
dans la barre, pour la piste sélectionnée.

### 01/12/2026 : Perform en Clips, priorités 29 et 39, aide au survol

| Effet corrigé | Où |
|---|---|
| Annuler ou rétablir un ordre ou un groupement de pistes rechargeait toutes les pistes et les plugins | `state/same_channels.rs`, `app/project_replay.rs` |
| Au-delà de deux fois sa longueur, un son étiré n'était jamais rendu deux fois pareil | `third_party/signalsmith-stretch`, graine fixe |
| Perform pouvait jouer pendant une prise MIDI d'Arrange | `app/clip_launcher.rs`, `app/update.rs` |
| Pendant l'ajout : un point en haut d'une voie était masqué par la barre d'un clip d'automation | `widgets/automation_lane_clips.rs` |

Ajouts : Perform ne propose plus que les Clips ; clips d'automation ;
« Convert Drums / Melody to MIDI » sur un clip audio ; aide au survol des voies,
règles, éditeurs, navigateur, cases de clip et en-têtes d'appareils.

### 01/12/2026 : priorités 48 à 50

Ajouts : décompte avant les prises d'Arrange (moteur, entrée audio, MIDI) et
cartes d'instrument et d'effet repliables. Le clavier d'ordinateur (48) existait
déjà. Défauts trouvés par les tests pendant l'ajout et corrigés avant la fin :
deux glissers rapprochés repliaient la carte, et une touche lâchée pendant le
décompte sur une boucle passait pour la fin d'un tour précédent.

### 01/12/2026 : limites levées, vérifications Windows et fin du ménage

| Effet corrigé | Où |
|---|---|
| Ctrl+T avec une piste d'un groupe replié créait la nouvelle piste dans ce groupe, invisible : elle arrive après le groupe | `app/keyboard.rs`, `after_selected_track` |
| Après un changement de tempo, les prises warpées changeaient de place sans que leur son soit recalculé, et « Re-warp all » les ignorait | `app/media_import.rs`, `domains/arrangement/warp_ops.rs` |
| Une poignée d'étirement reprise avant la fin du calcul donnait un pourcentage décalé | `UiClip::shown_stretch` |
| Les WAV exportés ne portaient ni titre ni artiste | `export_tags.rs`, `tag_wav` |
| Un clip inversé et bouclé montrait à l'endroit l'amorce qui précède sa boucle | `widgets/audio_clip_detail.rs` |

Ménage : les dossiers `crates/vibez-*` et les anciennes démos, icônes et
fichiers d'empaquetage, non suivis par git, sont supprimés (chacun existait dans
l'historique). Restent volontairement la lecture des projets `.vibez`, la reprise
des anciens réglages et le retrait d'une ancienne installation.

### 30/11/2026 : glisser des effets, limites et contrôles à l'écran

Ajouts : une carte d'effet se déplace par son en-tête, un appareil d'Effect Rack
par son nom ; Échap annule un glisser ; les raccourcis d'ajout de piste insèrent
sous la piste sélectionnée.

| Effet | Où |
|---|---|
| Changer la piste armée ne marquait pas le projet à enregistrer | `app/midi_recording.rs` |
| Dans un rack, un Mix à fond se lisait « 1.00 % » | `widgets/rack_device.rs` |
| Le menu Edit affichait des raccourcis fixes, même après réassignation, et aucun pour Duplicate | `app/views_overlays.rs` |
| Settings > Shortcuts répétait deux fois le mode d'emploi | `app/views_settings.rs` |

### 30/11/2026 : place des nouvelles pistes et glisser des en-têtes

Ajouts : un clic droit sur la ligne d'une piste insère la nouvelle piste juste
dessous, dans son groupe ; un en-tête glissé se place entre les lignes, une barre
montrant l'endroit. Vérifiés à la souris sur un affichage séparé.

| Effet | Où |
|---|---|
| Glisser un en-tête ne changeait jamais l'ordre des pistes : il ne faisait qu'entrer dans un groupe ou en sortir | `app/header_drag.rs` |
| Un glisser pris par le nom de la piste ne faisait rien | `app/channel_name_press.rs` |
| Après l'ajout d'une piste ou d'un retour, l'ancienne sélection restait surlignée et recevait les gestes de groupe | `domains/arrangement/project_tracks.rs` |

### 30/11/2026 : seconde démo Drum and Bass

Ajout, sans bug corrigé : `assets/demo-liquid.foniq` (« Skyline Drift », 174 BPM,
la mineur), livrée avec les paquets. Générateur `make_liquid_demo.rs`, outils
communs avec l'autre démo dans `examples/demo_kit/`. Ses pistes sont toutes
audibles et elle s'ouvre comme un projet neuf (`demo_project_tests`). Rendu de
8 mesures du premier drop : crête -1,0 dB, RMS -10,6 dB (autre démo : -10,8 dB).
Non écoutée.

### 30/11/2026 : plantage à l'étirement d'un son court

| Effet corrigé | Où |
|---|---|
| Transposer, étirer ou quantifier un son de quelques dizaines de millisecondes pouvait fermer l'application (violation d'accès) ou rendre du bruit : la bibliothèque lisait après la fin du son, qui est désormais suivi d'un silence lisible | `foniq-dsp/src/time_stretch.rs`, `run_signalsmith` |

Trouvé par le test aléatoire d'enregistrement et réouverture, dont le cas est
gardé dans `proptest-regressions`. La séquence, répétée, plantait avant la
correction ; 180 répétitions après passent. 4040 tests réussis.

### 30/11/2026 : les projets passent à `.foniq`

| Effet corrigé | Où |
|---|---|
| `.fon`, choisi le même jour, est l'extension des anciennes polices de Windows : les projets s'enregistrent en `.foniq` et les démos sont renommées. Les `.fon` déjà enregistrés s'ouvrent et se réenregistrent sous leur nom | `foniq-project/src/extension.rs`, `assets/` |

### 30/11/2026 : MIDI, limites levées et fin du renommage dans les textes

| Effet corrigé | Où |
|---|---|
| Une pédale enfoncée pendant qu'on lançait MIDI learn, ou qu'on la réassignait, tenait les notes sans fin | `app/midi_input.rs` |
| Débrancher un clavier, ou son bouton « all notes off », laissait la saisie pas à pas attendre le relâchement | `app/midi_input.rs`, `release_midi_port` |
| Une automation de tempo pouvait être ajoutée pendant une prise MIDI, faussant ses positions | `app/update.rs` |
| Un bouton de contrôleur appuyé et relâché entre deux rafraîchissements perdait son appui | `app/midi_input.rs` |
| L'aide au survol restait affichée après un changement d'écran ou d'onglet | `app/update.rs` |

| Limite levée | Où |
|---|---|
| Molette de modulation et aftertouch de canal : vibrato des instruments intégrés | `pitch_bend.rs`, `hardware_keys.rs` |
| Clavier d'ordinateur comme clavier MIDI d'Arrange | `domains/computer_keyboard.rs` |
| Choix entre remplacement et overdub ; la prise se dessine pendant l'enregistrement | `domains/midi_recording.rs`, `app/views_arrangement.rs` |
| Décalage d'enregistrement réglable ; piste MIDI armée enregistrée dans le projet | `ui_settings.rs`, `foniq-project` |

Restent sous l'ancien nom, volontairement : la lecture des `.vibez` et de leur
dossier de réglages, le remplacement des anciennes installations, l'historique
et la mention de la vidéo. Le dépôt GitHub s'appelle toujours « Vybe ».

La CI de `d5bbb836` a réussi les tests sous Linux, Windows et macOS (une tâche
de vérification macOS annulée faute d'exécuteur).

### 30/11/2026 : ouverture de projet, kits, intégration continue et distribution

| Effet corrigé | Où |
|---|---|
| Une modification faite pendant le chargement d'un projet était remplacée : la question est reposée ; un chargement quitté pour un nouveau projet est abandonné | `app/update_project.rs`, `may_take_loaded_project` |
| La carte de la batterie prenait le nom d'un kit avant son enregistrement, même refusé ou en échec | `app/drum_kits.rs`, `finish_drum_kit_save` |
| Un plantage sur l'exécuteur Windows ne laissait rien à lire : une trace et les programmes de test sont joints | `.github/workflows/ci.yml` |
| Le README annonçait un seul port MIDI et omettait des instruments et des effets | `README.md` |
| Le site nommait `assets/demo.vibez` et présentait la vidéo comme celle de FONIQ | `site/index.html` |

L'entrée sur la publication du site en échec sur 11763733 est close : des
versions ont été publiées depuis, et l'échec actuel a la cause notée plus haut.
2196 tests dans `foniq-ui` et Clippy réussissent. Pas de compilation complète ni
de release.

### 30/11/2026 : quantification, exports, pistes et tempo

| Effet corrigé | Où |
|---|---|
| Un clip supprimé ou modifié pendant sa quantification audio réapparaissait ou était remplacé : le résultat est abandonné, sans étape d'annulation | `app/media_import.rs`, `quantize_applies` |
| La quantification perdait fondus, couleur, boucle et inversion, abandonnait le son avant la première attaque et pouvait lire au-delà du clip : elle part de ce que le clip joue | `played_audio.rs`, `app/audio_tasks.rs`, `media_ops.rs` |
| « Re-warp all » ignorait les Sections et le lanceur, et créait une étape d'annulation par clip | `app/media_import.rs` |
| DAWproject : warp, étirement, transposition, gain, fondus et inversion étaient perdus ou faux | `app/daw_export.rs`, `dawproject.rs` |
| DAWproject : marqueur de départ des clips de notes (écrit et relu) ; durée, fréquence et canaux des FLAC et MP3 | `dawproject.rs` |
| MIDI : automation du tempo et signatures écrites | `midi_file.rs`, `write_timed` |
| Les liaisons MIDI d'une piste ou d'un retour supprimé partent avec lui (Annuler les rend) | `domains/arrangement/project_tracks.rs` |
| Un tempo hors limites lu dans un projet est borné pour l'interface comme pour le moteur | `app/project_io.rs` |
| Les tests de l'interface lisaient et réécrivaient le vrai `plugins.json` | `state/mod.rs`, `ui_settings.rs`, `plugin_settings_path` |

Non confirmé : l'aperçu d'étirement d'un clip inversé. À la relecture, la forme
d'onde étirée avant d'être retournée donne bien ce que le clip inversé étiré
jouera, les bornes retournées grandissant dans le même rapport ; entrée retirée
sans correction ni essai à l'écran.

Tests ciblés réussis (2192 dans `foniq-ui`, ceux de `foniq-core` et
`foniq-project`), Clippy aussi. Pas de compilation complète ni de release.

### 30/11/2026 : pertes de travail et de réglages

| Effet corrigé | Où |
|---|---|
| Ouvrir un projet ou en créer un nouveau abandonnait les modifications sans rien demander : la même question qu'à la fermeture est posée, et Save mène ensuite au projet choisi | `app/update_project.rs`, `app/views_close_confirm.rs` |
| Une valeur illisible dans `ui.json` remettait tout à zéro : les autres sont gardées, l'ancien fichier est copié en `ui.json.rejected` et la barre d'état le dit | `ui_settings.rs`, `load_reporting` |
| Un raccourci d'une action inconnue rendait le fichier illisible : il est seul ignoré (par les versions à partir de celle-ci) | `shortcuts.rs`, `known_overrides` |
| Un `plugins.json` illisible est copié en `plugins.json.rejected` avant d'être remplacé | `foniq-plugin-host/src/settings.rs` |
| Réglages, plugins, thèmes, kits et projets JSON sont écrits à côté puis renommés : une coupure laisse l'ancien fichier entier | `foniq-core/src/saved_file.rs` |
| Un échec d'enregistrement de `plugins.json` est affiché | `app/plugins.rs`, `save_plugin_settings` |
| Enregistrer un kit sur des fichiers existants demande confirmation | `app/drum_kits.rs` |

Tests de non-régression ajoutés ; la boîte de confirmation des kits n'a que le
compte des fichiers sous test. 2178 tests dans `foniq-ui`, ceux de
`foniq-project` et d'écriture des fichiers réussissent, Clippy aussi. Pas de
compilation complète ni de release.

### 30/11/2026 : copie de clips réglable et trois défauts

| Changement ou effet | Où |
|---|---|
| Les deux gestes de copie d'un clip se réassignent dans Settings > Shortcuts (Ctrl ou Alt avec le bouton gauche ou droit) | `shortcuts.rs`, `app/views_settings_shortcuts.rs` |
| Donner à une action le raccourci par défaut d'une autre ne marchait pas si l'autre venait avant dans la liste : elle le perd désormais, jusqu'à Reset | `shortcuts.rs`, `set_binding` |
| Le modèle Texture plantait sur un son d'un seul échantillon | `stretch_modes.rs`, `texture` |
| Appuyer sur un second bouton pendant le glissement d'un clip le remplaçait : les clips déplacés n'étaient jamais posés | `widgets/timeline/clips.rs` |

Les trois défauts ont leur test. 2168 tests dans `foniq-ui` et ceux des modèles
d'étirement réussissent, Clippy aussi (hors `foniq-plugin-host --all-targets`,
non couvert par l'intégration continue). Pas de compilation complète ni de
release.

### 30/11/2026 : étirement à la souris, modèles et copie de clips

| Changement | Où |
|---|---|
| Poignée dans le coin inférieur droit d'un clip audio d'Arrange et des Sections : aperçu pendant le geste, une seule étape d'annulation, Échap abandonne | `widgets/timeline/stretch_handle.rs` |
| Bouton « TIMESTRETCH » et liste des modèles dans le clip ; repère à glisser sur la forme d'onde | `app/views_audio_clip.rs`, `widgets/audio_stretch_marker.rs` |
| Six modèles d'étirement, enregistrés avec le clip ; Complex, celui d'avant, reste le défaut | `foniq-core/src/clip_stretch.rs`, `foniq-dsp/src/stretch_modes.rs` |
| Copie d'un clip : Ctrl + clic droit (glisser pour placer, simple clic pour dupliquer à la suite) ou Ctrl + glisser à gauche, comme pour les notes | `widgets/timeline/clips/copy_drag.rs` |

Clippy (les deux commandes de l'intégration continue pour `foniq-ui` et ses
dépendances) et les tests ciblés passent : 2161 dans `foniq-ui`. À la demande,
aucune compilation complète ni tous les tests en fin de session.

### 30/11/2026 : les tests écrivaient dans les vrais réglages

| Effet | Où |
|---|---|
| Lancer les tests réécrivait `ui.json` (des fichiers temporaires se retrouvaient dans les fichiers récents du navigateur) : les tests de l'interface gardent leurs réglages et thèmes dans un dossier temporaire | `ui_settings.rs`, `themes.rs` |

Les entrées déjà écrites dans ton `ui.json` y restent. La liste des plugins
(`plugins.json`) est lue par les tests mais n'a pas été modifiée par ceux de ce
jour.

### 30/11/2026 : charge d'un plugin isolé sous Windows (Kickstart 2)

| Effet | Où |
|---|---|
| Le thread audio et le processus isolé s'attendaient en interrogeant la mémoire par siestes ; ils utilisent désormais un évènement nommé, avec un minuteur haute résolution pour la limite | `bridge/wait_windows.rs`, `bridge/shm.rs` |

Mesuré avec Kickstart 2, tampon de 512 à 48 kHz, 16 cœurs : dans le processus,
0,6 à 0,8 % du temps réel. Isolé, attente du thread audio de 11 % (1,18 ms par
bloc) à 1,6 % (0,17 ms) ; processus isolé de 3,4 à 6 % d'un cœur à environ
1 à 3,4 %. Le coût du plugin lui-même n'était pas en cause. Mesures faites avec
une sonde temporaire, pas dans l'application.

### 30/11/2026 : timestretch des clips audio

| Changement | Où |
|---|---|
| « STRETCH % » dans l'inspecteur du clip : la durée change sans la hauteur, par-dessus le warp et la transposition ; enregistré dans le projet ; un clip allongé recouvre ce qu'il atteint | `clip_stretch.rs`, `warp.rs`, `audio_clip_inspector.rs` |

Corrigés avant livraison, avec leurs tests : une transposition faite pendant le
rendu perdait l'étirement, et un clip bouclé étiré perdait ses répétitions. Un
clip d'une piste gelée refuse l'étirement.

### 30/11/2026 : projets `.fon` et nom foniq (première étape)

| Changement | Où |
|---|---|
| Les projets s'enregistrent en `.fon` ; `.vzp`, `.vibez` et `.json` s'ouvrent toujours, et un `.vzp` ouvert se réenregistre sous son nom. Démos en `demo.fon` et `demo-dnb.fon` | `foniq-project/src/extension.rs`, `assets/` |
| Crates, dossiers, paquet racine, variables d'environnement, noms internes et documentation passent de `vibez` à `foniq` ; les réglages et thèmes sont copiés une fois vers le dossier `foniq` | `crates/foniq-*`, `app_folder.rs` |

Restent volontairement sous l'ancien nom : la lecture de `.vibez`, le
remplacement du paquet Debian `vibez`, le retrait des anciens fichiers par
l'installateur Windows, ce fichier et le mémo (historique). Les extensions
`.vzp`, `.vzpreset` et `.vzt` restent lues ou écrites comme avant.

Clippy 1.100 : deux signalements corrigés (une conversion inutile dans
`bridge/helper.rs`, sous Windows seulement ; la taille de `ClipboardClip`,
acceptée avec une explication).

### 30/11/2026 : exécutables et paquets au nom de FONIQ (0.9.0)

| Changement | Où |
|---|---|
| `foniq`, `foniq-plugin-scan`, `foniq-plugin-bridge` ; paquets et fichiers publiés `foniq-*` ; `FONIQ.app` ; icônes `assets/icon/foniq*` (l'icône vectorielle est `foniq-icon.svg`, pour ne pas se confondre avec `FONIQ.svg`) | `Cargo.toml`, `release.yml`, `packaging/` |
| Le site lie les nouveaux fichiers, et sa publication les exige | `site/index.html`, `pages.yml` |

Exécutables Windows construits sur ce poste (icône et ressources vérifiées),
3960 tests réussis. Les paquets sont construits par GitHub.

### 30/11/2026 : le site passe à FONIQ

| Changement | Où |
|---|---|
| Nom, mot-symbole dans l'en-tête et le titre, métadonnées de partage et icône d'onglet ; les noms de fichiers téléchargés, les commandes et les chemins sont inchangés | `site/index.html`, `site/favicon.svg` |

Les quatre grandes captures sont refaites avec FONIQ sous Windows (1400 × 963,
interface à 80 %), à partir de deux projets temporaires tirés de la démo Drum
and Bass : les Sections et les clips n'y sont pas ceux des anciennes captures et
la piste audio « Percs » n'y figure plus. Les captures en gros plan, qui ne
montrent pas le nom, sont inchangées et la montrent encore.

Page vue en local, en largeur de bureau et de téléphone. Pas publiée.

### 30/11/2026 : dossiers de scan des plugins

| Effet | Où |
|---|---|
| Sous Windows, un VST3 livré en un seul fichier `.vst3` n'était ni trouvé ni chargeable (test avec le plugin d'essai du dépôt) | `vibez-plugin-host/src/scanner.rs`, `vst3_host/scanner.rs` |
| Ajouter ou retirer un dossier, ou changer les dossiers du système, relance le scan ; un changement pendant un scan en déclenche un second | `app/plugins.rs`, `app/update_services.rs` |
| Avant livraison : une coordonnée du Q affiné ressemblait à π et aurait fait échouer Clippy | `widgets/foniq_shapes.rs` |

Les dossiers supplémentaires existaient déjà dans Settings > Plugins. Non essayé
dans l'application ni avec un VST3 du commerce.

### 30/11/2026 : le Q de FONIQ sur la quantification d'enregistrement

| Changement | Où |
|---|---|
| Le bouton de quantification montre le Q du logo ; un test vérifie qu'il reçoit toujours le clic | `app/views_transport.rs`, `widgets/foniq_logo.rs` |

Le tracé du bouton est ensuite affiné d'environ 20 % (`Q_THIN_RING`,
`Q_THIN_TAIL`) ; le logo et l'icône gardent le tracé d'origine.

Vu à l'écran sous Windows, éteint et derrière la fenêtre de nouveau projet ;
l'état activé et le survol n'ont pas été vus.

### 30/11/2026 : l'application devient FONIQ

| Changement | Où |
|---|---|
| Nouvelle icône (Q à queue ambre sur le disque), mot-symbole dans la barre de contrôle, fenêtre About et noms affichés | `assets/icon/`, `widgets/foniq_logo.rs`, `widgets/about_banner.rs` |
| La barre passe sur deux rangées sous 1730 px au lieu de 1700 : le logo plus large rognait la charge CPU (trouvé par un test) | `views_control_bar.rs` |

Vu à l'écran sous Windows : barre de titre, logo, barre sur une rangée et nom en
bas de fenêtre ; la bannière About dans un aperçu à part.

### 30/11/2026 : échec de la CI sur GitHub

| Effet | Où |
|---|---|
| `Test (windows-latest)` ne compilait plus : deux tests propres à Windows envoyaient la requête `Reset`, passée en mémoire partagée | `bridge/child.rs` |
| Avertissements de compilation : champ `repository` inutilisé, import et `mut` inutiles sous Windows, dépendances Unix déclarées pour tous les systèmes, durée de vie dans la copie de `cpal` | `Cargo.toml`, `vibez-plugin-host`, `third_party/cpal-alsa` |
| Sous macOS, deux tests du zoom à la molette tenaient Ctrl alors que le raccourci y est Cmd : l'application était correcte, les tests tiennent maintenant le modificateur du système | `minimap_tests.rs`, `wheel_zoom_view_tests.rs` |

Testée sous Windows (3955 réussis, 4 ignorés) ; pas encore vue verte sur GitHub.

### 29/11/2026 : instruments, effets et captures du site

| Effet | Où |
|---|---|
| Le site ne présentait ni les instruments ni les effets intégrés : nouvelle section avec les sept instruments, six cartes d'effets et la liste des 28 | `site/index.html` |
| Les captures dataient d'une ancienne version : toutes refaites sur la 0.8.1 à partir de la démo Drum and Bass, image de partage comprise, avec leurs légendes | `site/images/` |
| Le texte « vibez is in alpha » annonçait un seul port MIDI et aucun mapping | `site/index.html` |

Page vue en local, en 1280 px et au format téléphone. Pas encore publiée.

### 29/11/2026 : barre de contrôle et police de la machine

| Effet | Où |
|---|---|
| La largeur de la barre de contrôle suivait la police « sans serif » de la machine : avec une police plus large, à 1700 px, l'indicateur CPU était rogné et un test échouait sur GitHub. Tous les textes de la barre prennent les polices embarquées ; le test se rejoue avec une police bien plus large | `views_control_bar.rs`, `segment_group.rs`, `views_transport.rs`, `views_control_status.rs`, `view_harness.rs` |

### 29/11/2026 : téléchargements macOS sur le site

| Effet | Où |
|---|---|
| Le site ne proposait pas les images macOS : liens Apple silicon et Intel, tailles de tous les paquets remises à jour, publication refusée s'il en manque une. Liens de la v0.8.1 vérifiés ; en ligne au prochain envoi | `site/index.html`, `pages.yml` |

### 29/11/2026 : quantization à l'enregistrement et retouches

Vu sur un affichage séparé : bouton d'armement, Q, aide au survol, onglet MIDI
et glisser-déposer sur le rack.

| Effet | Où |
|---|---|
| Quantization des prises MIDI : bouton Q et grille, réglage conservé | `domains/midi_recording.rs`, `views_transport.rs` |
| Le sélecteur « MIDI From » d'une piste était tronqué à côté du bouton d'armement | `widgets/track_header.rs` |
| Le glissement d'un appareil affichait « WARP » à côté de son nom, et l'aide au survol masquait son message | `state/browser_state.rs`, `views_shell.rs` |

### 29/11/2026 : enregistrement MIDI, rack, réglages MIDI et aide

Tests des parties modifiées réussis et Clippy propre ; la suite complète et la
compilation de fin de session n'ont pas été lancées, à la demande.

| Effet | Où |
|---|---|
| Aucun enregistrement en direct sur une piste MIDI : bouton d'armement, notes placées par le moteur, clip en une étape d'annulation | `app/midi_recording.rs`, `StampMidiInput` |
| La pédale de sustain était ignorée | `hardware_keys.rs` |
| Les boutons « tout couper » (CC 120 et 123) étaient ignorés | `hardware_keys.rs` |
| Un clavier débranché puis rebranché restait muet jusqu'au redémarrage ; ses notes tenues restaient bloquées | `app/midi_ports.rs` |
| Au premier lancement, l'entrée choisie pouvait être « Midi Through », qui ne joue rien | `app/midi_ports.rs` |
| Les ports MIDI n'étaient listés qu'après « Rescan » | `app/update_services.rs` |
| Les réglages MIDI ont leur section, hors de l'audio | `views_settings_midi.rs` |
| Un appareil du navigateur se glisse sur le rack d'une piste | `app/rack_drop.rs` |
| La charge CPU affichée est moyennée et change deux fois par seconde | `state/cpu_load.rs` |
| Aide au survol en bas à gauche, comme l'Info View de Live | `widgets/help.rs` |

### 29/11/2026 : Duck, vu-mètre, démos et limites levées

| Effet | Où |
|---|---|
| La carte Duck dessine l'entrée le long du cycle ou du coup, avant et après atténuation | `duck.rs`, `duck_display.rs` |
| Le vu-mètre de sortie changeait de couleur en entier et ne gardait aucune crête : zones vertes, jaunes et rouges, crête tenue 1,5 s, valeur au survol | `vu_meter.rs`, `level_meter.rs` |
| La sauvegarde automatique réécrivait les démos livrées : elles s'ouvrent comme de nouveaux projets | `vibez-project`, `project_io.rs` |
| Débit MP3 au choix, titre et artiste en MP3 et FLAC, accents compris ; FLAC ne propose plus le flottant | `export_encode.rs`, `export_tags.rs` |
| Crête vraie et plage de loudness (LRA) ; réglage « Restart loudness on play » | `loudness.rs`, `true_peak.rs` |
| Maximizer : Density écoute 5 ms à l'avance ; les canaux au-delà de deux sortaient sans retard ni limite | `maximizer.rs` |
| Repos VST3 : pas pour un générateur ni un éditeur ouvert ; instruments au repos à l'arrêt sans note tenue ; dithering coupé à l'arrêt | `vst3_host/`, `bitcrush.rs` |
| Pont : option d'un tampon de plus, compensé | `bridge/pipeline.rs` |

### 29/11/2026 : derniers repos, hauteur des appareils et intégration continue

| Effet | Où |
|---|---|
| Filter, Microshift, Pitch Shifter, Bitcrush et Duck calculaient le silence : ils se reposent, oscillateurs, grains et horloges restant à l'heure | `vibez-dsp`, `quiet.rs` |
| Les effets VST3 calculaient le silence : ils se reposent | `vst3_host/sleep.rs` |
| Le souffle de l'Echo gardait la chaîne du master éveillée à l'arrêt | `echo.rs` |
| La position des têtes de Microshift dérivait avec la durée (précision simple) | `microshift.rs` |
| À 320 px, les graphes de Wavetable étaient déformés : le panneau des appareils passe à 440 px, moins quand la fenêtre est basse | `shell_layout.rs` |
| Intégration continue : Clippy 1.100 refusait `chunks_exact` à taille constante | `vibez-dsp`, `vibez-engine`, interface, exports |
| Intégration continue : avec cargo 1.100, les tests du pont ne trouvaient plus son programme d'aide (8 échecs) | `tests/support/helper.rs` |

### 29/11/2026 : appareils à taille fixe, piano roll, exports, pont et repos

| Effet | Où |
|---|---|
| Le panneau des appareils s'étirait avec la fenêtre : il a une hauteur fixe de 320 px dans toutes les vues, comme celui de Bitwig | `shell_layout.rs`, `views_detail.rs` |
| La probabilité sonnait autrement à l'export : chaque passage tire le même résultat à l'écoute, au rendu, en MIDI et en DAWproject | `note_play.rs`, `sounds` |
| DAWproject ignorait les repères, l'automation du tempo et les changements de signature | `dawproject.rs` |
| Le dithering des exports se choisit : Off, Triangular, Shaped | `export_encode.rs`, menu File |
| Un saut vers un repère pendant la lecture attend la mesure (ou le temps), au réglage « Cue marker jumps » ; raccourcis par défaut Ctrl+Alt+M, Alt+Maj+flèches | `engine_tempo.rs`, `cue_markers.rs` |
| Voies Chance et Repeats sous le piano roll, tirées à la souris | `velocity_lane.rs` |
| Couper une note à répétitions garde la longueur des répétitions | `fragment_geometry.rs` |
| Un clip peut sortir de la tonalité du projet (« No scale », gamme chromatique) | `scale.rs`, `views_detail.rs` |
| Saisie pas à pas au clavier d'ordinateur (positions A à ;, Z X octave, C V vélocité) | `app/step_input.rs` |
| Pont : paramètres bougés par le plugin relus, 32 canaux et 64 entrées, temps réel demandé à rtkit, plugin trop lent signalé sur sa carte | `bridge/`, `device_chrome.rs` |
| Erreurs X sans gestionnaire de fenêtres : plus observées avec Odin2 CLAP et VST3 depuis l'attente de la fenêtre | essai sous Xephyr |
| Neuf effets de plus et les plugins CLAP endormis ne calculent plus le silence | `quiet.rs`, `clap_host/instance.rs` |

### 29/11/2026 : distribution, limites de la sortie audio et repos des effets

| Effet | Où |
|---|---|
| Les deux compilations macOS échouaient : trois erreurs dans la fenêtre du pont (fonction AppKit non activée, trait non importé) | `bridge/helper.rs`, `vibez-plugin-host/Cargo.toml` |
| Un échec macOS empêchait la mise à jour du site : il se publie si les téléchargements Linux et Windows existent, vérifiés un à un, aussi depuis `dev` | `.github/workflows/pages.yml` |
| L'identifiant macOS devient `io.github.ant25fr.vybe` (aucune image publiée ne portait l'ancien ici) | `Info.plist` |
| La reprise ignorait les courbes d'une section ou d'un clip en file ou tout juste envoyé | `app/automation_takeover.rs` |
| Les coupures n'étaient comptées qu'avec une taille de tampon choisie, par une estimation : chaque coupure signalée par ALSA est comptée | `third_party/cpal-alsa`, `ALSA_OUTPUT_UNDERRUNS` |
| Une coupure signalée par `poll` pouvait être prise pour une panne de la sortie : le flux est relancé | `third_party/cpal-alsa` |
| La sortie retenait toujours deux tampons : « Output periods » (1 à 3) se règle dans les réglages audio | `stream_config.rs`, `views_settings_audio.rs` |
| Réverbération, delay, écho, Phaser, Chorus, Flanger et Auto Pan se reposent après un silence | `vibez-dsp`, `quiet.rs` |
| La démo Drum and Bass réenregistrée est revenue à sa version d'origine | `assets/demo-dnb.vibez` |

### 29/11/2026 : liens, molette, surveillance des dossiers et éditeurs

| Effet | Où |
|---|---|
| README, site, installateur Windows, `Cargo.toml` et hôte CLAP renvoyaient au dépôt d'origine : ils pointent vers `ant25fr/Foniq`, dont la v0.8.0 est publiée (liens vérifiés) | `README.md`, `site/index.html`, `vibez.iss`, `host_impl.rs` |
| Quand le système n'a plus d'instance inotify à donner, les dossiers du navigateur n'étaient plus surveillés et le test associé échouait : ils sont alors relus toutes les 10 s | `app/local_watcher.rs`, `open_watcher` |
| La molette vers le bas reculait dans le morceau (règle, aperçu, Maj sur les voies, éditeur de clip audio) : elle avance, comme dans Live | `widgets/timeline/`, `group_lane.rs`, `audio_clip_detail.rs` |
| L'éditeur isolé d'Odin2 restait en partie noir jusqu'au survol : les fenêtres de l'éditeur sont invitées à se redessiner 0,25 s, 1 s et 3 s après l'ouverture ou un redimensionnement | `vibez-plugin-host/src/repaint.rs` |
| Hors isolation, ouvrir un éditeur pouvait arrêter l'application ou le laisser vide : la fenêtre n'existait pas encore pour le plugin quand il s'y attachait (erreur X `BadWindow`) | `plugin_window/x11.rs` |
| Par précaution, les erreurs X venues ensuite d'un éditeur hébergé ne sont plus prises par la fenêtre de l'application pour les siennes | `plugin_window/x_errors.rs` |

Vérifié sur un affichage imbriqué (Xephyr et Metacity) avec Odin2 CLAP et VST3,
pas sur le bureau réel.

### 29/11/2026 : repos des effets à mémoire courte

| Effet | Où |
|---|---|
| Saturator calculait le silence : il se repose après une seconde sans rien entendre ni rendre | `vibez-dsp/src/saturator.rs`, `quiet.rs` |
| Limiteur et Maximizer de même, après 1 s plus seize fois leur relâchement (au moins 10,6 s) | `limiter.rs`, `maximizer.rs` |
| Compresseur de même, après 1 s plus seize fois son relâchement le plus lent (au moins 4 s), tant que sa chaîne latérale est muette elle aussi | `compressor.rs` |
| Spyglass de même, après 8 s et ses mesures au plancher | `spyglass.rs` |
| L'EQ ne se reposait que sur un silence parfait : tout niveau sous -180 dB compte comme silence, les filtres en amont n'atteignant pas toujours zéro | `eq.rs`, `Quiet::silence` |

### 29/11/2026 : calcul au repos

| Effet | Où |
|---|---|
| L'EQ calculait le silence : une fois l'entrée muette, les réglages posés et les filtres éteints (240 dB sous le niveau maximal), il ne calcule plus rien et reprend au premier son | `vibez-dsp/src/eq.rs`, `at_rest` |
| Les synthés soustractif, wavetable et FM calculaient chaque échantillon sans aucune voix : ils gardent seulement leur LFO à l'heure | `synth.rs`, `wavetable.rs`, `fm.rs`, `rest` |

### 29/11/2026 : coût de l'EQ

| Effet | Où |
|---|---|
| L'EQ de console calculait ses deux canaux l'un après l'autre : ils sont filtrés ensemble, pour environ 30 % de coût en moins (0,91 % à 0,63 % d'un cœur), avec une sortie identique au bit près | `vibez-dsp/src/eq.rs`, `eq_response.rs`, `process_frame` |

### 29/11/2026 : automation, annulation et affichage

| Effet | Où |
|---|---|
| Rien ne signalait une courbe suspendue hors de sa voie : un bouton « RE-ENABLE AUTOMATION » de la barre d'état les rétablit toutes, comme le bouton global de Live | `app/views_shell.rs`, `domains/automation.rs`, `ReenableAll` |
| Un long message de la barre d'état faisait passer la version et le nom du projet sur deux lignes : il est coupé | `app/views_shell.rs` |
| Annuler un changement de tonalité reconstruisait tout le projet et fermait les éditeurs de plugins : seuls les effets Scale reçoivent la tonalité | `state/same_channels.rs`, `app/project_replay.rs` |
| La courbe d'un LFO d'une piste de Perform se rafraîchissait à 10 images par seconde | `app/modulator_devices.rs`, `lfo_plot_shown` |
| Des fichiers déposés ensemble se chevauchaient quand leur durée estimée était inconnue ou fausse : chacun se place après ceux de son dépôt déjà posés | `app/drop_batch_placement.rs` |

### 29/11/2026 : pont des plugins et racks

| Effet | Où |
|---|---|
| Avec un rappel plus long qu'un bloc du pont, les notes d'un plugin isolé arrivaient en avance ou se perdaient : le pont garde chaque note pour le bloc où tombe son échantillon | `bridge/late_notes.rs`, `helper.rs` |
| Sous Windows, le processus isolé recevait tout l'environnement du logiciel : il est filtré comme ailleurs, noms comparés sans tenir compte de la casse (non compilé ici) | `bridge/child.rs`, `sandbox.rs` |
| « Un clip joué garde l'ancienne automation après le retrait d'une chaîne de rack » : non reproduit, un test montre que le moteur reçoit les courbes déplacées | `app/rack_chains_tests.rs` |

### 29/11/2026 : petits écrans et renommage

| Effet | Où |
|---|---|
| À 150 % en 1600 × 900, la surface de Perform s'effondrait : les pads gardent leur largeur, la construction de section prend le reste, et ils s'aplatissent lisiblement faute de hauteur | `app/views_perform.rs`, `views_perform_pads.rs` |
| En 1280 × 800, la rangée des follow actions était écrasée : les options du clip choisi passent sur leur propre ligne sous 1100 px | `app/views_clip_launcher.rs` |
| En 1280 × 800, les notes du piano roll disparaissaient : la voie de vélocité s'efface quand la place manque | `app/piano_roll_framing.rs`, `views_detail.rs` |
| Le champ de renommage restait affiché : Échap abandonne le nouveau nom, un clic ailleurs le garde, comme dans Live | `app/rename_focus.rs` |

### 29/11/2026 : follow actions

| Effet | Où |
|---|---|
| Une follow action coupait son clip jusqu'à trois temps en avance quand la fin de sa période tombait hors de la grille : le moteur lance à la position exacte de cette fin, et ne revient à la grille que si l'ordre arrive trop tard | `commands.rs`, `QueueClipsAt` ; `engine_clip_batch.rs` ; `domains/perform/follow_actions.rs` |
| Une période était consommée même sans mise en file : elle est retentée tant que la cible n'est pas prête | `app/clip_launcher.rs`, `retry_follow_action` |
| « Deux follow actions sur des frontières différentes perdent un lancement » : non reproduit, un test montre que les deux ont lieu | `engine_clip_batch_tests.rs` |

### 29/11/2026 : charge CPU, sections et limites

| Effet | Où |
|---|---|
| En 1600 px, la barre de contrôle débordait de 15 px : le « % » de la charge CPU passait à la ligne | `app/views_control_bar.rs`, `views_control_status.rs` |
| Supprimer une section qui joue la laissait jouer sans pad : la lecture s'arrête, de même quand une annulation la retire | `app/actions.rs`, `stop_deleted_section` |
| Supprimer la section d'un Section Record jetait la prise : la suppression est refusée tant que la prise dure | `domains/perform.rs`, `DeleteSection` |
| Pendant Capture, les évènements d'une section supprimée étaient jetés | `domains/perform/capture.rs`, `keep_deleted` |
| Une section modifiée juste après son lancement, ou en file, jouait sans la modification | `app/actions.rs` ; `engine_drain_commands.rs`, `RefreshSection` |
| « Un clip du lanceur en lecture ne suit pas les annulations » : non reproduit, un test montre que l'annulation atteint le moteur | `app/clip_launcher.rs` |
| Limite levée : la reprise à la main voit aussi les courbes de la section et du clip joués, même non affichés | `app/automation_takeover.rs` |
| Limite levée : un send passé avant ou après le fader fond en 5 ms | `engine_graph.rs`, `mixer/glide.rs` |
| Limite levée : les coupures audio sont comptées et dites dans la barre d'état et l'indicateur de charge (Linux) | `audio_stream/callback.rs`, `app/views_control_status.rs` |
| Limite levée : un plugin isolé trop lent est nommé dans la barre d'état | `bridge/child.rs`, `silent_blocks` ; `app/late_plugins.rs` |

### 29/11/2026 : dix corrections et couleurs du spectrogramme

Le spectrogramme de Spyglass prend les couleurs « magma », du noir au jaune
pâle selon le niveau, avec son échelle (`widgets/spyglass_device.rs`).

| Effet | Où |
|---|---|
| Plusieurs fichiers déposés ensemble pouvaient se perdre, chaque préparation annulant la précédente : elles vivent côte à côte, et Échap ou un autre projet les annulent toutes | `app/tracked_request.rs`, `RequestBatch` |
| La courbe d'un paramètre d'instrument s'appliquait alors qu'il était repris | `mixer/channel_strip.rs` |
| La durée de l'aperçu d'Arrange ignorait l'automation du tempo | `state/mod.rs`, `song_seconds` ; `widgets/arrange_corner.rs` |
| Le bouton RE-ENABLE était illisible | `app/views_automation.rs` |
| Les groupes occupaient des lignes vides dans les sends, et comptaient dans les banques | `widgets/mixer_strip.rs`, `returns` |
| Les vumètres d'en-tête et de la barre de contrôle étaient linéaires : ils sont en décibels, jaunes dès -12 dB, rouges dès -3 dB | `widgets/vu_meter.rs`, `level_meter.rs` |
| Le piano roll s'ouvrait sur C4 : il cadre les notes du clip, ou la première banque d'un Drum Rack vide | `app/piano_roll_framing.rs` |
| Un clic sur un nom de piste lançait le renommage : il sélectionne, le double-clic renomme | `app/channel_name_press.rs` |
| Un fichier aux groupes dispersés s'ouvrait avec un encadrement coupé | `app/project_io.rs` |
| Le test du pont bloqué échouait sous charge : il attend l'arrêt effectif du pont (0 échec sur 20 sous charge) | `tests/bridge_realtime.rs` |

### 28/11/2026 : molette, vues de Spyglass

| Effet | Où |
|---|---|
| Dans Arrange, la molette ne faisait défiler les pistes que sur leurs en-têtes : elle les fait aussi défiler sur les voies, et Maj + molette avance dans le morceau, comme dans Live. Le zoom reste sur Ctrl + molette | `widgets/timeline/clips.rs`, `widgets/group_lane.rs` |
| Spyglass ne mesurait pas la bande de 20 kHz à 44,1 kHz | `vibez-dsp/src/spyglass.rs`, `HIGHEST_CENTRE` |
| La démo Drum and Bass réenregistrée avec une piste vide est régénérée | `assets/demo-dnb.vibez` |

### 28/11/2026 : témoins d'écrêtage

| Effet | Où |
|---|---|
| Seul le mixeur signalait un écrêtage, d'un trait de 2 px confondu avec sa dernière diode : le témoin a sa place au-dessus de l'échelle, et les en-têtes de piste et de groupe (entrée comprise), la sortie de la barre de contrôle et les vumètres des appareils en ont un aussi | `widgets/console.rs`, `vu_meter.rs`, `level_meter.rs`, `track_header.rs` |

### 28/11/2026 : export, Clippy et démo

| Effet | Où |
|---|---|
| L'export, les stems, le freeze et le bounce rejouaient une courbe reprise à la main : ils rendent le réglage manuel, comme la lecture, jusqu'à la réactivation de la courbe | `app/bounce.rs`, `offline_render_request` |
| La tâche Clippy de l'intégration continue échouait : les 36 avertissements distincts sont corrigés et ses deux commandes passent en local (clippy 0.1.93). Au passage, `wheel_action_for`, inutilisée, est retirée ; ses tests portent sur `WheelZoom` | `.github/workflows/ci.yml` (inchangé), tout le workspace |
| La piste Drums du projet de démonstration était muette : elle utilise Analog Drums, qui synthétise son kit sans fichier ; un test vérifie que chaque piste de la démo s'entend | `assets/demo.vibez`, `examples/make_demo.rs`, `app/demo_project_tests.rs` |

### 28/11/2026 : cinquième série de cinq points

Les tests moteur qui attendaient qu'un réglage modifié en cours de lecture
s'applique au premier échantillon laissent désormais passer le glissement.

| Effet | Où |
|---|---|
| Le gain, le panoramique et les sends changeaient d'un coup au début d'un bloc : un changement à la main glisse en 5 ms. Une courbe d'automation et un nouveau routage s'appliquent comme avant | `mixer/glide.rs`, `engine_graph.rs`, `engine_compensation_transition.rs` |
| Activer ou quitter un solo coupait le signal d'un coup : les arêtes du mixage fondent en 5 ms | `engine_graph.rs`, `routing.rs`, `edge_fades` |
| Déplacer à la main un fader, un panoramique ou un send automatisé ne reprenait pas la main : la courbe est suspendue, comme dans Live, jusqu'à sa réactivation ; une ouverture de projet ou une reconstruction l'oublie | `app/automation_takeover.rs`, `app/project_io.rs` |
| Les faders des en-têtes d'Arrange montraient le réglage manuel : ils suivent la courbe comme ceux du mixeur | `app/views_arrangement.rs`, `widgets/track_header.rs` |
| La poignée de gain d'un clip non sélectionné prenait des clics à la barre de titre : celle-ci les garde tant que le clip n'est pas sélectionné | `widgets/timeline/fade_drag.rs` |

### 28/11/2026 : quatrième série de cinq points

| Effet | Où |
|---|---|
| Changer la longueur d'une section pendant son Section Record est refusé avec un statut (« Stop the Section Record before changing its length ») : la prise bouclait sur la nouvelle longueur en repliant les notes sur celle du départ ; la longueur redevient éditable une fois la prise finie | `domains/perform.rs`, `SetSectionLengthBeats` |
| Un relâchement de touche refusé par un anneau d'évènements plein n'est plus perdu : le pont le met de côté et le renvoie au premier bloc ayant de la place, la touche ne reste pas tenue | `bridge/remote_instance.rs`, `note_off_at` (retient le refus), `process_with_inputs` (renvoie avant chaque échange) |
| À l'ouverture d'un projet, le moteur reçoit les marqueurs de warp assainis comme l'interface : un projet ancien ou un audio réencodé ne joue plus warpé sous un éditeur qui l'affiche non warpé | `app/project_io.rs`, `AddClip` (appelle `sanitize_for_clip` comme `install_loaded_clip`) |
| La reprise manuelle d'une automation de chaîne suit le retrait d'une chaîne précédente : le drapeau de reprise migre vers le nouvel index de chaîne, celui de la chaîne retirée disparaît | `app/rack_chains.rs`, `retarget_rack_chains` ; `domains/rack.rs`, `target_after_chain_removal` |
| Plusieurs fichiers déposés ensemble sur une piste de section se suivent comme dans Arrange : chaque clip atterrit où le précédent se termine, au lieu de s'empiler au point de dépôt | `app/update_media.rs`, `on_drop_sample_on_arrangement` |

### 28/11/2026 : troisième série de cinq points

| Effet | Où |
|---|---|
| Sur une sortie de plus de deux canaux, les canaux 3 et suivants recevaient le gain panoramique de droite : le panoramique ne déplace plus que la paire stéréo, les canaux suivants passent | `mixer/pan.rs`, `post_fader_pan_gain` ; `engine_graph.rs`, étage après fader |
| Un plugin isolé ne signalait jamais sa fréquence d'activation : le moteur détecte désormais le désaccord comme en processus (arrêt et message) au lieu de le laisser jouer faux | `bridge/remote_instance.rs`, `activation_sample_rate` |
| Une valeur de paramètre non finie rapportée par un plugin isolé tuait le pont (JSON `null`, décodage échoué) : elle traverse comme zéro, le pont reste debout | `bridge/protocol.rs`, `wire_f32` ; `bridge/helper.rs`, `param_values` |
| Annuler ou rétablir pendant la lecture d'une section rafraîchit la source résidente du moteur, comme toute édition de section jouante | `app/project_replay.rs`, `restore_snapshot_state` |
| Supprimer une section en file l'annule (nouvelle commande `CancelQueuedSection`), et une source résidente arrivant pour une section disparue n'est plus mise en file | `commands.rs` ; `engine_drain_commands.rs` ; `app/update.rs`, `Message::Perform`, `SectionResidencyReady` |

### 28/11/2026 : deuxième série de cinq points

| Effet | Où |
|---|---|
| Chaque cran de molette sur le potard de panoramique créait une étape d'annulation : les crans partagent un geste tant que le défilement dure (une seconde sans cran ou un clic le termine, comme Live) | `widgets/knob.rs`, `WheelScrolled` |
| Un double-clic sur un fader (console et en-tête de piste) revient à 0 dB, comme il recentre le panoramique ; un glissement annule le suivi de double-clic, comme dans l'éditeur de clip audio | `widgets/fader.rs` |
| Un double-clic sur un transient portant déjà un marqueur de warp rapportait « rien » : un statut l'annonce (« This Transient already carries a Warp Marker »), et l'ajout refusé dit pourquoi il ne tient pas | `domains/arrangement/warp_markers.rs`, `AddWarpMarker` |
| La découpe d'un clip inversé créait une tranche d'une trame quand un marqueur tombait pile sur un retour de boucle : le marqueur y est ignoré, le retour coupant déjà | `domains/arrangement/slicing.rs`, `marker_cut_positions` |
| Échap annule un glissement de courbe d'enveloppe et reprend l'éditeur comme avant, comme les glissements de la timeline (docs/PATTERNS.md, Undo) | `widgets/modulator_display.rs` |

### 28/11/2026 : première série de la recherche du jour

Cinq corrections de la recherche du 28/11/2026, chacune avec son test de
non-régression.

| Effet | Où |
|---|---|
| L'état des follow actions déjà tirées survit à l'arrêt du transport : la première période était sautée après un arrêt puis une reprise ; il est vidé comme la file et les lancements en attente | `app/engine_events.rs`, `PlaybackStopped` |
| Chaque cran de molette sur un potard de carte d'appareil créait une étape d'annulation : les crans partagent un geste tant que le défilement dure (une seconde sans cran ou un clic le termine, comme Live). Le potard de panoramique de la console reste à corriger | `widgets/effect_knob.rs`, `WheelScrolled` |
| Le tracé d'enveloppe d'un modulateur captait les clics quand il était trop petit pour être dessiné : la garde de taille manquait au test de saisie | `widgets/modulator_display.rs`, `hit` |
| Ajouter le premier marqueur de warp ne réajustait pas la boucle, qui pouvait rester amorcée avant la fenêtre : le domaine appelle le clamp, et le clamp fait aussi remonter le départ de boucle dans la fenêtre (le redimensionnement en profite) | `domains/arrangement/warp_markers.rs`, `AddWarpMarker` ; `state/ui_types.rs`, `clamp_loop_to_warp_map` |
| Un glissement de transient dont le premier ajout de marqueur était refusé ne faisait plus rien : le glissement réessaie l'ajout tant que le marqueur n'existe pas, puis le déplace | `widgets/audio_clip_detail.rs`, `AudioMarkerDrag::Warp` |

### 27/11/2026 : coupures audio (underrun ALSA)

Mesures sous PipeWire (quantum forcé à 256 à 48 kHz), tampon réglé à 512 à
44,1 kHz, huit secondes par essai. Au repos, aucune coupure. Avec un rappel
occupé à 75 % de son temps, 13 à 23 coupures ; à 85 %, jusqu'à 115 ; un seul
retard de 12 ms, 7. Avec un anneau de 1024, aucune coupure dans ces mêmes cas.

| Effet | Où |
|---|---|
| La sortie ne retenait que le tampon choisi, dont environ 6 ms restaient disponibles : elle en retient deux | `stream_config.rs`, `audio_stream.rs` |
| Chaque plugin isolé en retard attendait un bloc entier, l'un après l'autre : ils se partagent le temps restant du rappel | `vibez-core/src/audio_deadline.rs`, `remote_instance.rs` |
| En version de développement, l'hébergement des plugins n'était pas optimisé | `Cargo.toml` |

### 27/11/2026 : limites levées

| Effet | Où |
|---|---|
| Les exports MIDI et DAWproject écrivent les répétitions de note | `vibez-core/src/midi.rs`, `dawproject.rs` |
| Les exports WAV et FLAC en 16 et 24 bits sont désormais ditherisés ; le silence reste muet | `export_encode.rs` |
| Un MP3 exporté porte son titre | `export_encode.rs` |
| La mesure LUFS repart à l'ouverture d'un projet ou à sa création | `app/project_io.rs` |
| La molette de hauteur agit sur le Drum Rack | `vibez-instruments/src/drum_rack.rs` |
| Dans Perform, les pads d'Analog Drums portent le nom de leur élément | `app/views_perform_pads.rs` |

### 27/11/2026 : console de mixage

| Effet | Où |
|---|---|
| Un send repris à la main sur sa courbe continuait de suivre l'automation | `engine_graph.rs` |
| Les vumètres retombaient d'autant plus vite que le tampon audio était petit, et celui du master deux fois par bloc : ils retombent de 24 dB par seconde | `app/engine_events.rs` |
| Les faders, panoramiques et sends du mixeur ne montraient pas la valeur réellement entendue : le fader et le panoramique suivent leur courbe, et un send repris à la main montre son réglage | `widgets/mixer_strip.rs` |

### 27/11/2026 : bac à sable des plugins CLAP

Essais avec Odin2, VIBE FM et Synth MultiBand 3 : chargement, son, état,
rechargement et éditeurs.

| Effet | Où |
|---|---|
| Ouvrir l'éditeur d'Odin2 arrêtait le pont : un redimensionnement était demandé à un éditeur de taille fixe | `gui.rs` |
| La moindre erreur du serveur X arrêtait le pont, et donc le son de l'appareil | `bridge/x_errors.rs` |
| Un plugin isolé demandant à redémarrer (nouvelle latence) n'était jamais redémarré | `bridge/helper.rs`, `remote_instance.rs` |
| Le pont quittait sans détruire le plugin, puis était tué aussitôt | `bridge/helper.rs`, `bridge/child.rs` |

### 27/11/2026 : limites de la latence sous tempo automatisé

| Effet | Où |
|---|---|
| Un appareil retardé ne changeait de tempo qu'à la tranche de rendu suivante : il reçoit le tempo de chaque tranche entendue | `engine_graph.rs`, `heard_tempi` |
| Après un départ, un déplacement ou un bouclage, la position d'un clip gelé retardé était estimée : il suit l'historique de la voie, et se tait là où rien ne jouait | `compensation_controls.rs`, `mixer/channel_strip.rs` |
| La conversion des notes en direct sous tempo automatisé a ses tests | `engine_live_note_clock_tests.rs` |

### 27/11/2026 : compensation de latence sous automation du tempo

| Effet | Où |
|---|---|
| Les horloges des voies retardées avançaient d'une position par échantillon de sortie, quel que soit le tempo : appareils placés après un appareil en retard, automation compensée et positions entendues dérivaient à chaque tranche | `compensation_controls.rs`, `compensation_clock.rs` |
| Un appareil retardé recevait le tempo de la position en cours de lecture, et non celui de la position d'où venait son audio | `engine_graph.rs` |
| Un clip gelé retardé retranchait des échantillons de sortie à une position du morceau | `engine_graph.rs`, `delayed_position` |
| Les notes jouées en direct mêlaient positions et échantillons de sortie | `engine_live_note_clock.rs` |

### 27/11/2026 : plugin activé deux fois

| Effet | Où |
|---|---|
| Activer un plugin déjà chargé, donc déjà actif, l'activait une seconde fois : Odin2 arrêtait alors le processus du pont. Le plugin est d'abord désactivé. Révélé par les tests une fois Odin2 installé ; l'application n'envoie pas cette seconde activation | `clap_host/instance.rs`, `vst3_host/instance.rs` |

### 27/11/2026 : pont des plugins hors du chemin bloquant

| Effet | Où |
|---|---|
| Le pont allouait, prenait des verrous, écrivait dans un tube et attendait la réponse sur le thread audio, au moins 150 ms avant de déclarer un plugin bloqué. Audio, notes et paramètres passent par une mémoire partagée sans verrou ni allocation ; l'attente est bornée à la durée du bloc | `bridge/shm.rs`, `bridge/wait.rs`, `remote_instance.rs`, `helper.rs` |
| Un changement de paramètre, une réinitialisation ou un arrêt demandés par le thread audio attendaient une réponse jusqu'à 10 secondes | `remote_instance.rs` |
| Demander si le pont était vivant prenait un verrou sur le thread audio | `bridge/child.rs`, `is_crashed` |
| Une erreur de traitement signalée par le plugin dans le pont n'était pas transmise à l'application | `bridge/helper.rs` |
| Sur un appel découpé en plusieurs blocs, seules les notes du dernier étaient rapportées | `remote_instance.rs` |
| Les identifiants des entrées externes étaient remplacés par leur rang | `bridge/helper.rs` |

### 27/11/2026 : allocations sur le thread audio

Deux tests parcourent tous les effets (seuls et dans un rack) et tous les
instruments, et échouent au moindre appel au tas pendant ce que le thread audio
leur demande : `realtime_allocations.rs` dans `vibez-dsp` et `vibez-instruments`.
Les plugins n'y sont pas.

| Effet | Où |
|---|---|
| Plucked String allouait la ligne à retard d'une corde à sa première note, et la libérait puis réallouait après chaque réinitialisation, sur le thread audio : les lignes sont allouées avec l'instrument et seulement effacées | `vibez-instruments/src/plucked.rs` |

### 27/11/2026 : import sur un clip existant

| Effet | Où |
|---|---|
| Un échantillon ou un fichier MIDI importé sur un clip s'empilait dessus : il remplace maintenant la partie recouverte (rognage, découpe ou suppression), comme dans Live, en un seul pas d'annulation. Les clips d'un même dépôt multiple ne s'effacent pas entre eux | `app/media_import.rs`, `domains/arrangement/overwrite.rs` |

### 27/11/2026 : Duck, clip inversé et série de corrections

Ajout : effet Duck. Vus à l'écran en thème Charcoal : forme d'onde inversée, carte
Duck dans ses deux modes, menus du piano roll des effets MIDI, Stereo Widener et
Multiband Dynamics.

| Effet | Où |
|---|---|
| L'éditeur de clip dessinait la forme d'onde à l'endroit quand le clip jouait à l'envers | `widgets/audio_clip_detail.rs` |
| Plus de 128 notes dans un bloc agrandissaient un tampon sur le thread audio : il est alloué à 1024, sans croître ni perdre de relâchement | `mixer/groove.rs` |
| Sous automation du tempo, une répétition de note tombant juste avant le bouclage pouvait sauter ou arriver en retard | `mixer.rs`, `last_position` |
| Une réponse audio de mauvaise taille laissait passer le signal non traité sans erreur | `bridge/child.rs` |
| Les évènements du pont s'empilaient sans lecteur ; le seul évènement n'appelle aucune action, la file est retirée | `bridge/child.rs` |
| Hors isolation, une taille provisoire périmée pouvait être renvoyée à l'éditeur | `plugin_window/x11.rs` |
| Un warp ou un auto-warp fini après une modification du clip l'écrasait : le warp est refait, l'auto-warp abandonné | `message_results.rs`, `domains/arrangement/warp_ops.rs` |
| Un warp fini après la suppression du clip créait une étape d'annulation et envoyait des commandes | `app/update.rs`, `warp_ops.rs` |
| Un clip décodé pour une piste supprimée créait une étape d'annulation et partait au moteur | `app/media_import.rs` |
| Une erreur de l'entrée audio pendant l'arrêt d'un enregistrement jetait la prise | `app/audio_recording.rs` |
| Au panneau par défaut, l'en-tête de Stereo Widener était tronqué | `widgets/stereo_widener_device.rs` |
| Les libellés de seuil de Multiband Dynamics se chevauchaient | `widgets/multiband_dynamics_display.rs` |
| Un double-clic sur un appareil du navigateur l'ajoutait deux fois | `state/browser_state.rs` |
| Les menus du piano roll, des effets MIDI et le menu Snap étaient gris | `app/views_detail.rs`, `app/midi_effect_devices.rs` |

### 27/11/2026 : valeurs sous les potards

Vérifié avec la galerie des cartes (`cargo run -p vibez-ui --example <appareil>
--features dev-gallery`) ; Stereo Widener et Multiband Dynamics dans l'application.

| Effet | Où |
|---|---|
| Les valeurs sous les potards n'apparaissaient pas sur la rangée principale des cartes d'effet : le potard de 40 px écrasait la dernière ligne. Les cartes partagent un potard de 34 px | `widgets/device_layout.rs`, `ROW_KNOB` |
| Même défaut sur la rangée des quatre bandes de l'EQ : potard de 26 px, hauteur de rangée inchangée | `widgets/eq_device.rs` |

### 27/11/2026 : nouveaux appareils et inversion d'un clip

Ajouts : effets Tape, Exciter et Microshift, instrument Analog Drums, bouton
REVERSE à côté de LOOP dans l'éditeur de clip, « Reverse » remonté sous « Toggle
Loop » dans le menu du clip (l'inversion existait déjà). Vus à l'écran en thème
Charcoal, 1600 × 900.

| Effet | Où |
|---|---|
| Le menu contextuel d'un clip pouvait sortir de la fenêtre par le bas | `app/views_overlays.rs` |
| Les valeurs des cartes Chorus, Flanger, Pitch Shifter, Ring Modulator et Frequency Shifter étaient invisibles sous les potards | `widgets/simple_fx_device.rs` |
| Trouvés dans le code ajouté : un réglage chargé glissait depuis sa valeur par défaut au début d'un rendu (Tape, Microshift) | `tape.rs`, `microshift.rs` |
| Trouvés dans le code ajouté : notes d'Analog Drums sans nom dans le piano roll, piste exportée en MIDI comme mélodique, carte courte n'affichant que 6 réglages sur 10 | `app/views_detail.rs`, `app/stem_export.rs`, `widgets/analog_drums_device.rs` |

### 27/11/2026 : navigateur

| Effet | Où |
|---|---|
| Retirer un tag avec un filtre actif laissait l'échantillon dans la liste | `state/browser_tags.rs` |
| La fin du scan d'une racine ramenait à son dossier et quittait la catégorie affichée | `domains/browser.rs` |
| Un scan effaçait la sélection et l'aperçu d'un fichier de Recent ou Pinned hors des racines | `domains/browser.rs` |
| Un clic simple gardait les autres lignes d'une sélection multiple | `app/update_media.rs` |
| Une recherche avec une majuscule accentuée empêchait les flèches et la sélection avec Maj | `app/media.rs` |
| Créer un tag dans un dossier disparu laissait un tag invisible | `state/browser_tags.rs` |
| Sélectionner un média non local laissait l'aperçu « en chargement » | `app/actions.rs` |
| Retirer avec Ctrl la ligne principale gardait son ancienne forme d'onde | `app/update_media.rs` |
| L'ordre des échantillons d'un emplacement de tags changeait d'une fois à l'autre | `state/browser_tags.rs` |

### 27/11/2026 : groupes encadrés

| Effet | Où |
|---|---|
| Dans Arrange, une bande à la couleur du groupe descend le long de ses pistes, prises et automations, se ferme sous la dernière, et l'en-tête du groupe est teinté | `widgets/group_frame.rs`, `app/views_arrangement.rs` |

### 27/11/2026 : repères déplaçables et lisibilité

| Effet | Où |
|---|---|
| Un repère ne se déplaçait pas à la souris : glisser le déplace sur la grille (Alt la libère), clic droit pendant le glissement l'annule, un seul pas d'annulation | `widgets/timeline/marker_lane.rs` |
| Le saut vers un repère se fait maintenant au relâchement du clic, pour le distinguer d'un glissement | `widgets/timeline/marker_lane.rs` |
| Porcelain : texte et accent assombris, libellés allumés passés de 2,70:1 à 4,77:1 | `themes.rs` |
| En thème clair, le texte fin paraissait délavé : wgpu mélangeait l'anticrénelage en lumière linéaire. L'option `web-colors` d'iced le mélange en sRGB, pour tous les thèmes | `Cargo.toml` |

### 27/11/2026 : vérification à l'écran

Thème Charcoal, 1600 × 900 puis 1280 × 800. Vus et fonctionnels : repères, pas à pas,
menus Chance et Repeat, « Project key », rangée « WAV bits » du menu File.

| Effet | Où |
|---|---|
| Avec une tonalité choisie, les deux menus du champ KEY poussaient l'indicateur Audio/CPU hors de la barre ; leur fond gris tranchait avec l'afficheur | `app/cue_marker_views.rs` |
| Barre de contrôle sur deux rangées : le panneau du bas tiré au maximum masquait la piste d'Arrange (déjà le cas sous 1440 px, étendu à 1600 px) | `app/views_detail.rs` |

### 27/11/2026 : repères, tonalité, probabilité et pas à pas

Trouvés dans le code ajouté, avant livraison.

| Effet | Où |
|---|---|
| Une touche MIDI relâchée après avoir masqué le clip restait « enfoncée » : le pas à pas n'avançait plus | `app/midi_input.rs` |
| Les raccourcis des repères déplaçaient le transport d'Arrange depuis Perform | `app/update.rs` |
| Le rendu hors ligne aurait ignoré la tonalité du projet pour les effets Scale qui la suivent | `app/bounce.rs` |

### 27/11/2026 : quatrième série de cinq points

La correction de la latence du pont n'a pas de test. L'entrée « La latence du rack est
fixée à sa construction » a été retirée : aucun effet intégré ne change sa latence.

| Effet | Où |
|---|---|
| Un kit de batterie enregistré dans un dossier était écrit en 16 bits et écrêté à 0 dBFS : il est en 32 bits flottant | `app/drum_kits.rs` |
| Une signature saisie mais non validée restait affichée : Échap l'abandonne (cliquer ailleurs ne le fait toujours pas) | `app/keyboard.rs` |
| Un plugin isolé dont la latence retombait à zéro gardait l'ancienne valeur | `bridge/remote_instance.rs` |
| Un auto-warp sans tempo détecté, ou pour un clip disparu, créait une étape d'annulation vide | `app/update.rs`, `domains/arrangement/warp_ops.rs` |
| Coller un clip du lanceur sur lui-même l'arrêtait et le remplaçait | `domains/perform/clip_launcher.rs` |

### 27/11/2026 : troisième série de cinq points

Un test de découpe vers le Drum Rack attend désormais les valeurs de la source, et non
plus des échantillons écrêtés par l'écriture en 16 bits.

| Effet | Où |
|---|---|
| Un potard ou un champ de transposition laissé à sa valeur ne relance plus le rendu et ne crée plus d'étape d'annulation | `domains/arrangement/audio_clip_inspector.rs` |
| Bouncer en place supprimait les prises : elles suivent la nouvelle piste audio | `app/track_freeze.rs` |
| Les enregistrements et les médias rendus étaient écrits en 16 bits, avec arrondi et écrêtage : ils sont en 32 bits flottant (fichiers deux fois plus gros) | `app/generated_media.rs`, `app/tasks/browser.rs` |
| L'écoute d'une prise continuait sans repère hors d'Arrange : elle s'arrête quand on quitte Arrange | `app/update.rs` |
| Les messages d'erreur du pont étaient jetés : ils sont recopiés sur la sortie d'erreur de l'application, préfixés `vibez-plugin-bridge:` (non essayé sous Windows) | `bridge/child.rs` |

### 27/11/2026 : deuxième série de cinq points

| Effet | Où |
|---|---|
| Après le retrait d'une chaîne de rack, l'automation (Arrange, sections, lanceur), la modulation et le mapping MIDI des chaînes suivantes les suivent ; ceux de la chaîne retirée disparaissent | `app/rack_chains.rs` |
| Un potard de fondu laissé à sa valeur ne crée plus d'étape d'annulation vide | `domains/arrangement/messages.rs` |
| Un fondu saisi en secondes passe par la même édition que la poignée (fondus enchaînés compris) ; ressaisir la valeur affichée ne casse plus le lien | `domains/arrangement/audio_clip_inspector.rs` |
| Pendant un enregistrement en boucle, la forme d'onde d'Arrange montre la passe en cours, dans la boucle | `domains/audio_recording.rs` |
| La règle des minutes et secondes suit l'automation du tempo | `widgets/timeline/time_ruler.rs`, `vibez-core/src/tempo.rs` |

### 27/11/2026 : première série de cinq points

La nouvelle tentative d'autosauvegarde n'est testée que dans sa planification.

| Effet | Où |
|---|---|
| Un plugin CLAP qui ajoutait ou retirait un minuteur ou un descripteur pendant son rappel bloquait le fil principal (la partie descripteurs, propre à Unix, n'est ni compilée ni testée sous Windows) | `clap_host/host_impl.rs` |
| Bounce et freeze écrêtaient à 0 dBFS : ils écrivent en 32 bits flottant | `app/tasks/render.rs` |
| Une autosauvegarde qui échouait n'était pas retentée : nouvel essai après 30 s | `app/save_runtime.rs` |
| Copier puis coller par-dessus un groupe replié visait ses pistes masquées | `domains/arrangement/clip_copies.rs`, `clipboard.rs` |
| L'enveloppe d'un modulateur ne durait pas les temps de Decay et Release réglés et dessinés (les projets existants sonnent un peu différemment) | `mixer/modulation.rs` |

### 27/11/2026 : racks et follow actions

| Effet | Où |
|---|---|
| Un paramètre mappé sur une macro à zéro affichait la valeur de la macro mais le moteur jouait l'ancienne | `vibez-dsp/src/rack.rs` |
| La carte du rack construisait un effet à chaque image pour lire ses paramètres | `domains/rack.rs`, `descriptors` |
| Un rack d'un fichier abîmé pouvait dépasser les limites de la carte | `app/project_io.rs`, `loaded_rack` |
| Ouvrir un menu, un dialogue ou glisser un échantillon changeait la racine de la vue : la chaîne d'appareils (et les autres zones défilantes) revenait à gauche | `app/views_shell.rs` |

### 26/11/2026 : plugins isolés sous Linux

Vérifiés en pilotant `vibez-plugin-bridge` avec Surge XT, Vital, ZL Splitter, Synth
MultiBand 3 et VIBE FM VST.

| Effet | Où |
|---|---|
| Éditeurs VST3 vides : le pont ne servait pas leur boucle d'événements | `bridge/helper.rs` |
| Fenêtre vide à la réouverture d'un éditeur | `bridge/helper.rs` |
| La taille provisoire de la fenêtre était renvoyée à l'éditeur, qui changeait de taille | `bridge/helper.rs` |
| Un désabonnement ou un redimensionnement demandé pendant un rappel VST3 était perdu | `vst3_host/runloop.rs` |
| Éditeurs GTK (XEmbed) noirs, avec ou sans isolation | `xembed.rs` |
| Redimensionnement demandé par un plugin CLAP ignoré dans le pont | `bridge/helper.rs` |
| Le pont n'était pas livré dans les paquets : les plugins s'y chargeaient sans isolation | `Cargo.toml` (deb), `release.yml`, `vibez.iss` |

### 26/11/2026 : tempo, signatures et modulateurs

Trouvés dans le code ajouté, avant livraison.

| Effet | Où |
|---|---|
| En rendu par tranches, l'horloge continue des appareils avançait deux fois | `engine_tempo.rs`, `engine_graph.rs` |
| Un mute quantifié pouvait tomber jusqu'à une tranche trop tard | `engine_tempo.rs`, `SlicePlan::cut_before` |
| Supprimer un effet modulé laissait le rendu découpé en tranches pour toujours | `mixer/modulation.rs` |
| Bouncer en place perdait la modulation du volume et du panoramique | `app/track_freeze.rs` |
| On pouvait automatiser le tempo avec une piste gelée ou pendant un enregistrement | `app/frozen_guard.rs`, `app/update.rs` |
| Les barres de mesure de la voie d'un groupe supposaient quatre temps | `widgets/group_lane.rs` |

### 26/11/2026 : pistes gelées, renommage, démarrage

| Effet | Où |
|---|---|
| Dépôt, collage, édition ou prise sur une piste gelée y modifiait des clips masqués | `app/frozen_guard.rs` (refus avec message ; Capture passe la piste) |
| Une piste gelée était muette dans Perform | `engine_graph.rs`, le gel ne vaut que pour Arrange |
| Une piste « MIDI From » n'entendait plus une piste gelée | `engine_graph.rs`, la source joue son instrument sans être entendue |
| Geler pendant la lecture pouvait laisser des notes tenues | `engine_drain_commands.rs` |
| Bouncer en place demandait deux annulations | `app/bounce.rs` |
| La ligne d'un groupe n'était pas renommable dans Arrange, et le groupe figurait aussi parmi les retours | `app/views_arrangement.rs` |
| Les anneaux du bandeau About étaient recouverts par le fond | `widgets/about_banner.rs` |
| Monter ou descendre une piste pouvait séparer un groupe | `state/project_tracks.rs` |
| Glisser des clips par-dessus un groupe replié visait des pistes masquées | `domains/arrangement/clip_moves.rs` |
| Le glissement d'un en-tête n'avait pas de repère visuel | `app/header_drag.rs`, `app/views_arrangement.rs` |

### 26/11/2026 : freeze, gammes, effets MIDI, groupes

| Effet | Où |
|---|---|
| Ctrl+B pour « bounce en place » prenait le raccourci que le piano roll réserve | `shortcuts.rs` (trouvé par un test, corrigé avant livraison) |
| Dégeler ou bouncer en place demandait de confirmer la suppression d'une piste | `app/track_freeze.rs` |
| L'export DAWproject perdait l'imbrication des groupes | `vibez-project/src/dawproject.rs` |

Écarts avec Live corrigés ensuite : glisser-déposer des en-têtes dans les groupes,
repli dans Mix, attente de latence des pistes monitorées dans un groupe partagé, freeze
sur la piste elle-même, arpégiateur calé sur la grille, gamme enregistrée par clip et
appliquée au déplacement des notes, tranche d'un groupe placée avant ses pistes dans Mix.
