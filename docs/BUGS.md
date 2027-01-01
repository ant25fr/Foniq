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

| Effet | Piste | Statut |
|---|---|---|
| L'égaliseur de voie retiré revient à la réouverture, en fin de chaîne : le chargement en ajoute un à toute voie qui n'en a pas | `app/project_io.rs` (`ensure_channel_eq`) | Corrigé le 13/12/2026 : le retrait est mémorisé dans le projet (Master et retours) |

### Trouvés le 26/12/2026, non corrigés

| Effet | Piste | Statut |
|---|---|---|
| Plucked : rejouer une note coupe la corde en cours | `plucked.rs` | Probable |
| Le clap et la caisse claire d'Analog Drums : le couplage de l'attaque signalé n'a pas été reproduit ; seul le Decay était partagé (corrigé) | `analog_drums.rs` | À confirmer à l'oreille |
| Grésillement au martèlement signalé sur Analog Drums : aucune cause trouvée | | À préciser |

### Relevés par les agents le 26/12/2026, non corrigés

Lecture du code seulement.

| Effet | Piste | Statut |
|---|---|---|
| Sampler : interpolation linéaire à la transposition | `sampler_voice.rs` | Amélioration |
| 56 fichiers `.rs` suivis mais jamais compilés (environ 20 700 lignes) : anciennes copies et restes des Sections | `foniq-project`, `foniq-engine`, `foniq-ui` | À supprimer après examen des tests |

### Audio

| Effet | Piste | Statut |
|---|---|---|
| Plus de son lorsque le projet est réglé sur une autre fréquence que 44,1 kHz sous Linux | Cause trouvée et corrigée le 04/12/2026 (chapitre 5) : au changement à chaud, les appareils d'un projet sans audio restaient à l'ancienne fréquence et le moteur les taisait | Corrigé, à vérifier dans l'application (chapitre 2) |
| Le test `silent_stopped_chains_stay_on_the_audio_thread_until_one_sounds` a échoué une fois pendant `cargo test -p foniq-engine --lib` (04/12/2026, assertion « the pool takes the chains again »), puis passé trois fois seul : il suppose qu'un thread du pool prenne une chaîne en 30 blocs, ce qui n'est pas garanti sous charge | `engine_stop_load_tests.rs:181` | Corrigé le 13/12/2026 : le test attend qu'un thread du pool prenne une chaîne (20 s au plus) |
| Il y a des problème de pré-écoute entre Raw et Warp. Quand je suis en Raw et que je passe en Warp, le tempo double et ce n'est pas normal. | Deux causes restantes corrigées le 10/12/2026 (chapitre 5) | Corrigé, à vérifier à l'oreille |

### Intégration continue

| Effet | Piste | Statut |
|---|---|---|
| Fuzz de nuit, tâche « Interface messages » : échecs du 21 au 28/12/2026 (après 28 à 41 min, journaux réservés aux comptes connectés) ; les mêmes graines rejouées ici en version optimisée ne donnent rien, et les nuits des 27 et 28/12 passent en version debug sur le code corrigé (300 graines chacune) | `nightly-fuzz.yml`, `message_fuzz_tests` | Cause inconnue : lire le journal GitHub |
| `Test (macos-15-intel)` a échoué une fois sur `ddbda1c8` (12/12/2026) alors que le même code passait au commit précédent ; test non identifié (journal réservé aux comptes connectés) | [run 48986785582](https://github.com/ant25fr/Foniq/actions/runs/48986785582) | Probablement instable, à lire |
| v1.2.0 : l'empaquetage macOS arm64 a échoué à « Package .dmg », les sommes signées ont été sautées | [run 48988517982](https://github.com/ant25fr/Foniq/actions/runs/48988517982) ; « Re-run failed jobs ». `hdiutil` est désormais réessayé | Paquets réussis à la relance |
| v1.2.0 : la signature des sommes échouait, l'étape « Package sums » n'ayant pas téléchargé le dépôt | `release.yml` | Corrigé sur `main` ; l'étiquette v1.2.0 désigne encore l'ancien workflow |
| `Test (windows-latest)` s'est arrêté une fois sur une violation d'accès (0xc0000005) pendant les tests de `foniq-ui` (fbbca889), sans nommer le test. La même erreur a été reproduite ici le 30/11/2026 : la bibliothèque d'étirement lisait au-delà d'un son court, ce qui est corrigé | [run 46406415903](https://github.com/ant25fr/Foniq/actions/runs/46406415903) ; au prochain arrêt, lire la pièce jointe `windows-crash-dumps` | Probablement corrigé : tests Windows réussis sur `0c2afd30` et `0f2d6a1d` (01/12/2026) |
| Des tâches macOS arm64 sont annulées faute d'exécuteur chez GitHub | « Re-run failed jobs » ; rien à changer dans le dépôt | Manque de capacité de GitHub |

### Distribution

| Effet | Piste | Statut |
|---|---|---|
| 
| Les paquets embarquent désormais l'ONNX Runtime officiel de Microsoft (sans AVX2) à côté du worker : Linux (`.deb`, archive, AppImage), Windows et macOS (universel) via `scripts/fetch_onnxruntime.py`. Vérifié seulement sous Linux, sur un Xeon sans AVX2, avec la disposition du `.deb` ; Windows, macOS et la construction de la CI ne l'ont pas encore été (aucun processeur sans AVX2 chez GitHub) | `release.yml`, `Cargo.toml`, `foniq.iss` | À vérifier au prochain tag |

## 2. À vérifier dans l'application

- 17/12/2026 (MIDI matériel) : jouer un clavier MIDI vite (gammes, accords) sur un instrument intégré et sur un plugin, avec le transport arrêté et en lecture ; la gigue doit avoir disparu (retard constant d'un bloc, à comparer avant/après) ; relâcher tout d'un coup une pédale tenue sans note bloquée ; enregistrer une phrase au clavier MIDI et comparer les notes obtenues à ce qui était joué (positions décalées de l'image de la touche ; sous tempo automatisé l'écart reste de quelques images).
- 14/12/2026 (scènes et gel) : lancer une scène à tempo avec une piste gelée
  (le tempo doit rester, avec un message).
- 14/12/2026 (gel, racks, thèmes) : changer le tempo avec une piste gelée
  (refus et message) ; aide au survol de Capture, du nom d'une Section et de
  l'analyse des transitoires ; tirer la voie Velocity sur un pas à deux notes.
- 12/12/2026 (modulation dans Grid) : tirer un câble d'une sortie
  sur un potard et sur une liste ; le point du réglage (glisser pour la
  profondeur, double-clic pour débrancher) ; l'arc autour du potard ; un LFO sur
  le Cutoff à l'oreille, profondeur tournée pendant une note ; annuler/rétablir.
- 11/12/2026 (7e passe) : menu File en MP3 (ligne « VBR » ajoutée) ; aide au survol des boutons de repères ; Separate Stems (seul le clip passe en sourdine).
- 11/12/2026 (6e passe) : « Crop » d'un clip MIDI bouclé ; Capture en tournant un send ; fader mappé en MIDI avec plusieurs pistes sélectionnées.
- 11/12/2026 (5e passe) : copier, couper et scinder après un rectangle sur plusieurs voies ; double-clic à moins d'une mesure avant un clip MIDI ; prise en cours sur la voie d'un groupe replié ; aide au survol des boutons Bus, Group et banques de sends du mixeur.
- 11/12/2026 (4e passe, **non compilé**) : « Slice to Drum Rack » d'un clip à enveloppe de gain ; onglets de 5 à 8 modulateurs dans leur carte ; sélection de temps sur la voie d'un groupe ; aide au survol des boutons d'une voie d'automation.
- 11/12/2026 (clips, **non compilé**) : étirer un clip à enveloppe de gain vers la gauche (la courbe doit rester sur le son) ; joindre un clip mono et un stéréo ; glisser un effet jusqu'au bord d'une chaîne longue (elle doit défiler) ; aide au survol des boutons d'une voie de prise ; plus de 8 cibles sur un modulateur.
- 11/12/2026 (navigateur) : plus de bascule LIST / MAP ; clic droit puis clic sur un son (il doit jouer) ; recherche dans Recent et Pinned.
- 10/12/2026 (bugs de l'engine) : LFO en vue Clips (calé sur le temps et libre) ; boucle d'Arrange plus longue que le morceau ; lecture lancée après la boucle, avec des clips audio ; menu « Copy to » d'un clip d'automation avec plus de 12 pistes (défilement, placement non regardé à l'écran).

Triage du 08/12/2026 : les lignes sont rangées par ce qu'il faut pour les vérifier.
Une ligne confirmée passe dans « Vérifié » plus bas. Ce qui se vérifie sans l'application
(tests, rendus hors fenêtre, mesures) a été fait ce jour : voir « Vérifié le 08/12/2026 ».
Les lignes restantes demandent une personne (oreille, souris, matériel) ou une autre
machine : un agent sans fenêtre ni haut-parleur ne peut pas les trancher.

### À la souris ou à l'œil, dans la vraie fenêtre

- 14/12/2026 : Solo de l'Imager (carte, à l'oreille), molette sur les rangées
  du Step Sequencer, aide au survol du panneau instrument de Perform.
- 14/12/2026 : Step Sequencer (clic, glisser, clic droit, voie du bas, Drum
  Rack, pages, Octave), bouton du rack en Perform, menus qui retiennent la
  molette, entrées « Clear … » du menu d'un clip. Seule la grille a été vue,
  en image rendue hors fenêtre, sans ses libellés de boutons.

| À vérifier | Piste |
|---|---|
| Retard de piste (08/12/2026) : un potard « Track delay » dans chaque piste, en Arrange (à droite du fader, avec sa valeur), en Mix (à côté du pan, « DLY ») et en Perform (à côté du pan) ; glisser, molette, Maj pour affiner, double-clic pour 0 ms ; rien ne déborde dans la piste la plus basse d'Arrange ni dans la tranche de Mix. Pas de potard sur les retours, groupes et master | `widgets/knob.rs`, `widgets/track_header.rs`, `widgets/mixer_strip.rs`, `app/views_session.rs` |
| Visual Mix (08/12/2026) : la scène rend plus de place aux niveaux utiles (le bas, sous -40 dB jusqu'au silence, ne tient plus que dans 4 % de la hauteur) ; un point glissé tout en bas coupe toujours la piste ; repères en dB, molette, déplacement et double-clic sur le fond inchangés | `widgets/visual_mixer.rs` |
| Déposer ensemble un gros fichier et plusieurs petits sur une piste d'Arrange : les clips se suivent dans l'ordre de la sélection ; un fichier illisible parmi eux n'empêche pas les autres | `app/drop_gate.rs`, `app/update_media.rs` |
| Touche « 0 » sur un ou plusieurs clips d'Arrange sélectionnés : ils se voilent et se taisent, une seconde pression les rallume ; Ctrl+0 zoome toujours ; dans un champ de texte, « 0 » s'écrit sans rien couper | `shortcuts.rs` |
| Lecture de longue durée d'un gros projet (D&B.foniq, 327 Mo, Surge XT) en réglant le mixeur, les Réglages et le Browser pendant les auto-sauvegardes : l'interface ne se fige plus ; `ui-stalls.log` (dossier des préférences) reste vide ou dit où le thread de l'interface a attendu | `background_save.rs`, `ui_stall.rs` |
| Hybrid Synth en AD puis AR : l'éditeur d'enveloppe dessine la chute vers le silence (deux points) puis le palier plein (deux points), sans saut | `widgets/envelope_editor.rs` |
| LFO de modulateur à 2, 10 puis 30 Hz : traînée derrière le point, puis cycle entier éclairé sans point qui recule | `widgets/modulator_display.rs` |
| Vocoder et Cabinet : listes Carrier et Cabinet à la place des potards à crans, en carte large et en carte compacte (une ligne) | `widgets/picture_fx_device.rs` |
| Modèle par défaut renommé dans l'explorateur, puis redémarrage : il reste le modèle par défaut | `app/welcome.rs` |
| Saut calé sur la mesure (marqueur) pendant une Capture (F5) : il attend la mesure puis ferme la Capture | `engine_tempo.rs` |
| Tempo changé pendant la lecture (Arrange et vue Clips) avec des clips audio warpés : ils restent sur les temps jusqu'à leur nouvel étirement, sans saut à son arrivée | `playback_source.rs`, `engine_clip_tempo.rs`, `app/media_import.rs` |
| Scène en 7/8 ou 3/4 : décompte accentué à chaque mesure, prise de clip calée sur ses mesures, longueurs d'enregistrement en mesures, follow actions, piano roll ; capture (F5) vers l'Arrange qui écrit la signature puis rend la précédente | `engine_clip_record.rs`, `follow_action.rs`, `app/capture.rs` |
| Perform : l'en-tête n'a plus que la vue Clips (les Sections et les pages à 16 pads sont retirées, F1 à F3 compris) | `app/views_perform_header.rs`, `app/keyboard.rs` |
| Fichiers manquants : recherche d'un gros disque (compteur de fichiers, bouton Stop), choix entre deux fichiers du même nom | `app/missing_files.rs`, `domains/missing_files.rs` |
| Mise à jour avec des modifications : « Save and install » enregistre (Save As pour un projet sans nom) puis installe ; annuler le Save As annule l'installation | `app/update_services.rs`, `app/update_project.rs` |
| Bounce, gel ou stems d'un projet jamais enregistré : fichiers dans Documents/FONIQ/Unsaved Renders | `app/bounce.rs` |
| Multi-core processing en vrai : charge affichée et absence de craquements avec un gros projet, petits tampons (64, 128), plugins chargés hors pont (repli) et dans le pont ; réglage coupé puis remis pendant la lecture | `engine_chains.rs`, `render_pool.rs` |
| Clic droit dans Arrange dans la vraie fenêtre, avec plusieurs échelles d'interface (placement vérifié sur images, voir plus bas) | `widgets/anchored.rs` |
| Panique d'un appareil pendant la lecture : la piste se tait (si elle est calculée à part) ou la sortie se tait avec un message, sans fermer FONIQ | `engine_chains.rs`, `audio_stream/callback.rs` |
| Fenêtre Missing Files : projet dont un fichier a été déplacé, recherche automatique, « Search a folder... », « Locate... », « Apply » puis Annuler et Enregistrer | `app/missing_files.rs` |
| Visual Mix au rendu GPU : couleurs des pastilles, mire de la piste choisie | `widgets/visual_mixer.rs` |
| Perform avec un limiteur ou un plugin à latence sur le master : tempo baissé puis remis pendant la lecture, curseurs des clips et du panneau du bas | `engine_clip_tempo.rs` |
| Velocity et Humanize dans la carte MIDI Effects : jouer au clavier, enregistrer, arpège | `midi_effects.rs`, `app/midi_effect_devices.rs` |
| Export MP3 V0 et V2 : lecture dans d'autres lecteurs (le décodage par FONIQ, la durée et le débit sont vérifiés le 08/12/2026), durée affichée dans l'application | `export_encode.rs` |
| Modèles personnels : « Save as Template » (nom, « Replace »), renommage dans l'écran (Entrée, Échap), suppression, « Set default » puis redémarrage | `app/welcome.rs`, `domains/welcome.rs` |
| Aperçu au survol d'un modèle ou d'un projet récent, dont un gros projet ; flèches et Espace sans effet derrière l'écran, le piano roll compris | `app/welcome.rs`, `app/keyboard.rs` |
| Signature de scène (7/8, 3/4) : accents du métronome, départ à la mesure, compteur | `engine_clip_tempo.rs`, `engine_metronome.rs` |
| Scènes à la souris : glisser un nom pour déplacer, insérer, dupliquer, supprimer pendant la lecture, puis annuler | `app/views_session.rs`, `domains/perform/scenes.rs` |
| Groupes dans Perform : lancer et arrêter depuis leur colonne, replier, mixer ; sends PRE/POST ; touches du clavier avec un groupe replié | `app/views_session.rs`, `state/project_tracks.rs` |
| Vue Clips de Perform à la souris : lancer, arrêter, enregistrer, boucler et supprimer depuis la case ; renommer ; glisser et copier ; scènes ; « Stop all » ; titre de piste (clic, double-clic, clic droit) | `widgets/clip_slot.rs`, `app/views_session.rs` |
| Pistes de retour dans Perform : « + Return », sends A à F, renommage et « Delete Return » au clic droit (aussi dans Mix) | `app/views_session.rs`, `app/views_overlays.rs` |
| « Convert Drums / Melody to MIDI » depuis le menu d'un clip audio d'Arrange | `app/views_overlays.rs` |
| Annuler un déplacement ou un groupement de pistes avec des plugins chargés, pendant la lecture | `state/same_channels.rs`, `app/project_replay.rs` |
| Boîte « Save / Discard / Cancel » à la souris, avec la fenêtre de choix du fichier (la suite après Save est couverte par un test) | `app/update_project.rs`, `app/views_close_confirm.rs` |
| Glisser un en-tête : plusieurs pistes sélectionnées, voies d'automation ou de prises ouvertes, groupe replié, pendant la lecture avec des plugins | `app/header_drag.rs` |
| Glisser un effet dans Mix, avec un plugin, vers la fin de la chaîne ou devant l'instrument, et pendant la lecture | `app/device_drag.rs` |
| Enregistrement MIDI en overdub et en boucle, décalage réglé, piste armée relue à l'ouverture (dessin de la prise vérifié) | `app/midi_recording.rs`, `app/views_arrangement.rs` |
| Enregistrer un kit de batterie sur un dossier déjà rempli : la question native « Replace Drum Kit Files? » | `app/drum_kits.rs` |
| Settings > Shortcuts : le geste « clic qui duplique » et Échap (réassignation et Reset du glisser vérifiés) | `app/views_settings_shortcuts.rs`, `shortcuts.rs` |
| Copie : simple Ctrl + clic droit, Ctrl + glisser à gauche, plusieurs clips, d'une piste à l'autre, (Ctrl + glisser droit vérifié) | `widgets/timeline/clips/copy_drag.rs`, `leave_copies` |
| Pont des plugins : export depuis l'application avec un plugin, et un plugin vraiment lourd | `bridge/shm.rs`, `remote_instance.rs` |
| À la souris : les poignées de fondu d'un clip survolé prennent une bande de 7 px en haut de son corps, auparavant au curseur et au redimensionnement | `widgets/timeline/fade_drag.rs` |
| Éditeurs de plugins (Odin2, VIBE FM, Synth MultiBand 3) sur le bureau réel, au clavier compris | `bridge/helper.rs` |
| Première ouverture d'un éditeur isolé, qui a dépassé 20 s une fois sans se reproduire : l'attente est portée à 60 s et Xlib est préparé pour plusieurs fils | `bridge/x_errors.rs`, `GUI_OPEN_TIMEOUT` |
| Export depuis l'application : la boîte de dialogue ne s'ouvre pas sur l'affichage de vérification | `app/update.rs`, `ExportProject` |
| Coupures audio avec ton propre projet : aucune sur le projet d'essai | `stream_config.rs` |

### À l'oreille

| À vérifier | Piste |
|---|---|
| Retard de piste : 20 ms sur une piste de batterie la place derrière le kick d'une autre piste ; la piste, ses envois (avant et après le fader) et sa pré-écoute en Perform arrivent ensemble ; pas de clic en tournant le potard pendant la lecture ; l'export (mix, stems) sonne comme la lecture ; geler ou bouncer la piste ne double pas le retard | `mixer/track_delay.rs`, `engine_graph.rs`, `engine_chains.rs` |
| Aperçu d'accueil d'un projet avec clips warpés ou transposés, Sampler, Drum Rack et d'un fichier DAWproject : on les entend | `app/project_preview.rs` |
| Pré-écoute Warp d'une boucle Drum and Bass (174) et d'une boucle hip-hop (87), dans un projet à 174 puis à 90 : passer de Raw à Warp ne double ni ne divise plus la vitesse | `warp.rs` (`nearest_reading`), `state/browser_state.rs` |
| Mallets : réglage Pedal (groupe « Pedal and motor », carte plus large d'un potard) à l'oreille avec Vibes, et mappé sur la pédale d'un clavier | `mallets.rs`, `widgets/mallets_device.rs` |
| Démo « Amber Meridian » (`demo-meridian.foniq`) : à écouter ; équilibre lead, cloches et basses, niveau du master | `examples/make_meridian_demo.rs` |
| Mallets : chaque corps et les presets à l'oreille ; points des graphes Modes et Decay à la souris ; presser et glisser sur Strike | `mallets.rs`, `widgets/mallets_display.rs` |
| Granular Synth (nouveau, 09/12/2026) : chaque source à l'oreille, les 14 presets, Scan et Reverse, glisser sur les affichages Source (Position et Spray), Grain (Skew et Window), Filter et sur les deux enveloppes ; carte vue en image à quatre largeurs (rendu logiciel), pas dans la vraie fenêtre | `granular.rs`, `granular_voice.rs`, `granular_source.rs`, `widgets/granular_device.rs`, `widgets/granular_display.rs` |
| Démos Exotic Trap « Midnight Bazaar » et « Golden Minaret » (nouveau, 09/12/2026) : à écouter ; équilibre 808, grosse caisse, hats et mélodie, glisses de l'808, le pont, la fin ; comparer au genre du mix de référence | oreille |
| Hauteur de la barre vélocité / chance / répétition (nouveau, 09/12/2026) : glisser son bord haut, les trois onglets, la hauteur retrouvée après un redémarrage, un rack bas | souris |
| Scope des Parametric EQ, Multiband Dynamics et Duck sur l'arrange (nouveau, 09/12/2026) : le bouton de l'en-tête, glisser les points sur le grand tracé, la carte du bas qui reste utilisable, la fermeture par le bouton de la carte | souris |
| Hybrid Synth (nouveau, 04/12/2026) : chaque oscillateur et chaque filtre à l'oreille, les 14 presets, Mono et Legato avec Glide au clavier, glisser sur les affichages Oscillator et Filter et sur les deux enveloppes ; carte refaite façon Polymer (modules côte à côte, onglets en largeur moyenne et compacte) vue dans la vraie fenêtre le 04/12/2026 (carte large, glisser sur Oscillator) ; reste à écouter et à voir aux largeurs moyenne et compacte dans l'application | `hybrid.rs`, `hybrid_voice.rs`, `widgets/hybrid_device.rs`, `widgets/hybrid_display.rs` |
| Nouveaux réglages à l'oreille : Position, Brightness et Fine du Plucked String ; Kick Pitch, Kick Click, Snare Tone et Hat Tone d'Analog Drums | `plucked.rs`, `analog_drums.rs` |
| Separate Stems to New Tracks (clic droit sur un clip audio) : à l'oreille sur de vrais morceaux (durée mesurée, voir plus bas) | `foniq-dsp/src/stems.rs`, `app/stems.rs` |
| Vocoder (voix + scie, bruit, sidechain), Cabinet (cinq baffles, micro, distance), Vinyl (craquements à l'arrêt et en lecture) : à l'oreille | `vocoder.rs`, `cabinet.rs`, `vinyl.rs` |
| Tempo changé pendant la lecture de clips (scène, saisie, Tap) : à l'oreille, avec MIDI, audio warpé, métronome, follow actions et plugins synchronisés | `engine_clip_tempo.rs` |
| Poignée d'étirement d'Arrange : résultat à l'oreille, et gêne éventuelle avec le redimensionnement du bord droit (prise à la souris vérifiée) | `widgets/timeline/stretch_handle.rs` |
| Écoute des six modèles (Complex, Complex Pro, Beats, Tones, Texture, Re-Pitch) à 50, 150 et 200 %, seuls et avec une transposition | `foniq-dsp/src/stretch_modes.rs` |
| Quantification audio d'un clip bouclé, inversé ou warpé : résultat à l'oreille ; « Re-warp all » avec des clips du lanceur, puis un seul Annuler | `app/audio_tasks.rs`, `app/media_import.rs` |
| Écoute du Maximizer avec Density ; crête vraie et LRA comparées à `ebur128` de ffmpeg ; étiquettes relues par un lecteur du commerce | `maximizer.rs`, `loudness.rs`, `export_tags.rs` |
| Timestretch : écoute à 50, 150 et 200 % (batterie et voix), champ « STRETCH % » et boutons « :2 » et « ×2 » dans la rangée Warp | `app/views_audio_clip.rs`, `warp.rs` |
| Écoute de Duck, calé sur le temps et déclenché par sidechain, en lecture et à l'export | `foniq-dsp/src/duck.rs` |
| Nombre de périodes de la sortie à l'oreille, à 1 et petit tampon | `stream_config.rs` |
| Saut vers un repère calé sur la mesure : à l'oreille, avec une automation de tempo et une boucle | `engine_tempo.rs` |
| Dither « Shaped » à l'écoute | `export_encode.rs` |
| Spyglass à l'oreille et comparé à un autre analyseur ; témoins d'écrêtage avec un vrai signal d'entrée et sur la barre de contrôle | `spyglass.rs`, `widgets/level_meter.rs` |

### Avec du matériel réel (clavier MIDI, entrée audio, AZERTY, pavé tactile, contrôleur)

| À vérifier | Piste |
|---|---|
| Clavier MIDI sur un plugin d'instrument (Surge XT en CLAP puis en VST3, Odin2) : la molette de pitch plie la note et revient au centre, la molette de modulation et l'aftertouch font ce que le preset leur donne ; Panic remet tout au repos ; passer à une autre piste laisse la première au repos | `domains/hardware_keys.rs`, `clap_host/instance.rs`, `vst3_host/instance.rs` |
| Molette sur le BPM (souris et pavé tactile), noms tournés des cartes repliées, carte MIDI Effects repliée | `app/views_transport.rs`, `widgets/device_chrome.rs` |
| Décompte : à l'oreille, avec une prise audio puis MIDI, à différents tampons ; Stop pendant le décompte ; calage de la prise audio sur la mesure | `engine_count_in.rs`, `audio_input.rs` |
| Clavier d'ordinateur sur un vrai AZERTY : octave et vélocité ; molette de modulation et aftertouch sur un vrai clavier | `app/computer_keyboard.rs`, `pitch_bend.rs` |
| Enregistrement MIDI avec un vrai clavier : calage des notes à l'oreille et à différents tampons, boucle, pédale, débranchement puis rebranchement | `app/midi_recording.rs`, `midi_ports.rs` |
| Écoute des glissements de fader, de send et du fondu de solo ; reprise d'une automation avec un contrôleur MIDI | `mixer/glide.rs`, `app/automation_takeover.rs` |
| Pas à pas avec un contrôleur MIDI, écoute de la probabilité et des répétitions | Fonctions du 27/11/2026 |
| Forme d'onde d'un enregistrement en boucle (demande une entrée audio) | `domains/audio_recording.rs` |
| Saisie pas à pas au clavier d'un vrai AZERTY ; voies CHA et REP à la souris | `app/step_input.rs`, `velocity_lane.rs` |
| Pont : priorité temps réel donnée par rtkit sur un poste sans droit direct ; paramètres bougés dans un éditeur CLAP et VST3 ; plugin CLAP qui s'endort et se réveille | `bridge/helper.rs`, `clap_host/instance.rs` |
| Molette sur les voies d'Arrange avec un pavé tactile ; cinq vues de Spyglass dans les thèmes clairs | `clips.rs`, `spyglass_device.rs` |

### Autres systèmes, plugins du commerce, paquets publiés et GitHub

| À vérifier | Piste |
|---|---|
| Réglages > Audio sous Linux, projet de synthés et de plugins sans audio : passer de 44,1 à 48 puis 96 kHz, relancer la lecture, le son revient à chaque fréquence ; idem avec le mixeur ouvert sous Arrange en plein écran, toutes les tranches visibles sans défilement | `app/project_sample_rate.rs`, `app/views_mixer.rs` |
| Mise à jour depuis l'application : bouton « Install » de l'avis, avec l'installateur Windows, la version portable, l'AppImage, l'archive Linux et l'image macOS ; « Restart now » ; fichiers `.old` effacés au démarrage suivant. Demande une version publiée avec `SHA256SUMS.txt` | `update_install.rs` |
| Réglages > Stems avec le vrai export HT-Demucs (lien dans `SEPARATEUR_STEMS.md`) : « Choose… », puis Separate Stems sur un vrai morceau : qualité à l'oreille, durée, mémoire ; paquets publiés avec `foniq-stem-worker` sous Windows, Linux et macOS | `app/stem_model.rs`, `foniq-stem-worker` |
| Pièce jointe `windows-crash-dumps` : jamais produite, les tests Windows n'ayant pas replanté | `.github/workflows/ci.yml` |
| Export DAWproject d'un projet avec warp, étirement, fondus et inversion, relu par Bitwig ; export MIDI avec tempo automatisé et changement de mesure relu par un autre logiciel | `dawproject.rs`, `app/daw_export.rs`, `midi_file.rs` |
| Dossiers de plugins : ajouter puis retirer un dossier dans l'application (scan et chargement d'un VST3 en un seul fichier vérifiés hors interface) | `app/plugins.rs`, `scanner.rs` |
| Tests macOS sur GitHub après la correction des deux tests de molette (30/11/2026), reproduite sous Windows en simulant le modificateur de macOS | `widgets/timeline/minimap_tests.rs`, `app/wheel_zoom_view_tests.rs` |
| macOS : les images de la v0.8.1 sont construites ; les installer et lancer l'application sur un Mac | `release.yml` |
| Option « One extra buffer » avec un plugin lourd du commerce, et repos d'un VST3 du commerce, éditeur ouvert et fermé | `bridge/pipeline.rs`, `vst3_host/sleep.rs` |
| Pont des plugins sous macOS : l'attente interroge toujours la mémoire par petites siestes ; sa charge n'y a pas été mesurée. Sous Linux, le passage de `wait.rs` à `Signal` n'est pas compilé sur ce poste | `bridge/wait.rs` |
| Kickstart 2 isolé, dans l'application, à ton réglage de tampon : charge affichée avec la correction | `bridge/wait_windows.rs` |
| Sortie audio sous Windows et macOS avec la copie de CPAL (non modifiée pour eux) | `third_party/cpal-alsa` |
| Export DAWproject (repères, tempo, signatures) relu par Bitwig ; export des scènes et des clips Perform (`<Scenes>`/`ClipSlot`) relu par Bitwig ou Live | `dawproject.rs` |
| Éditeurs GTK (XEmbed) hors isolation (corrigés dans le pont) : aucun plugin GTK installé pour l'essai | `xembed.rs` |
| Redimensionnement demandé par un plugin CLAP dans le pont : aucun plugin installé ne le demande | `bridge/helper.rs` |
| Messages d'erreur du pont sous Windows ; compilation de LAME, isolation et rappels de descripteurs CLAP sous macOS | `Cargo.toml`, `bridge/`, `clap_host/host_impl.rs` |

### Vérifié par vous le 17/12/2026

Triage du 17/12/2026 : les lignes que vous avez essayées dans la vraie fenêtre, à l'oreille ou sur des paquets, retirées de « À corriger » et de « À vérifier ». Une ligne dont la vérification a montré un défaut est passée dans « À corriger ».

| Vérification | Résultat |
|---|---|
| Settings > Audio : la description de « Multi-core processing » a de grands blancs au milieu des phrases (corrigé le 10/12/2026) | OK |
| 17/12/2026 (Grid, familles et câbles) : les sept familles de la barre « Add » ouvrent leur liste sous le pointeur (bouton en haut de l'éditeur, fenêtre petite et grande) ; ajouter un module à gauche et au-dessus des premiers (déplacer, « Fit », sauvegarder, rouvrir) ; cliquer un câble puis Suppr (et Retour arrière) le retire, un clic dans le vide le désélectionne ; la touche se change dans Réglages → Raccourcis → Grid ; ADSR et Split dans un patch réel, à l'oreille. | OK |
| 11/12/2026 (Grid, habillage) : modules, câbles et fond dans l'éditeur (thèmes clairs compris) ; carte large de l'instrument à plusieurs largeurs et hauteurs de panneau ; clic sur la miniature ; Glide et enveloppe de pitch à l'oreille ; queue d'un Delay après la note ; Suppr sur un clip d'automation. Le rendu n'a été vu qu'en images hors fenêtre. | OK |
| 11/12/2026 (Grid, 8e passe) : la carte « Grid » et son bouton ; l'éditeur par-dessus Arrange et Session (tirer un câble, débrancher une entrée, glisser une valeur, les trois points de l'enveloppe, déplacer un module, faire glisser le fond, Échap) ; son et clics à la reconstruction, à l'oreille ; liste des pistes qui défile sous un en-tête glissé au bord ; aide au survol (écran d'accueil, Réglages > Raccourcis). | OK |
| 11/12/2026 (après compilation) : hauteur de l'en-tête du panneau de détail (Clip, Devices, Visual Mix) ; panneau d'un clip audio au plus bas (le plancher est passé de 430 à 410 px) ; courbe d'un LFO en Perform. | OK |
| 10/12/2026 : barre de contrôle sans Swing (une rangée vers 1554 et 1690 px) ; un projet enregistré avec un Swing de projet différent de 50 % le garde sans réglage pour le changer. | OK |
| Wavetable (10/12/2026) : scopes OSC A et OSC B en relief comme l'image fournie ; glisser en diagonale dans un scope règle Position sans saut, une seule étape d'annulation ; les sept nouvelles tables à l'oreille | OK |
| Lancer FONIQ par `cargo run --release` (sans `foniq-plugin-bridge` à côté) et charger Surge XT : `ps` montre un processus `foniq --plugin-bridge` ; le tuer laisse FONIQ ouvert, la piste se tait et le dit | OK |
| Barre de contrôle compacte entre 1590 et 1726 px de large (pas de temps écoulé, boutons Click et Map plus étroits ; seuils relevés le 15/12/2026 pour le bouton Follow) : rien ne se touche ni ne déborde, police du système comprise | OK |
| Piano roll : le nom de chaque touche, lisible sur les touches noires, à plusieurs zooms et échelles d'interface (le texte des touches noires a été éclairci le 08/12/2026 sur votre demande : `black_key_label`, à revoir à l'œil) | OK |
| Transport arrêté : charge CPU affichée avec un gros projet de reverbs et d'amplis, au repos après 4 s ; reprise de la lecture sans trou ni clic ; queue d'un delay lent qui continue après l'arrêt | OK |
| Écran d'accueil : bouton Listen d'un modèle et d'un projet récent (gros projet compris), arrêt en quittant l'écran ou en ouvrant autre chose, dessin des clips par piste, aperçu d'un fichier DAWproject | OK |
| Stems : barre « Stems » et bouton Cancel dans la barre du bas pendant une séparation (intégrée et modèle ONNX), annulation en cours de modèle, aucun fichier laissé ; clip à 4 ou 6 canaux | OK |
| Points à la souris : enveloppe et coupure du Plucked String, barres Decay d'Analog Drums ; une étape d'annulation par geste | OK |
| Points à la souris ajoutés le 03/12/2026 : enveloppes de Subtractive, Wavetable, FM et Sampler (aussi dans un pad de Drum Rack), coupure de leurs filtres, Size et Pre-delay de la Reverb, Feedback du Delay ; une étape d'annulation par geste, curseur main | OK |
| Cartes Vocoder, Cabinet et Vinyl : dessins à la souris et au rendu GPU (le disque tourne pendant la lecture), carte Plucked String | OK |
| Mix > Visual Mix : glisser les pastilles, double-clic, Échap, Annuler ; fenêtre étroite | OK |
| Écran d'accueil : affichage au démarrage, à l'ouverture d'un fichier par l'explorateur et par File > New Project, chaque modèle (son des retours compris), projets récents, « Open a project... », « Show at startup », Échap | OK |
| Petite fenêtre : rangées visibles, mixeur compact, hauteur du panneau du bas (vu sur des images à 1280 × 760) | OK |
| Mini-mixeur de Perform : fader, panoramique et sends à la souris, activateur, Solo, armement d'une piste audio et MIDI, pendant la lecture ; bouton « Mixer », réglage de la hauteur par le bord haut, hauteur retrouvée au redémarrage, petite fenêtre | OK |
| Affichage logiciel dans une vraie fenêtre, après la correction de la découpe (vérifié sur des images) | OK |
| Vue Clips avec beaucoup de pistes (flèches), et lisibilité dans les autres thèmes (Charcoal et Porcelain vus sur images) | OK |
| Hauteur d'une voie d'automation à la souris dans l'éditeur de clip (Arrange vérifié) | OK |
| `.foniq` : enregistrer, rouvrir et rouvrir un ancien `.fon` par les boîtes de fichiers (les tests de `foniq-project` passent le 08/12/2026 ; reste les boîtes de dialogue) | OK |
| Clic droit « Add Audio/MIDI Track » sur une voie de prises | OK |
| Bouton « TIMESTRETCH » : clip bouclé, inversé ou avec des marqueurs de warp ; liste des modèles (repère vérifié sur un clip simple) | OK |
| Charge avec la démo Drum and Bass sur le bureau réel : avant le repos des cinq derniers effets, 48 % affichés sur le drop et 63 % d'un cœur pour le fil de l'interface en affichage logiciel ; ni la charge ni la part de l'interface n'ont été remesurées | OK |
| Souffle sous Linux après la lecture : disparu avec un Echo usé (Wear) ? Sinon, noter les appareils du projet | OK |
| FONIQ 0.9.0 : installer chaque paquet publié et lancer l'application (scan et plugins isolés compris, avec les nouveaux noms d'exécutables) | Obsolète : retiré de la liste |
| Passage d'une version installée à la 0.9.0 sous Windows (anciens programmes et raccourcis retirés) et Linux (`.deb` `foniq` remplaçant l'ancien paquet) | Obsolète : retiré de la liste |
| Paquets à la prochaine publication : `cargo deb`, AppImage, installateur et image macOS | OK |

### Vérifié le 08/12/2026 (sans l'application)

Par tests et mesures hors fenêtre, sur le poste Windows, sans rien écouter. Les
tests des crates `foniq-core`, `foniq-dsp`, `foniq-engine`, `foniq-instruments`,
`foniq-audio-io`, `foniq-project` et `foniq-ui` passent tous.

| Vérification | Résultat |
|---|---|
| Export MP3 V0, V2, 320 et 128 kbit/s : 20 s d'un a cappella réel (44,1 kHz, stéréo), relus par le décodeur de FONIQ | Relus sans erreur, 2 canaux, 44,1 kHz, 20,010 s ; débit moyen 225 (V0), 171 (V2), 320 et 128 kbit/s ; rapport signal sur erreur 34,2, 28,6, 41,4 et 20,7 dB ; valeurs finies. Le fichier relu est en retard de 2 257 images (51 ms) : le décodeur n'a pas de balise de lecture sans trou pour l'ôter |
| Vocoder : niveau de chaque bande sur le même a cappella, 12 s | Les 16 bandes bougent à chaque mesure, de -37 à -8 dB, rien ne sature, valeurs finies avec le bruit et la scie |
| F1 à F3 dans Perform | Aucune ne choisit plus de page Track Mutes ou Instrument (test `function_keys_no_longer_switch_to_the_removed_perform_pages`) |
| Fondu enchaîné des prises, signature des sommes de version, anticipation du Transient Shaper, texte des touches noires du piano roll | Tests écrits et passés (voir le chapitre 5, 08/12/2026) ; restent à voir ou à entendre dans l'application |

### Vérifié par vous le 08/12/2026

| Vérification | Résultat |
|---|---|
| Arrange : une barre de défilement sous la règle du temps suit le zoom, sa poignée se glisse, un clic à côté la recentre ; les barres horizontales du mixeur, du lanceur de clips, de la chaîne d'appareils et de l'éditeur audio sont un peu plus épaisses | OK |
| Pré-écoute du Browser : changer d'échantillon pendant qu'un autre joue repart du début du nouveau ; un gros WAV à 44,1 kHz sur un moteur à 48 kHz démarre tout de suite et ne s'arrête pas après 3 s ; cliquer un MP3 de plusieurs minutes démarre presque au clic ; passer d'un fichier à l'autre aux flèches est instantané une fois le suivant décodé ; Stop pendant le chargement ne fait rien jouer ensuite | OK |
| Éditeur audio du rack : zoomer sur un clip fait apparaître la barre de défilement en bas, sa poignée se glisse et le défilement suit ; PITCH sur une voix chantée : glisser une barre d'un demi-ton, double clic, Maj + clic, annuler (Ctrl+Z) rend l'ancien son ; enregistrer, rouvrir : PITCH est toujours allumé ; même chose sur un clip de Perform | OK |
| Points à la souris ajoutés le 03/12/2026 (dans la vraie fenêtre) : Phaser (Centre, Feedback, Depth), Echo (Feedback), Auto-Pan (creux : Depth et Offset), Drive (coude et Output), Limiter (Ceiling), Duck (Amount, Length), Bitcrush (SR Reduce et Bits), Chorus et Flanger (Delay, Depth), Pitch Shifter, Ring Modulator, Frequency Shifter, Tape, Exciter, Microshift, Vocoder (Low, High, Formant), Position de Wavetable ; une étape d'annulation par geste, curseur main | OK |
| Double-clic sur un clip d'Arrange avec le panneau du bas masqué : son éditeur revient | OK |
| Barre du bas : les deux boutons à droite de l'aide (éditeur et rack, console) dans la vraie fenêtre, à plusieurs tailles ; console sous l'Arrange avec beaucoup de pistes ; choix gardé au redémarrage | OK |
| Plein écran : bouton en haut à droite et F11 sous Windows, macOS (espace plein écran) et Linux ; l'icône suit une sortie par le système (Échap ou bouton vert sous macOS) au prochain clic | OK |
| Visual Mix : molette pour zoomer, glisser le fond pour se déplacer, double-clic pour tout revoir | OK |
| Clips d'automation dans Arrange : Maj + glisser en haut d'une voie, déplacer, répéter, supprimer | OK |
| Écoute de Tape, Exciter, Microshift, Maximizer et Analog Drums ; cartes Duck et Maximizer en thème clair ; loudness affichée pendant la lecture d'un vrai morceau | OK |
| En thème sombre, le texte clair paraît un peu plus fin et les voiles transparents plus faibles : à juger sur un écran réel | OK |
| Écoute de la démo Drum and Bass `demo-dnb.foniq` : mesurée, jamais écoutée | OK |

### Vérifié par vous le 02/12/2026

| Vérification | Résultat |
|---|---|
| Visual Mix : déplacement à l'appui de la molette, raccourci modifiable | OK |
| Effect Rack : racks enregistrés, Browser > FX, Annuler | OK |
| Browser > Library > Samples : dossiers, écoute, glisser | OK, mais pas aligné : corrigé le 02/12/2026 (voir l'historique) |
| Démos « Northern Signal » et « Black Furnace » | OK |
| Export WAV avec titre et artiste | OK |

### Vérifié le 02/12/2026

Sans l'application ouverte : images rendues hors écran, tests qui pilotent
l'application par ses messages, mesures. Rien n'a été écouté.

| Vérification | Résultat |
|---|---|
| Menu du clic droit en bas à droite, au milieu et au bord droit, avec une taille de fenêtre gardée fausse (3000 × 2000) | Sous le pointeur, au-dessus en bas de fenêtre, toujours dans la fenêtre, à 4 px du bord |
| Browser, Library : Samples, Instruments, FX, Plugins et ses deux sous-catégories, dossiers de Samples ouverts (rendu à 200 %) | Alignés ; Samples a désormais sa flèche comme les dossiers |
| Projet enregistré en Arrange, Mix ou Perform puis rouvert | Rouvert dans sa vue (test de bout en bout) |
| Missing Files : Apply, puis Annuler, Enregistrer et rouvrir | Les clips restent reliés ; le projet rouvert n'a plus de fichier manquant (test) |
| Tous les presets d'usine des instruments (trois notes, 2 s tenues, 2 s de fin) et des effets (son et bruit à -12 dBFS) | Aucun muet, aucune crête au-delà de +12 dBFS, aucune valeur non numérique (test) |
| Séparation en stems : trois minutes de stéréo | 8,1 s en version optimisée, hors du fil de l'interface |
| Séparation en stems : chanson aux stems connus | Rapport signal sur distorsion moyen de 1,6 dB à 2,6 dB, chaque stem amélioré (test) |
| Cartes Mallets, Plucked String et Analog Drums (rendu à 2400 × 1000) | Conformes à la charte : graphes, points, groupes de potards, rien ne déborde |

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
| Reprise des réglages : ancien dossier de `%APPDATA%` et `%APPDATA%\foniq` | Copiés (`plugins.json` identique) |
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
| Anciens réglages dans l'ancien dossier de `.config` seulement | Copiés vers `.config/foniq` (thème et projets récents repris) |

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

### Engine : valeurs non finies (20/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Un NaN ou un infini envoyé à l'engine (gain, pan, délai, envoi, réglage d'effet, d'instrument ou de pad, tempo, pitch bend, modulation, geste d'automation, bornes de clip de notes) est refusé : la valeur reste ce qu'elle était. Dans les données qui voyagent avec un tas (`AddClip`, `QueueClips`, `QueueScene`, notes, voies d'automation), il est lu comme neutre (gain 0, durée 0, tempo absent) ou, pour un point d'automation, le point est retiré. Les points d'une voie remis dans le désordre sont triés à la préparation | `foniq-engine/src/commands.rs` (`has_non_finite_number`, `clean_non_finite_payload`), `clip_insertion.rs`, `playback_source.rs` | Corrigé le 20/12/2026 ; couvert par `tests/non_finite_commands.rs` et le fuzz `command_fuzz.rs` (3 000 graines). Les autres nombres d'un `AddClip` n'ont pas besoin de filtre : fondus et marqueurs sont des entiers, l'enveloppe de gain borne ses points à la construction (vérifié le 29/12/2026). `SetModulator` et `SetModulationLink` le sont depuis le 26/12/2026 |

### Interface : messages hostiles (20/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Un NaN ou un infini dans un message d'édition (gain, pan, envoi, tempo, note, paramètre d'effet ou d'instrument, position ou durée de clip, boucle, saut) donnait un projet sauvegardé qui ne se recharge plus (« invalid type: null ») ou un tempo NaN. Le routeur (`update_policy::carries_non_finite_number`) ignore ces messages ; `set_bpm`, `add_notes` et les curseurs de piste ont aussi leur garde (un « nan » tapé dans le champ du tempo) | `app/update_policy.rs`, `domains/transport.rs`, `domains/piano_roll.rs` | Corrigé le 20/12/2026 (fuzz `message_fuzz_tests.rs`) |
| Un clic sur une piste ou un clip dont la piste vient d'être supprimée sélectionnait une piste absente du projet. Il ne sélectionne plus rien | `domains/arrangement/` | Corrigé le 20/12/2026 |
| Un clip de notes ne dépasse plus 16 384 temps (créer, déplacer, dupliquer, coller) : au-delà il était déplacé au rechargement. Les clips audio ne sont pas bornés à l'édition | `domains/arrangement/` | Limite levée le 26/12/2026 |

### Fichiers audio et MIDI abîmés (20/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Un WAV en virgule flottante qui contient un NaN, un infini ou une valeur démesurée (3e38) donnait des échantillons non finis, puis du bruit dans tout le mix après le changement de taux. Le décodeur met les non-finis à 0 et borne à ±1e4 (80 dB au-dessus de la pleine échelle) | `foniq-audio-io/src/file_io.rs` | Corrigé le 20/12/2026 (fuzz `damaged_audio.rs`) |
| Un fichier qui se déclare à quelques hertz (WAV à 1 Hz) était étiré ×48 000 pour atteindre le taux du projet : 45 s de calcul et des centaines de millions d'images. `resample_audio` refuse maintenant un étirement de plus de 64 fois ou plus de 345,6 millions d'images par canal | `foniq-audio-io/src/file_io.rs` | Corrigé le 20/12/2026 |
| Le décodeur audio (Symphonia) panique sur certains en-têtes abîmés (370 sur 30 000 fichiers) ; `contained` l'attrape et refuse le fichier. Le test compte ces paniques sans les faire échouer | `foniq-audio-io/src/file_io.rs` | Limite connue (bibliothèque) |
| La lecture MIDI (`MidiFile::read`) n'a rien donné sur 300 000 fichiers abîmés : lue avec des notes saines, ou refusée | `foniq-core/src/midi_file.rs` | Vérifié le 20/12/2026 |

### Ouverture d'autres formats et générateur (21/12/2026)

Les importeurs sont maintenant une crate par format (`foniq-als`, `foniq-dawproject`, `foniq-midi-project`, `foniq-flp`, `foniq-xml`) ; `als.rs` ci-dessous est `crates/foniq-als/src/lib.rs`.

| Effet | Piste | Statut |
|---|---|---|
| `.flp` : seuls l'en-tête, la version, le titre et le tempo sont lus ; aucun vrai fichier FL Studio n'a été essayé, et Ouvrir ne propose pas `.flp` | `crates/foniq-flp` | Limite connue |
| Un Live Set (`.als`) s'ouvre comme un nouveau projet non enregistré : tempo, première signature, pistes MIDI, audio, groupes et retours (nom, couleur, volume, pan, coupure, solo depuis le 22/12/2026), clips MIDI de l'Arrange (notes, boucle, marqueur de départ). Les clips audio et les clips de la vue Session ne sont pas repris ; les appareils et les automations non plus : le message d'ouverture les compte (appareils et automations depuis le 29/12/2026). Envois vers les retours et warp non repris | `foniq-als/src/lib.rs` | Limite connue |
| Les pistes d'un Live Set rejoignent leur groupe (imbrication comprise), même listé après elles, et le solo est lu ; une boucle de groupes est refusée. Non essayé avec un vrai fichier de Live | `crates/foniq-als` | Limite levée le 26/12/2026 (tests) |
| Un fichier MIDI s'ouvre comme un projet : une piste MIDI et un clip par piste du fichier (batterie → Drum Rack, sinon synthé soustractif), au tempo du fichier, clip arrondi à la mesure. Depuis le 22/12/2026 les signatures du fichier sont reprises (un changement au milieu d'une mesure va à la barre la plus proche). Depuis le 29/12/2026 les changements de tempo deviennent une voie de tempo en paliers, bornée de 40 à 240 BPM (comme toute voie de tempo, elle interdit enregistrement audio, freeze et bounce). Un fichier lâché dans un projet ouvert ne change pas son tempo | `foniq-midi-project/src/lib.rs` | Limite réduite le 29/12/2026 |
| Le générateur (menu du clip MIDI : « Generate melody », « Generate bass line ») remplace les notes du clip par une mélodie ou une ligne de basse dans la gamme du clip, sinon dans la tonalité du projet, sinon do mineur. Chaque demande est une nouvelle version, annulable d'un pas. Densité fixe (0,55). La mesure suit la signature à l'endroit du clip depuis le 29/12/2026 (celle du début du clip vaut pour tout le clip) | `foniq-core/src/melody_generator.rs`, `domains/piano_roll_helpers.rs` | Limite connue |

### Petits fichiers d'utilisateur abîmés (20/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Un nombre trop grand pour son champ (1e308 dans un `f32`) se lit comme un infini, s'enregistre comme `null` et ne se relit plus. Les préférences revenaient alors aux valeurs par défaut au démarrage suivant, un thème `.vzt` ou un rack `.foniqrack` ne se rouvrait plus. Les préférences gardent maintenant chaque valeur qui se relit (`UiSettings::reloads`), un thème (`themes::read_theme`) ou un rack hors limites est refusé avec un message | `ui_settings.rs`, `themes.rs`, `domains/rack_presets.rs` | Corrigé le 20/12/2026 (fuzz `user_files_fuzz_tests.rs`) |
| Les patchs Grid, les kits de batterie, la liste des plugins et le dépôt d'un fichier MIDI sur la ligne de temps (clips planifiés de longueur finie et positive, dans les deux dispositions et trois mesures) n'ont rien donné sur 30 000 graines | `app/grid_presets.rs`, `app/drum_kits.rs`, `foniq-plugin-host/src/settings.rs` | Vérifié le 20/12/2026 |
| Les raccourcis enregistrés dans les préférences (lus, cherchés touche par touche, réassignés, réenregistrés), les sommes et la signature d'une mise à jour, et un paquet zip abîmé installé sur un dossier portable n'ont rien donné sur 30 000 graines. Un paquet refusé laisse `foniq.exe` et les projets de l'utilisateur intacts et ne laisse pas de dossier `.foniq-update` | `shortcuts.rs`, `update_install.rs` | Vérifié le 21/12/2026 (fuzz `user_files_fuzz_tests.rs`) |
| Un `.als` (Ableton Live) et un `.mid` ouverts depuis Ouvrir, abîmés par octets, par valeurs ou en gzip coupé, n'ont rien donné sur 20 000 et 50 000 graines (`foniq-project/tests/damaged_files.rs`) | `als.rs`, `midi_project.rs` | Vérifié le 21/12/2026 |
| Non fuzzés : les échanges avec les plugins externes, l'installation d'un `.tar.gz`, d'un `.dmg` ou d'un AppImage (elles lancent `tar`, `hdiutil`), le téléchargement lui-même. SoundFont et SFZ ne sont pas pris en charge par Foniq : rien à fuzzer | | Limite connue |

### The Grid (11/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Split sépare un signal stéréo en gauche, droite et milieu, Merge les ressoude (chaque côté prend le milieu du signal câblé) ; ni l'un ni l'autre ne duplique un signal (une sortie peut déjà alimenter plusieurs entrées). L'ADSR est l'Envelope sans courbe (mêmes réglages, même comportement) | `foniq-core/src/grid.rs`, `grid_voice.rs` | Limite connue (17/12/2026) |
| Les réglages des modules ne s'automatisent pas, ne se modulent pas et ne se mappent pas en MIDI ; seuls les réglages de la carte (Pitch, Glide, enveloppe de pitch, Volume… pour l'instrument ; Mix et Output pour l'effet) sont ordinaires | `foniq-core/src/grid.rs` | Limite réduite le 11/12/2026 (écart avec Bitwig) |
| Pas de boucle de câbles (un câble qui en ferait une est refusé), 64 modules au plus (32 jusqu'au 12/12/2026 ; une version plus ancienne ne garde que les 32 premiers), aucune modulation vers un autre appareil. Le module Steps (4 pas, avancés par l'entrée Clock) est un séquenceur minimal : ni longueur réglable, ni calage sur le tempo | `foniq-core/src/grid.rs`, `grid_voice.rs` | Limite réduite le 12/12/2026 |
| Changer le câblage reconstruit l'appareil : les notes tenues et les queues de delay sont coupées. Depuis le 11/12/2026 la queue d'un Delay de l'instrument sonne après la note (20 s au plus), si chaque oscillateur passe par un Amp piloté par une enveloppe ; sinon la voix est coupée au relâchement | `domains/grid.rs`, `foniq-instruments/src/grid.rs` | Limite connue |
| La vue de chaque patch est gardée le temps de la session, pas dans le projet. Au pavé tactile, deux doigts déplacent et Ctrl (Cmd) + défilement zoome ; pas de pincement | `widgets/grid_editor.rs` | Limite réduite le 12/12/2026 (non vu) |
| Sampler de Grid : l'échantillon se choisit par la boîte de dialogue seulement (pas de glisser-déposer depuis le navigateur), pas de fin réglable ; un fichier disparu laisse le module muet ; depuis le 29/12/2026 il figure dans « Missing Files » et peut être relié. Depuis le 12/12/2026 la boucle se fond sur 10 ms et les lectures transposées vers l'aigu moyennent les images sautées (8 au plus) : le repliement est réduit, pas supprimé | `foniq-core/src/grid_voice.rs`, `widgets/grid_editor.rs` | Limite réduite le 12/12/2026 (écart avec Bitwig) |
| Wavetable de Grid : les tables intégrées seulement, pas d'import ni d'unisson | `foniq-core/src/wavetables.rs` | Limite connue (écart avec Bitwig) |
| Les patchs de Grid s'enregistrent et se chargent par des fichiers (« Save Patch », « Load Patch »), pas depuis le navigateur ni le menu des presets ; un patch ne garde que le chemin de ses échantillons. Ni Grid ni Grid FX ne vont dans un rack | `app/grid_presets.rs` | Limite réduite le 13/12/2026 (non essayé à la souris) |

### Sortie MIDI vers du matériel (16/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Jamais essayée sur un synthétiseur, une boîte à rythmes ni un logiciel réel : seuls les messages écrits par le moteur sont testés (octets, positions, arrêt, changement de port) | `engine_midi_out.rs`, `midi_output.rs` | À vérifier |
| La gigue n'est pas mesurée : un fil d'envoi réveille chaque message à son heure (`timeBeginPeriod(1)` sous Windows), mais le pilote MIDI ajoute la sienne ; une horloge à 24 par temps y est la plus sensible. Un message en retard de plus de 2 s est jeté | `foniq-audio-io/src/midi_output.rs` | Limite connue |
| Le MIDI part avec le bloc audio qui le contient : il est en avance d'un tampon sur le son qui sort de la carte. « Output delay » (0 à 200 ms, à la main) le rattrape ; la latence de la carte n'est pas lue | `app/midi_out.rs` | Limite connue |
| Le tempo qui change dans un bloc est pris linéaire entre les deux bouts du bloc (64 images au plus en automation) pour placer les pulsations de l'horloge | `engine_midi_out.rs` | Limite connue |
| Aucune horloge à l'arrêt (ni en attente) : un appareil qui veut des pulsations avant Start n'en reçoit pas. Depuis le 17/12/2026, un appareil arrêté reçoit un Song Position quand la tête de lecture bouge (une fois par déplacement, jamais pour le seul fait d'être ouvert) | `foniq-core/src/midi_sync.rs` | Limite réduite le 17/12/2026 (non essayée sur un appareil) |
| La sortie suit la tête de lecture d'Arrange ou de Perform ; pendant un décompte d'enregistrement rien ne part (ni Start ni pulsation) ; le Start arrive avec la prise (test `a_count_in_sends_nothing_and_the_start_comes_with_the_take`, 17/12/2026) | `engine_process_block.rs` | Limite levée le 17/12/2026 (non essayée sur un appareil) |
| Les notes d'une piste sortent avec leur vélocité et leur hauteur ; depuis le 29/12/2026 la molette de hauteur, la molette de modulation et l'aftertouch de canal écrits dans les clips partent aussi. Pas les gestes joués en direct au clavier, ni les autres contrôleurs, ni le changement de programme, ni la sélection de banque. Pas de réception de l'horloge (Foniq ne suit pas un maître externe) ni de MTC en entrée | `engine_midi_out.rs` | Limite réduite le 29/12/2026 (non essayé sur du matériel) |
| Huit sorties au plus ; le nom d'un port est celui du système : un périphérique rebranché sous un autre numéro (« 2- Nom » de Windows, « 20:0 » d'ALSA) est retrouvé s'il est le seul de ce nom (`find_port`) ; renommé autrement, il ne l'est pas | `app/midi_out.rs`, `foniq-audio-io/src/midi_output.rs` | Limite réduite le 17/12/2026 (non essayée sur un appareil) |
| Le MTC est envoyé en quarts de trame depuis le début du morceau : un saut de lecture renvoie une trame complète (SysEx) mais un appareil qui ignore ce message attend le cycle suivant | `foniq-core/src/midi_sync.rs` | Limite connue |

### Contrôleurs dans les clips MIDI (13/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Les courbes de molette et d'aftertouch d'un clip ne se voient ni ne s'éditent : on les efface au menu du clip, toutes ou une sorte à la fois (molette de hauteur, molette de modulation, aftertouch ; 14/12/2026) | `views_overlays.rs` | Limite connue (écart avec Ableton et Bitwig) |
| Les autres contrôleurs (CC) ne s'enregistrent pas : ils servent au mappage MIDI | `domains/hardware_keys.rs` | Limite connue |
| La valeur d'un clip s'applique au début de chaque bloc audio | `mixer/channel_strip.rs` | Limite connue (quelques millisecondes) |
| La Capture reprend les contrôleurs des clips joués, pas les gestes faits en direct au clavier pendant la capture. DAWproject les garde dans un commentaire que les autres logiciels ignorent ; l'import d'un fichier MIDI reprend molette de hauteur, molette de modulation et aftertouch de canal, y compris ceux d'une piste sans note, joints aux pistes du même canal (29/12/2026) | `domains/perform/capture.rs`, `dawproject.rs`, `midi_file.rs` | Limite réduite le 29/12/2026 |

### Fichiers manquants, mises à jour et stems

| Effet | Piste | Statut |
|---|---|---|
| La séparation donne à la basse les trois premiers harmoniques de la note la plus forte sous 190 Hz : une grosse caisse tenue y passe en partie, et une note de basse aiguë dans la voix | `foniq-dsp/src/stems.rs` | Limite connue |
| Filtre de Wiener : l'image stéréo de chaque stem est apprise par tranches de 8 s ; un instrument qui change de place plus vite (panoramique automatisé rapide) est encore suivi en moyenne sur la tranche. Trois minutes de stéréo se séparent en 15,8 s environ (8 s sans filtre ni hauteur) | `foniq-dsp/src/stems.rs` | Limite connue |
| Modèle ONNX : le clip entier (ou la paire de canaux) est tenu en mémoire par le worker ; seuls les modèles « forme d'onde » de type Demucs (4 ou 6 stems) sont pris | `foniq-stem-worker` | Limite connue |
| Multi-core : seules les pistes indépendantes vont sur les autres cœurs ; une piste avec sidechain, MIDI From ou gelée reste sur le thread audio, comme les groupes, retours et master (une piste observée par un analyseur d'effet dont un effet reçoit plusieurs entrées aussi). Le thread audio attend les autres en tournant : la charge affichée compte cette attente | `engine_chains.rs` | Limite connue |
| Multi-core : un plugin chargé sans le pont (repli) peut être appelé depuis un autre thread que le thread audio ; les hôtes courants le font aussi, mais un plugin qui le supporte mal se reconnaît en coupant le réglage | `engine_chains.rs` | À surveiller |
| Hauteur de la voix : une seule voix suivie ; chœurs, harmonies, voix sous 100 Hz ou cris non tonals retombent sur la règle du centre. La basse perd 0,1 dB | `foniq-dsp/src/stems.rs` | Limite connue |
| L'attaque d'une note qui commence avec un coup de batterie (piano, guitare au même instant) peut partir en partie dans Drums ; Vocals perd 0,1 dB sur la chanson d'essai | `foniq-dsp/src/stems.rs` | Choix |
| La séparation en stems n'utilise pas de modèle appris : elle range le son par sa forme (attaques pour la batterie, grave pour la basse, centre de l'image pour la voix). Une voix décentrée ou un instrument au centre se trompent de stem ; aucun modèle compatible avec la GPL n'est livré (voir `SEPARATEUR_STEMS.md`) | `foniq-dsp/src/stems.rs` | Choix |
| Les stems du modèle IA ne sont pas retouchés par un filtre de Wiener : essayé le 05/12/2026 (stems qui s'additionnent exactement au mélange, masques mêlés à ceux de la séparation intégrée), le SDR moyen baissait de 10,8 à 8,9 dB, la batterie de 4 dB | `SEPARATEUR_STEMS.md` | Choix |
| Avec `system-ort`, ONNX Runtime de Debian (1.21) écrit au chargement de nombreuses lignes « Schema error … already registered » sur la sortie d'erreur ; sans effet sur le résultat | `foniq-stem-worker` | Limite connue |
| Le clip séparé est mis en sourdine (depuis le 11/12/2026, plus toute sa piste) et reste à sa place | `app/stems.rs` | Choix |
| Une installation système Linux (`/usr`) ou une application macOS lancée hors d'un `.app` renvoie à la page des versions | `update_install.rs` | Choix |
| Signature des paquets (08/12/2026) : `SHA256SUMS.txt` est signé en Ed25519 par la CI (`SHA256SUMS.txt.sig`, clé privée dans le secret `FONIQ_SIGNING_KEY`), et la mise à jour de l'application refuse une somme que sa clé intégrée n'a pas signée ; la signature est exigée pour toute version après 1.1.1. À faire avant la prochaine version : créer le secret (`scripts/make_signing_key.sh`, puis coller la clé privée dans les secrets GitHub et la garder hors du dépôt) ; sans lui la CI de version échoue exprès. Reste : ni Authenticode (Windows) ni notarisation (macOS) : SmartScreen et Gatekeeper préviennent toujours à la première ouverture, ce qui demande un certificat payant ; une clé perdue ou changée oblige à faire réinstaller à la main | `update_install.rs`, `release.yml`, `scripts/make_signing_key.sh` | Corrigé en partie |

### Écran d'accueil et modèles

| Effet | Piste | Statut |
|---|---|---|
| Pré-écoute Warp : quand la longueur d'une boucle hésite entre deux tempos (87 ou 174), la lecture la plus proche du tempo du projet est prise, donc l'import peut changer avec le tempo du projet ; un tempo écrit dans le nom du fichier l'emporte | `warp.rs` | Choix |
| Transport arrêté : les effets natifs se mettent au repos, sidechain compris, chacun après le silence que demande sa queue (4 s par défaut, 20 s pour le Delay, 10 s pour l'Echo). Les instruments et les plugins restent calculés, pour que chaque note jouée sonne ; un instrument intégré silencieux ne coûte plus qu'un appel par bloc | `effect_sleep.rs`, `mixer/note_repeat.rs` | Choix |
| Transport arrêté et projet silencieux : il reste un coût fixe par bloc (sommes, faders, compteurs, lignes de compensation), environ 5 % d'un cœur pour Northern Signal ; dans l'application, environ 20 % d'un cœur pour tout le processus, interface comprise, contre 62 % avant le 04/12/2026 | `engine_graph.rs`, `render::measure_stop_load` | Limite connue |
| Changer la fréquence de la carte son recharge le projet (pour refaire ses appareils à la nouvelle fréquence) : la lecture s'arrête et l'historique d'annulation est vidé, comme pour un projet audio auparavant | `app/project_sample_rate.rs` | Limite connue |
| La charge CPU affichée dans la barre de contrôle est le temps du callback audio rapporté à la durée du tampon : elle ignore les threads de rendu, l'interface et le reste du processus, et compte l'attente des autres cœurs. Elle peut donc différer du gestionnaire des tâches (qui divise en plus par le nombre de cœurs) | `audio_stream/callback.rs`, `state/cpu_load.rs` | Limite connue |
| L'aperçu (20 premières secondes de l'Arrange) laisse muets les plugins (il faudrait les charger) ; un projet sans clip dans l'Arrange n'a rien à écouter. La note sous le bouton le dit | `app/project_preview.rs` | Limite connue |
| Un modèle par défaut retrouvé par son contenu (renommé ou déplacé hors de l'application) ne l'est que dans le dossier des modèles ou son ancien dossier, et si un seul fichier a ce contenu | `app/welcome.rs` | Choix |
| Un modèle par défaut qui contient du son se charge après l'apparition de l'écran ; choisir autre chose entre-temps annule ce chargement | `app/welcome.rs` | Choix |

### Perform, clips d'automation et conversion en MIDI

| Effet | Piste | Statut |
|---|---|---|
| Entre un changement de tempo et l'arrivée de son nouvel étirement, un clip audio warpé reste sur ses temps en lisant l'ancien plus vite ou plus lentement : sa hauteur change quelques instants (comme Re-Pitch). Dans l'Arrange, sa longueur affichée reste l'ancienne jusque-là | `playback_source.rs` (`tempo_rate`), `app/media_import.rs` | Choix (Live étire en direct) |
| Le tempo d'une scène est appliqué au début du bloc audio qui contient sa limite : la fin de la scène précédente, moins d'un bloc, est jouée au nouveau tempo. Une scène avec tempo ou signature lance toutes ses pistes sur la quantification la plus longue | `engine_clip_tempo.rs`, `app/clip_launcher.rs` | Choix |
| Le tempo reste fixe pendant une prise de clip ou une capture (F5) | `engine_clip_tempo.rs` | Choix |
| « Performance Time » : le temps affiché était déjà le temps écoulé, mais les mesures et temps (« 2.3.3 ») étaient recalculés au tempo courant, donc un changement de tempo (scène, transport) déplaçait tout ce qui était déjà joué. Corrigé le 08/12/2026 : `PerformanceClock` compte les temps joués tronçon par tronçon, chacun à son tempo, et l'ancrage de la signature de la scène est converti de la même façon. Le tempo n'est connu qu'à l'arrivée de chaque position du moteur (quelques dizaines de ms), la coupure d'un tronçon est donc approchée | `domains/perform/performance_clock.rs`, `app/views_transport.rs` | Corrigé (tests, non vu) |
| Les scènes sont exportées en DAWproject (nom, couleur, tempo et signature, clip de chaque emplacement) et relues, et en MIDI (Fichier > Export Scenes as MIDI : lignes mises bout à bout sur des mesures entières, un repère par scène, tempo et signature écrits ; clips audio laissés de côté, un fichier MIDI ne peut pas les relire comme scènes) ; le tempo et la signature d'une scène voyagent dans son commentaire, le format n'ayant pas de champ pour eux ; les options de lancement des clips sont écrites dans le commentaire du clip et relues ; export MIDI : repères et tempo, sans les options | `dawproject.rs` | Corrigé (08/12/2026) |
| Les pistes de retour qui ne tiennent pas à côté de deux colonnes sont masquées ; au-delà de six retours, les sends défilent dans le mixeur | `app/views_session.rs` | Limite connue |
| Sur une petite fenêtre le mixeur passe en forme compacte (volume, activateur, Solo, armement) pour garder six rangées ; tirer son bord haut rend le mixeur entier avec trois rangées au moins. La place est estimée | `app/views_session.rs`, `mixer_height` | Choix |
| Les actions d'une case (enregistrer, boucle, supprimer) ne se montrent qu'au survol ; l'aide en bas à gauche dit ce que fait chacune | `widgets/clip_slot.rs` | Choix, comme une vue Session |
| La grille montre au plus 128 rangées à partir de la première choisie ; les flèches atteignent les suivantes | `app/views_clip_launcher.rs` | Choix |
| Conversion d'une Section : une piste n'y garde qu'un clip audio, le premier, ramené au début ; les notes sont réunies en un clip | `app/perform_clips_adoption.rs` | Limite connue |
| Clips d'automation (08/12/2026) : le clic droit sur la barre ouvre un menu (Duplicate, Copy to <piste>, Delete) au lieu de supprimer d'un coup ; Command+D duplique le clip dont on a pressé la barre en dernier (juste après lui) ; la copie vers une autre piste crée la voie du même paramètre si elle manque. Volume, pan, mute, swing et envois se copient vers toute piste ; un paramètre d'appareil vers les pistes qui ont le même (le n-ième de sa sorte), les seules proposées. Le raccourci passe après les notes et les clips d'Arrange sélectionnés ; presser une barre vide la sélection de clips. Suppr retire depuis le 11/12/2026 le clip dont on a pressé la barre en dernier ; pas de sélection multiple de clips d'automation | `foniq-core/src/automation_clip.rs` (`duplicate_clip`, `copy_clip_into`), `domains/automation.rs`, `widgets/automation_lane_clips.rs`, `app/views_overlays.rs`, `app/update_media.rs` | Corrigé en partie (tests, non vu) |
| Conversion en MIDI : clips d'Arrange seulement ; une voix à la fois en mélodie ; trois éléments de batterie ; pas de mode Harmonie | `audio_to_midi.rs` | Limite connue |
| Décodage d'un fichier abîmé (07/12/2026) : une trame qui ne se décode pas (`mpa: huffman decode overrun`, `invalid mpeg audio layer`…) était sautée sans bruit au milieu du morceau, ce qui avançait tout ce qui suit de la durée de la trame (26 ms en MP3) et affichait une ligne par trame sans dire quel fichier. Maintenant la trame perdue devient du silence de sa durée une fois le son commencé (avant, c'est du bruit devant l'audio : rien à garder en place), et le fichier dit une seule ligne : son nom, le nombre de trames et la place de la première. Reste : quand c'est le lecteur de conteneur qui perd la synchronisation (octets effacés sur plusieurs trames), la trame manque sans message et le son suivant avance quand même | `foniq-audio-io/src/file_io.rs` | Corrigé en partie |
| Vue Pitch, ce qui reste (07/12/2026) : l'audio édité d'un clip warpé, étiré ou transposé n'est pas modifiable (ces réglages refont le rendu depuis la source et reprendraient l'édition) : il faut effacer le warp d'abord. Une note ne se déplace que par demi-tons entiers, et la dérive ne se retire qu'en entier (pas de curseur de force). Un accord, deux voix ensemble ou un bruit sont écartés (aucune note, au lieu d'une fausse) mais une quinte ou une octave jouée ensemble ressemble à une seule note plus grave, et une voix très voilée peut être écartée à tort. Aucune voix enregistrée n'a été essayée : les essais sont sur un son de synthèse avec formants, souffle, gigue, vibrato et attaque en glissando, pas sur un enregistrement. Rien de tout cela n'a été vu dans l'application, seulement en image rendue hors fenêtre et en tests | `foniq-core/src/pitch_correction.rs`, `foniq-core/src/pitch_purity.rs`, `app/pitch_edit.rs` | Limite connue |
| Vue Pitch, trois limites levées (07/12/2026) : (1) l'édition : une barre se glisse vers le haut ou le bas (demi-tons, la dérive reste), un double clic ramène la note au demi-ton le plus proche, Maj + clic retire sa dérive ; l'audio est refait hors de l'interface, écrit en WAV 32 bits flottants dans `renders/` (`pitch-….wav`), posé sous le clip en une étape d'annulation, et une réponse pour un audio que le clip n'a plus ne change rien ; (2) l'interrupteur est gardé dans le projet (`pitch_view`, absent du fichier quand rien n'est allumé) ; (3) les clips de Section et de Perform ont le même éditeur, essayés par un test sur la timeline de Perform. Les accords et les bruits sont écartés par une mesure du spectre (multiples de la hauteur, énergie entre eux, racine commune) sur 4096 échantillons | `app/pitch_edit.rs`, `domains/arrangement/pitch_edit.rs`, `widgets/pitch_notes_overlay.rs`, `state/pitch_view.rs`, `foniq-project/src/lib.rs` | Corrigé |
| Barre de défilement horizontale de l'éditeur audio du rack (07/12/2026) : après un zoom, une bande de 12 pixels en bas montre la partie visible ; la poignée se glisse, un clic à côté l'amène au pointeur, la molette et la règle continuent de défiler. Elle n'existe pas quand tout est visible. Le calcul est dans `ClipEditorView::scrollbar` (7 tests), le dessin vérifié par une image rendue hors fenêtre | `widgets/clip_editor_view.rs`, `widgets/audio_clip_scrollbar.rs` | Corrigé |
| Pré-écoute du Browser plus rapide (07/12/2026) : elle décodait le fichier entier avant de jouer (330 ms pour 233 s de MP3, davantage s'il faut aussi rééchantillonner). Elle décode maintenant les 3 premières secondes (4 à 7 ms, 65 ms de plus si le fichier n'est pas à la fréquence du moteur), joue dessus, décode à côté les 30 premières secondes puis le fichier entier, et glisse chaque étape sous la lecture à la position atteinte (`ReplaceAuditionAudio`, sans coupure) : le rééchantillonnage d'un fichier de 4 minutes prend près de 5 s, bien plus que les 3 s de la première étape, d'où l'étape intermédiaire. Un nouvel échantillon repart toujours de son début : la position de l'ancienne voix n'est plus reprise (`audition_start_at`, posée seulement par un curseur glissé à l'arrêt ou par le passage Raw/Warp du même échantillon). Les flèches haut et bas décodent aussi à l'avance la ligne suivante dans le cache de prévisualisation. Limites : le curseur de lecture du pied de page se calcule sur la tête pendant environ 0,3 s ; si le disque est si lent que la tête (3 s) est finie avant le fichier entier, la pré-écoute s'arrête ; un fichier warpé démarre toujours en Raw jusqu'à ce que son tempo soit trouvé, comme avant | `app/audition_head.rs`, `engine_audition.rs`, `foniq-audio-io/src/file_io.rs` | Corrigé |
| Pré-écoute du Browser, suite (07/12/2026) : (1) un WAV de 234 s (« Booyaka Fire », décodé en entier : 10 334 688 images, le fichier est sain) s'arrêtait après la tête : quand le fichier entier arrivait avant l'étape de 30 s, l'état de la tête était vidé, l'étape était refusée, et le rééchantillonnage de 234 s (près de 5 s, bien plus en build debug) durait plus que les 3 s de la tête. L'état de la tête reste maintenant jusqu'à ce que le fichier converti soit prêt, une étape de 120 s est ajoutée (3, 30, 120 s, puis le tout), et si la tête a fini quand le fichier est prêt, le fichier joue depuis son début au lieu du silence. (2) La lecture ne repartait pas du début à chaque nouvel échantillon : la position gardée pour la bascule Raw/Warp (`audition_start_at`, en images de l'audio qui jouait) était reprise telle quelle sur un audio de longueur différente (Warp), et le survol de la carte d'échantillons ne remettait rien à zéro. La bascule garde maintenant la proportion déjà jouée (`audition_continues`), et `begin_audition_load` remet tout à zéro pour tout échantillon autre que celui affiché. (3) Barres de défilement verticales élargies de 3 px (4 à 7 px, `quiet_scroll::THICKNESS`). Tests `a_stage_that_arrives_while_the_whole_file_is_converted_still_goes_under_the_head`, `a_head_that_ran_out_before_the_whole_file_was_ready_gives_way_to_it_from_the_start`, `a_sample_reached_any_way_starts_at_its_beginning`, `another_treatment_of_the_playing_sample_goes_on_at_the_same_proportion`, `a_long_wav_on_disk_is_decoded_to_its_last_frame` | `app/audition_head.rs`, `app/media.rs`, `app/update_media.rs`, `state/browser_state.rs`, `widgets/quiet_scroll.rs` | Corrigé |
| Pré-écoute du Browser, 2e suite (07/12/2026) : les corrections précédentes ne suffisaient pas. Quand le tempo d'un échantillon est trouvé (mode Warp), la préparation du traitement Warp augmente le jeton de la demande ; la conversion du fichier entier au taux du moteur (5 s pour 234 s) revenait ensuite avec l'ancien jeton et était jetée, la tête s'arrêtait donc. Les étapes dépendent maintenant de l'état de la tête (`AuditionHead::Playing`), que seul un Stop, un autre échantillon ou une autre voix termine (`start_browser_audition` le remet à zéro). Le Warp continue à la proportion atteinte au moment où il démarre (`audition_continues`), pas à celle du moment où le tempo est trouvé. Curseurs des barres de défilement dessinées (Arrange, éditeur de clip audio) de 9 à 7 px, comme toutes les autres barres. Tests `a_stage_that_arrives_while_the_whole_file_is_converted_still_goes_under_the_head`, `another_treatment_of_the_playing_sample_goes_on_at_the_same_proportion` | `app/audition_head.rs`, `app/media.rs`, `state/browser_state.rs`, `widgets/horizontal_bar.rs` | Corrigé |
| Warp de la pré-écoute « quasi tout le temps doublé » (07/12/2026) : un tempo lu dans le nom du fichier (« 86BPM ») était gardé tel quel, sans pouvoir être pris à la moitié ou au double comme un tempo trouvé dans l'audio : dans un projet à 174 BPM, un a cappella nommé 86 BPM jouait deux fois plus vite qu'en Raw. Il est maintenant ramené à l'octave la plus proche du projet (172), comme les autres. Un tempo écrit avec « BPM » dans le nom vaut aussi pour un fichier dont la durée n'est pas un nombre entier de mesures (phrase, a cappella de 234 s) : il n'était jusqu'ici pas du tout warpé ou prenait un tempo tiré de sa longueur. Mesuré sur 145 boucles de la bibliothèque dont le dossier donne le tempo (« 100 BPM Loops ») avec un nom neutre : le détecteur donne le bon tempo à l'octave près, mais le double dans 49 cas (tous de 61 à 99 BPM, il replie ce qui est inférieur à 90 vers 120) ; la lecture la plus proche du projet absorbe cette erreur (vitesse toujours entre 0,7 et 1,4). Limite : l'octave du tempo d'une boucle sans tempo dans son nom reste une estimation, d'où parfois un rythme lu en demi-temps. Tests `a_tempo_stated_in_the_name_fits_a_phrase_that_is_no_whole_number_of_bars`, `warp_reads_an_ambiguous_loop_at_the_octave_of_the_project` | `warp.rs`, `domains/browser_tests.rs` | Corrigé, à vérifier à l'oreille |
| Le menu du clic droit de l'Arrange (Add Audio Track, Add MIDI Track) ne restait pas à côté du pointeur, déjà vu par le passé (07/12/2026) : la position était lue dans l'état au moment où la vue est construite, et le pointeur bouge entre cette construction et le clic. Dix menus (Arrange, pistes, groupes, mixeur, scènes, métronome, chaîne d'effets) demandent maintenant « au pointeur » (`AT_POINTER`) et `App::menu_at_the_pointer` lit la position à la prise en compte du clic, après tous les déplacements de la file ; une position qui n'est pas un nombre ne place plus rien hors de la fenêtre. Tests `a_menu_asked_at_the_pointer_opens_where_the_pointer_is_when_the_click_is_handled`, `a_pointer_that_is_no_number_still_opens_the_menu_inside_the_window` | `app/update.rs`, `domains/view.rs`, `widgets/anchored.rs`, `app/views_*.rs` | Corrigé, à vérifier à la souris |
| MIDI en direct, essai (07/12/2026) : les notes d'un clavier MIDI (`midir` 0.10.4, déjà utilisé) attendaient le prochain tick de l'interface (16 ms au mieux, 33 à 100 ms sinon) avant de partir au moteur. Le rappel de `midir` réveille maintenant l'interface à chaque événement (`set_midi_wake`, message `MidiArrived`, un seul réveil en attente pour une rafale) et les notes sont jouées aussitôt. `FONIQ_MIDI_LATENCY=1` affiche le délai de l'événement le plus ancien à chaque lecture, pour comparer. Non mesuré avec un vrai clavier. Reste : la note passe encore par le fil de l'interface (dessin, dialogues) avant la file du moteur, et le moteur la place au début du bloc, pas à l'échantillon | `foniq-audio-io/src/midi_input.rs`, `app/mod.rs`, `app/midi_input.rs` | Essai, à mesurer |
| MIDI en direct, suite (07/12/2026) : les notes et la pédale de sustain d'un clavier partent maintenant au moteur depuis le fil du pilote MIDI, sans passer par l'interface. Le moteur a une file à part (`live_midi.rs`, `take_live_note_sender`, 256 notes) vidée au début de chaque bloc audio, sans allocation (test). L'état des touches (`HardwareKeys`) est partagé derrière un verrou entre le fil du pilote et l'interface ; l'interface publie la piste cible et l'état de la pédale (`Route`) à chaque message. L'interface garde l'enregistrement, l'écriture pas à pas, la molette, la pression et les autres contrôleurs. Garde-fous : verrou occupé ou événement de touche encore à traiter par l'interface (une levée ne doit pas doubler l'appui qu'elle n'a pas encore joué) : l'événement suit l'ancien chemin par l'interface ; file pleine : la note est perdue sans bloquer le pilote ; ports changés : le compte est remis à zéro. Non essayé avec un vrai clavier : lancer avec `FONIQ_MIDI_LATENCY=1` pour voir ce qui passe encore par l'interface. Limites : le moteur joue la note au début du bloc, pas à l'échantillon près ; un projet gelé ou une piste retirée perd la note sans bruit | `foniq-engine/src/live_midi.rs`, `engine_drain_commands.rs`, `app/live_midi.rs`, `app/midi_input.rs`, `foniq-audio-io/src/midi_input.rs` | À essayer avec un clavier |
| Barres de défilement horizontales (07/12/2026) : l'Arrange a une barre sous sa règle du temps (15 px de bande, poignée de 9 px) qui se comporte comme l'aperçu et la molette (`ScrollArrangement`) ; elle garde sa hauteur quand tout est visible pour que les pistes ne bougent pas. Toutes les barres horizontales sont plus hautes de 3 px : listes et chaîne d'appareils 4 → 7 px (`quiet_scroll::HORIZONTAL_THICKNESS`), éditeur audio et Arrange 12 → 15 px de bande et 6 → 9 px de poignée (`widgets/horizontal_bar.rs`). Les barres verticales gardent 4 px. La hauteur minimale de l'Arrange compte la nouvelle bande (198 → 213 px) | `widgets/timeline/arrange_scrollbar.rs`, `widgets/horizontal_bar.rs`, `widgets/quiet_scroll.rs` | Corrigé |

### Quantification et exports DAWproject

| Effet | Piste | Statut |
|---|---|---|
| La quantification écrit dans le nouveau son la boucle, l'inversion et le warp : le clip obtenu n'est plus bouclé ni inversé en tant que réglage ; gain, fondus et couleur restent réglables | `app/audio_tasks.rs`, `played_audio.rs` | Choix |
| DAWproject : un clip warpé, étiré, transposé, inversé, avec gain ou fondus est exporté comme un WAV rendu de sa longueur : sa boucle et ses réglages ne se retrouvent pas dans l'autre logiciel | `app/daw_export.rs` | Choix, le format ne les dit pas tous |
| Ces rendus sont gardés en mémoire le temps de l'export | `dawproject.rs`, `ExportMedia` | Limite connue |

### Timestretch des clips audio

| Effet | Piste | Statut |
|---|---|---|
| De 25 à 400 %. Le son n'est calculé qu'au relâchement : pendant le geste, seule la forme d'onde suit, sans écoute | `stretch_handle.rs`, `audio_stretch_marker.rs` | Choix de conception |
| Les modèles portent les noms de Live sans en reprendre les algorithmes : Complex et Complex Pro viennent de Signalsmith, les autres sont plus simples, sans réglages (grain, découpage, formants) | `stretch_modes.rs` | Limite connue |
| Complex Pro ne diffère de Complex que par une analyse plus fine et le maintien des formants sous transposition | `time_stretch.rs`, `signalsmith_fine` | Limite connue |
| Beats découpe aux attaques détectées à la sensibilité par défaut, pas aux marqueurs de transitoires du clip | `stretch_modes.rs`, `beats` | Limite connue |
| Un seul repère, à la fin de l'audio ou de la boucle : il étire tout le clip, sans points intermédiaires (les marqueurs de warp en jouent le rôle) | `audio_stretch_marker.rs` | Limite connue |
| La poignée prend le coin inférieur droit du clip, qui redimensionnait auparavant | `stretch_handle.rs` | Choix |
| Un geste de copie demande Ctrl (Cmd sur macOS) ou Alt : un clic simple ou avec Maj reste une sélection | `shortcuts.rs`, `KeyCombo::pointer` | Choix |
| Le rendu se fait en arrière-plan : une sauvegarde demandée pendant ce temps attend sa fin, l'autosauvegarde aussi | `app/update_project.rs` | Choix |
| Un clip raccourci puis rallongé ne rend pas aux clips voisins ce qu'il avait recouvert ; Annuler le fait | `overwrite.rs` | Choix, comme tout clip allongé |

### Maximizer, loudness et formats d'export

| Effet | Piste | Statut |
|---|---|---|
| Au-delà de deux canaux, le Maximizer limite chaque paire séparément (quatre paires au plus) ; Density ne suréchantillonne pas, son gain étant trop lent pour replier le spectre | `maximizer.rs` | Choix de conception |
| La loudness mesure la paire principale, sans le métronome ni l'écoute du navigateur, comme l'export | `engine.rs` | Choix de conception |
| FLAC n'a pas d'échantillons flottants : 16 ou 24 bits. MP3 à débit constant (128 à 320) ou variable (V0, V2, V4, V6), sans réglage plus fin | `export_encode.rs` | Limite du format ou choix |

### Retard de piste (08/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Le retard va de 0 à 100 ms et ne fait que retarder : pas de retard négatif (avance) comme dans Live. Il vaut pour les pistes, pas pour les retours, groupes ni master | `foniq-core/src/track.rs` (`MAX_TRACK_DELAY_MS`), `mixer/track_delay.rs` | Limite connue |
| Le retard n'est pas compensé (voulu : c'est un décalage de jeu) ; il n'entre pas dans le calcul de latence, donc le métronome et l'enregistrement ne le rattrapent pas. Au-delà de deux canaux, la piste passe sans retard | `mixer/track_delay.rs` | Choix |
| Le potard ne s'automatise pas, et n'a pas de commande MIDI. Un changement de valeur glisse sur 64 images ; le potard d'un membre de groupe suit les autres par le même écart, comme le pan | `engine_graph.rs`, `domains/arrangement/project_tracks.rs` | Limite connue |
| Chaque piste porte une ligne de 19 201 images stéréo (150 Ko), allouée à sa création : quelques Mo pour un gros projet | `mixer/track_delay.rs` | Choix |

### Nouveaux appareils (priorité 35) et mixeur visuel (priorité 40)

| Effet | Piste | Statut |
|---|---|---|
| Le dessin du Vocoder montre depuis le 08/12/2026 le niveau de chaque bande du modulateur (la bosse colorée se remplit comme l'enveloppe, de -60 à 0 dB) ; ceux du Cabinet et de Vinyl suivent encore les réglages, pas le son (ni vu-mètre) | `widgets/picture_fx_device.rs` | Limite connue |
| Les samples fournis (Clark Audio) apparaissent dans Library > Samples depuis le dossier source ou à côté du programme, mais ne sont pas ajoutés aux paquets de version : leur licence de diffusion n'est pas connue | `state/browser_state.rs` | À décider |
| Cabinet : cinq réponses intégrées, calculées ; pas de chargement d'un fichier de réponse impulsionnelle | `cabinet.rs` | Limite connue |
| Vocoder : porteuse bruit, scie ou sidechain (entrée « Carrier »), sans suivi de hauteur du modulateur ni porteuse stéréo | `vocoder.rs` | Limite connue |
| Humanize ne fait qu'avancer le retard : une note n'arrive jamais en avance. Au-delà de 512 événements retenus à la fois (un note on et un note off par touche), celui qui est dû le plus tôt part en avance pour faire place | `midi_effects.rs` | Choix |

### Convolution Reverb, Tremolo, DeEsser et Transient Shaper (05/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Convolution Reverb : huit espaces intégrés, calculés (premières réflexions et queue de bruit qui s'éteint plus vite dans les aigus) ; pas d'import d'un fichier de réponse impulsionnelle comme REVerence, ni de « programmes » multiples | `foniq-dsp/src/convolution_space.rs` | Limite connue |
| Réponse de 5 s au plus (480 000 trames au-delà de 96 kHz) : une Time longue est coupée par un fondu ; stéréo simple (gauche par gauche, droite par droite), pas de « true stereo » ; les canaux au-delà de deux passent tels quels | `convolution.rs` | Choix de conception |
| Un nouveau réglage de l'espace (Space, Time, Size, ER, Reverse) s'entend après la reconstruction de la réponse, par morceaux puis par fondu enchaîné d'un bloc de 1024 trames : environ 0,2 s pour un Hall à 48 kHz ; un potard tourné sans arrêt n'est entendu qu'au relâchement. Pre-Delay, Width, l'EQ, Mix et Output agissent tout de suite | `convolution.rs` | Choix (le thread audio ne bloque jamais) |
| Mémoire : environ 14 Mo par instance à 48 kHz, 28 Mo à 96 kHz (deux noyaux et l'historique des spectres) | `convolution.rs` | Limite connue |

### Imager (06/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Quatre bandes fixes (trois croisements Linkwitz-Riley), sans bande supplémentaire (solo d'une bande depuis le 14/12/2026, non enregistré dans les presets) ; la largeur d'une bande est un facteur mid/side, sans rotation de phase ni retard stéréo | `foniq-dsp/src/imager.rs` | Limite connue |
| Les scopes des bandes sont mesurés sur la sortie de chaque bande (2048 échantillons, une mesure tous les 1024) : 96 barres de 20 Hz à 20 kHz, résolution de 23 Hz à 48 kHz, donc les barres sous 100 Hz sont interpolées. Pour un effet contourné ou une piste non choisie, les scopes disent depuis le 08/12/2026 « No reading » au lieu de rester vides | `imager.rs`, `widgets/imager_display.rs` | Choix |
| Somme à Width 1 : niveau conservé, mais la phase tourne autour des croisements (déphasage de l'all-pass Linkwitz-Riley), comme tout séparateur de bandes ; le signal n'est pas identique bit à bit | `imager.rs` | Choix |

### Mute et trim de clips, scope du Multiband Dynamics, Key Finder (06/12/2026)

| Fonction | Piste | Statut |
|---|---|---|
| Mute Clip : un clip muet reste sur la ligne de temps (voilé) et ne joue rien ; l'état est enregistré avec le projet (anciens projets : non muet). Le rendu hors ligne, le lanceur de clips, les Sections, la capture vers l'Arrange, Join, l'export MIDI et DAWproject (`enable="false"`) le respectent (10/12/2026, chapitre 5). Join de clips dont une partie seulement est muette ne garde pas ce qui était muet (Annuler le rend) | `domains/arrangement/clip_mute.rs`, moteur `playback_source.rs` | Choix |
| Mute Clip a un raccourci (07/12/2026) : « 0 » (comme Live), réassignable dans Settings > Shortcuts (« Mute or unmute clip »), Ctrl+0 reste Zoom to Fit. Un clip muet reste muet une fois copié-collé (audio et MIDI, test `a_muted_clip_stays_muted_when_copied_and_pasted`) ; le glisser déplace le même clip, donc son drapeau ne change pas. Reste : pas de mute dans les clips de Section, et la touche n'a pas été essayée dans la vraie fenêtre (chapitre 2) | `shortcuts.rs`, `domains/arrangement/clipboard_tests.rs` | Corrigé |
| Trim Start / End to Playhead : coupe le début ou la fin du clip (audio ou MIDI) à la tête de lecture ; sans effet si la tête n'est pas strictement dans le clip. Tous les clips sélectionnés que la tête traverse sont coupés ; pas de bascule « ripple » | `domains/arrangement/clip_trims.rs` | Limite connue |
| Le Multiband Dynamics a un scope de spectre empilé sur l'historique : mesure sur la sortie de chaque bande, mêmes 96 barres que l'Imager (résolution 23 Hz) | `multiband_dynamics.rs`, `band_analysis.rs` | Choix |
| Key Finder : analyse FFT de 16 384 échantillons (une mesure tous les 4 096), chroma moyenné sur Memory (2 à 60 s), corrélation avec les profils de Krumhansl ou de Temperley pour les 24 tonalités. Il ne nomme que le mode majeur et le mineur naturel (pas de modes grecs), suppose un seul centre tonal sur la durée de Memory (une modulation met Memory à se remplir), et se trompe sur le son percussif ou atonal : un bruit seul reçoit encore une tonalité, de confiance moyenne (environ 44 % sur 20 essais), car l'ajustement d'un bruit atteint parfois celui d'une vraie musique et aucun seuil sûr ne les sépare. L'accord est trouvé tout seul (Auto Tune, par défaut) sur les pics tonals entre 150 Hz et 4 kHz, seulement quand ils s'accordent plus que le hasard ne le ferait ; un morceau accordé à près de 50 centimes reste ambigu (un demi-ton de plus ou de moins), et l'accord utilisé est écrit à l'écran depuis le 08/12/2026 (« A 442.1 Hz (+15 ct) », rien à 440 Hz), Tuning garde sa valeur réglée. Un morceau aux instruments accordés différemment ou à l'accord qui bouge (vibrato large, glissandos) peut ne pas se verrouiller : le réglage reste alors à 440 Hz. Non écouté sur de la vraie musique : vérifié sur des textures synthétiques, avec ou sans bruit blanc | `foniq-dsp/src/key_finder.rs`, `widgets/key_finder_display.rs` | Limite connue |
| Key Finder (corrigé le 07/12/2026) : le chroma sommait les bins de la FFT, or les aigus en ont environ 20 fois plus par demi-ton que les graves : un bruit ou des cymbales faisaient pencher le chroma vers les classes du haut de la plage (1,7 fois) et un bruit blanc était nommé do mineur à 35 % de confiance ; à 0 dB de rapport signal/bruit, 8 tonalités majeures sur 12 seulement étaient justes. Corrigé : le bin le plus fort de chaque demi-ton compte, moins le plancher de bruit des demi-tons voisins (25ᵉ centile sur une octave, dans la plage lue). 12 sur 12 jusqu'à −6 dB. 2 tests de plus | `foniq-dsp/src/key_finder.rs`, `key_finder_tests.rs` | Corrigé |
| Key Finder, accord automatique (07/12/2026) : « Auto Tune » (nouveau réglage, activé par défaut) mesure l'écart des pics au demi-ton de La 440 (angles moyennés, interpolation parabolique) ; ±45 centimes trouvés à 4 centimes près sur des textures synthétiques, aussi sous bruit à 0 dB, et un bruit seul ne déplace pas l'accord. Corrigé au passage : le poids d'un bin selon sa distance à la note dépendait de la grille de bins (jusqu'à 40 % de perte sur un pic grave entre deux bins), ce qui faisait nommer Ré au lieu de Sol à −40 centimes même avec le bon accord réglé à la main ; c'est un plateau de ±25 centimes maintenant. Les préréglages « Baroque Pitch » et « Choir Tuning » coupent Auto Tune. 4 tests de plus | `foniq-dsp/src/key_finder.rs`, `domains/device_presets*.rs`, `widgets/simple_fx_device.rs` | Corrigé |
| Le cadran du Key Finder n'a pas de point à déplacer : il n'y a pas de courbe réglée par un potard | `widgets/key_finder_display.rs` | Choix |

### Points des courbes à la souris

| Effet | Piste | Statut |
|---|---|---|
| Points à la souris sans geste sur l'axe du temps : le temps de l'Echo et du Delay, la durée du Duck en sidechain et les cycles des LFO (leur axe suit ces réglages) ; le Maximizer, dont le plafond est réglé dans sa propre unité ; Vinyl | `widgets/*_display.rs` | Choix |
| Une piste devenue muette après une panique le reste jusqu'au remplacement de son instrument (ou au rechargement du projet) | `engine_chains.rs` | Choix : son état interne n'est plus sûr |

### Repos des appareils

| Effet | Piste | Statut |
|---|---|---|
| Un VST3 placé en effet qui jouerait seul sans se déclarer « Generator » resterait muet après 10 s de silence, jusqu'au prochain son, réglage ou départ de lecture, éditeur fermé | `vst3_host/sleep.rs` | Choix de conception, comme la suspension de Cubase |
| À l'arrêt, l'Echo ne pose plus de souffle sur sa bande : ses répétitions s'éteignent puis il se repose. Le dithering de Bitcrush se coupe après 10 s de silence | `echo.rs`, `bitcrush.rs` | Choix de conception |

### Pont des plugins

| Effet | Piste | Statut |
|---|---|---|
| Pitch bend, molette et aftertouch vers les plugins : un VST3 ne les reçoit que s'il les déclare par `IMidiMapping` (la norme n'a pas d'autre voie) ; un CLAP les reçoit en MIDI sur son premier port de notes. Seuls ces trois gestes passent, depuis le clavier joué en direct (pas depuis un clip, qui n'en contient pas) | `vst3_host/instance.rs`, `clap_host/instance.rs` | Limite connue |
| Sans l'option « One extra buffer », le thread audio attend le calcul du plugin au plus ce qu'il reste du bloc | `remote_instance.rs` | Réglage |
| L'option ajoute un tampon de délai (celui réglé au chargement), vaut pour les plugins chargés ensuite et jusqu'à 32 canaux | `bridge/pipeline.rs` | Limite connue |

### Enregistrement MIDI, clavier et aide

| Effet | Piste | Statut |
|---|---|---|
| Les autres contrôleurs (CC) ne s'enregistrent pas ; la molette de hauteur, la molette de modulation et l'aftertouch de canal le sont depuis le 14/12/2026 (voir plus haut), la pédale allonge les notes | `domains/midi_recording.rs`, `NoteClipInfo` | Limite connue |
| La molette de modulation et l'aftertouch de canal donnent un vibrato fixe (5,5 Hz, un demi-ton au plus) aux instruments intégrés qui ont une hauteur ; les plugins les reçoivent tels quels (voir chapitre 5, 05/12/2026). L'aftertouch par touche, les changements de programme et les autres contrôleurs ne sont transmis à aucun instrument | `pitch_bend.rs`, `midi_input.rs` | Limite connue |
| Le décompte ne vaut que pour les prises d'Arrange lancées à l'arrêt ; il se règle aussi par un clic droit sur le métronome (Settings > MIDI le garde)  | `engine_count_in.rs` | Limite connue |
| Replier une carte ne s'annule pas, comme dans Live | `app/device_drag.rs` | Choix, comme Live |
| En overdub, les clips repris sont réunis en un seul, leurs boucles écrites passage par passage | `domains/midi_recording.rs`, `Landing::take_in` | Choix |
| La quantization s'applique à l'arrêt de la prise, avec le réglage du moment ; elle déplace le début des notes, pas leur fin, sur une grille comptée depuis le début du morceau | `domains/midi_recording.rs`, `quantize` | Comme Live |
| La prise se dessine pendant l'enregistrement, mais en boucle les passages ne sont pas rejoués avant la fin | `app/midi_recording.rs` | Limite connue |
| Une seule piste armée | `domains/midi_recording.rs` | Limite connue |
| Le délai propre au clavier et au pilote n'est pas mesuré : il se règle à la main (Settings > MIDI) | `app/midi_recording.rs`, `lead` | Limite connue |
| Le clavier d'ordinateur joue les pistes d’instrument, dans toutes les vues, une fois activé ; ses touches ne servent alors plus de raccourcis simples | `domains/computer_keyboard.rs` | Choix, comme Live |
| L'aide au survol ne couvre pas encore toutes les fenêtres (Follow et grille de swing du clip, puis sections, actions et retrait de dossier du navigateur, puis boutons des voies de prise, d'automation, du mixeur et des repères ajoutés le 11/12/2026, puis écran d'accueil et Réglages > Raccourcis, enfin modulateurs, bouton Open Grid et contournement d'un effet de rack ; le 13/12/2026, boutons du piano roll ; le 14/12/2026, barre d'enregistrement de Perform et Step Sequencer, puis panneau instrument de Perform, puis bouton Capture, nom de Section et dialogue d'analyse des transitoires, enfin les boutons de bande de la table du Parametric EQ le 15/12/2026) | `widgets/help.rs` | Limite connue |

### Duck

| Effet | Piste | Statut |
|---|---|---|
| Six courbes fixes : pas d'enveloppe dessinable ni de conversion d'un fichier audio en courbe (Duck 2 le propose) | `duck.rs` | Limite connue |
| Une seule bande basse, séparée en 12 dB par octave ; pas de multibande à trois voies | `duck.rs` | Limite connue |
| Pas de déclenchement MIDI | `duck.rs` | Limite connue |
| En mode Beat, la colonne de source de sidechain est masquée depuis le 08/12/2026 (les routes restent et reviennent avec le déclencheur Sidechain) ; à l'arrêt, le signal passe sans atténuation | `duck.rs`, `widgets/effect_slot.rs` | Choix de conception |
| Dans un rack, le mode Sidechain ne reçoit que le signal du rack | `rack.rs` | Limite connue |

### Hybrid Synth

| Effet | Piste | Statut |
|---|---|---|
| Un seul oscillateur et un seul filtre par instrument, sans modulateurs propres (Polymer en a un de chaque, plus des modulateurs à brancher) : les modulateurs de piste de FONIQ font cet office | `hybrid.rs` | Choix de conception |
| Hauteur et coefficients du filtre recalculés toutes les 8 trames : un Cutoff automatisé très vite avance par marches de 0,17 ms | `hybrid_voice.rs` | Choix de conception |
| Ladder et Comb filtrent la somme des deux côtés et laissent la largeur de Swarm passer à côté ; SVF et Vowel la filtrent | `hybrid_voice.rs` | Choix de conception |

### Granular Synth (09/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Cinq sources intégrées (Choir, Strings, Glass, Breath, Organ), deux secondes bouclées, générées par synthèse additive à 48 kHz et accordées à 100 Hz ; on ne charge pas encore un échantillon à soi (Padshop en charge). Lues par interpolation cubique : au-delà de trois octaves vers le haut, les aigus de la source se replient | `granular_source.rs` | Limite connue |
| 112 grains au plus par voix depuis le 11/12/2026 (48 auparavant) : assez pour Size 500 ms avec Density 200 /s ; ces réglages extrêmes coûtent d'autant plus de calcul ; l'ampleur des grains qui se recouvrent est ramenée par la racine de leur nombre moyen | `granular_voice.rs`, `granular.rs` | Limite connue |
| Poly seulement (pas de Mono ni de Legato, pas de Glide) ; pas de LFO ni de deuxième enveloppe sur la position (Scan seul la déplace) ; molette de hauteur et vibrato agissent sur les grains en cours | `granular.rs` | Limite connue |
| Position, Spray et Scan se lisent à la création de chaque grain : un réglage change le son à partir des grains suivants (au plus Size plus tard) | `granular_voice.rs` | Choix |
| Les aléas (position, hauteur, pan, sens) viennent d'un générateur initialisé par la note : et par leur ordre de jeu : un rendu se répète exactement | `granular_voice.rs` | Choix |

### Tape, Exciter, Microshift et Analog Drums

| Effet | Piste | Statut |
|---|---|---|
| Tape et Exciter suréchantillonnent par 2 seulement : les harmoniques au-delà de 48 kHz (à 48 kHz) replient encore un peu. Exciter a 15 échantillons de latence, compensés | `tape.rs`, `exciter.rs` | Choix de conception |
| Tape, Exciter et Microshift travaillent les 32 canaux d'une piste depuis le 14/12/2026 (8 auparavant) ; le Maximizer reste à quatre paires | `foniq-dsp` | Limite levée le 14/12/2026 |
| Analog Drums : une voix par élément, pas de volume ni de panoramique par élément ; la molette de pitch et le vibrato accordent tout le kit | `analog_drums.rs` | Choix de conception |

### Navigation, repères et piano roll

| Effet | Piste | Statut |
|---|---|---|
| Sous 1590 px, la barre de contrôle passe sur deux rangées ; entre 1590 et 1726 px, le transport compact laisse de côté le temps écoulé (la position reste) | `app/views_control_bar.rs` | Choix |

### Exports

| Effet | Piste | Statut |
|---|---|---|
| Le format DAWproject n'a pas de champ pour la tonalité du projet : depuis le 10/12/2026 elle est écrite dans le commentaire de la piste Master (`foniq-key=`) et relue par FONIQ ; les autres logiciels ne la voient pas | `foniq-project/src/dawproject.rs` | Limite du format |
| Format de projet gelé (15/12/2026) : un projet s'ouvre dans toutes les versions suivantes et un projet plus récent est refusé intact ; en revanche une version plus ancienne qui ouvre puis réenregistre un fichier plus récent peut perdre les champs qu'elle ne connaît pas (seul `format_version` l'en empêche), et le rendu d'un effet dont le son change d'une version à l'autre n'est pas couvert | `foniq-project/src/format_policy.rs`, `docs/PROJECT_FORMAT.md` | Limite connue |

### Tempo, signatures et modulateurs

| Effet | Piste | Statut |
|---|---|---|
| Sous automation du tempo, l'audio suit en changeant de hauteur (comme Re-Pitch) : pas d'étirement en direct, et les clips non warpés suivent aussi | `mixer/channel_strip.rs`, `render_repitched` | Limite connue (écart avec Live) |
| L'automation du tempo interdit l'enregistrement audio, le freeze et le bounce d'une piste | `app/audio_recording.rs`, `app/track_freeze.rs` | Limite connue |
| Le piano roll compte dans la signature de l'endroit où le clip d'Arrange commence (10/12/2026) ; il la garde sur tout le clip. La longueur affichée sous le piano roll suit la même ; les pas plus fins qu'une mesure restent comptés en noires | `state/mod.rs`, `sync_grid_meter` | Limite connue |
| Le métronome et le décompte suivent la signature (celle de la scène lancée dans Perform). Les Sections ne sont plus affichées : leur ancien compte de mesures en 4 temps n'a plus d'objet | `engine_metronome.rs`, `engine_count_in.rs` | Levée (ligne vérifiée le 29/12/2026) |
| Les potards d'un paramètre modulé montrent sa valeur de base et la portée des modulateurs (anneau), pas la valeur du moment | `widgets/effect_knob.rs`, `widgets/device_controls.rs` | Limite connue |
| Les plugins, sends, mute et swing ne sont pas modulables ; 8 modulateurs par canal et 16 cibles par modulateur (4 et 8 jusqu'au 11/12/2026 ; une version plus ancienne ne garde que les 4 premiers et 8 cibles) | `foniq-core/src/modulation.rs` | Limite connue |
| La courbe du LFO suit l'horloge de la vue affichée (Arrange, ou Perform depuis le 11/12/2026) ; à l'arrêt, sa phase peut différer de celle du moteur (la vitesse est la même) | `app/modulator_devices.rs` | Limite connue |

### Racks et follow actions

| Effet | Piste | Statut |
|---|---|---|
| Un rack ne contient que des effets intégrés : ni plugins, ni instruments, ni racks imbriqués | `foniq-core/src/rack.rs` | Limite connue |
| Sur une voie de plus de deux canaux, le rack ne travaille que la première paire ; les canaux 3 à 32 passent tels quels, retardés de sa latence, et ceux au-delà de 32 passent sans retard | `foniq-dsp/src/rack.rs`, `process` | Limite connue |
| Ajouter, retirer, déplacer ou contourner un effet du rack, ou changer un mapping, reconstruit le rack : les queues de delay et de reverb sont coupées | `domains/rack.rs` | Limite connue (écart avec Live) |
| Seuls les macros et les volumes de chaîne sont automatisables, pas les paramètres internes | `domains/rack.rs` | Limite connue |
| Pas de sidechain ni d'indicateurs de réduction de gain pour les effets d'un rack | `app/views_devices.rs` | Limite connue |
| Depuis le Browser, un rack enregistré s'ajoute en fin de chaîne ; depuis la barre d'un rack, il remplace son contenu. Ses étiquettes du Browser sont celles de l'Effect Rack | `app/rack_presets.rs` | Choix |
| Les follow actions sont déclenchées par le rafraîchissement de l'interface : une interface bloquée peut les retarder d'un pas (les gels dus aux écritures de réglages sont corrigés le 04/12/2026 ; `ui-stalls.log` note les autres) | `domains/perform/follow_actions.rs` | Limite connue |

### Prises, groupes, gel et MIDI

| Effet | Piste | Statut |
|---|---|---|
| Pas de déplacement ni de rognage dans une voie de prise | `widgets/timeline/take_lane.rs` | Limite connue (écart avec Live) |
| La voie d'un groupe n'accepte pas de dépôt d'échantillon (elle montre la sélection de temps et les prises en cours depuis le 11/12/2026) | `widgets/group_lane.rs` | Limite connue |
| Pas de prises MIDI : Arrange n'enregistre que l'audio | `app/audio_recording.rs` | Limite connue |
| Les parties montées se raccordent par un vrai fondu enchaîné de 4 ms depuis le 08/12/2026 (les deux Clips se recouvrent de ce temps, liés comme tout fondu enchaîné de l'Arrange) ; sans Clip à rejoindre, ou si c'est le même son au même endroit, la partie garde ses deux fondus de 4 ms. Le Clip rejoint est rallongé de 4 ms sous la partie, tant que son audio le permet | `domains/arrangement/takes.rs` | Limite connue |
| Une version antérieure à la gestion des prises ouvrant le projet jouerait les prises par-dessus le montage | champ `take_lane` du fichier de projet | Limite connue |
| Une piste gelée ne joue pas ses clips figés dans Perform : elle rejoue ses instruments | `engine_graph.rs` | Limite connue (Live fige aussi la vue Session) |
| Panic envoie un relâchement sur les 128 touches de chaque instrument, comme le Reset MIDI de Cubase ; il remet aussi pitch bend et modulation au repos, mais ne coupe pas les queues (réverbe, delay) | `engine_drain_commands.rs`, `app/midi_input.rs` | Choix |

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
  lecture ; depuis le 11/12/2026, Reset ne marque plus le projet modifié et ne
  prend pas d'étape d'annulation.
- Le témoin d'une piste, d'un groupe, d'un retour et du master reste allumé
  jusqu'au clic, comme dans Live. Celui d'un appareil s'éteint après trois
  secondes et n'existe que tant que sa carte est affichée.

### Petits écrans et grandes échelles

- Sous 700 px de hauteur d'interface, les pads de Perform sont aplatis et
  n'affichent que leur numéro ou leur nom, sans titre de surface.
- Quand le panneau du clip est bas, la voie de vélocité s'efface devant les
  notes (20 px plus tard depuis l'en-tête aminci du 11/12/2026), et le piano roll peut ne montrer que deux ou trois touches.
- La construction de section disparaît quand l'espace ne laisse pas 260 px à
  côté des pads.

### Fichiers déposés ensemble

- Les fichiers d'un dépôt atterrissent dans l'ordre de la sélection (07/12/2026) :
  chacun est décodé à son rythme, mais `DropGate` (`app/drop_gate.rs`) garde un
  fichier fini jusqu'à ce que ceux d'avant aient atterri ou échoué. Un échec (décodage,
  préparation, source Dropbox sautée) libère les suivants ; Échap et un autre
  projet vident les portes. Un fichier MIDI du dépôt ne compte pas dans la porte.
  Sans trou (07/12/2026, suite) : un dépôt commence à son point de dépôt
  (`drop_origins`) et chaque fichier suit la vraie fin du précédent, quelle que soit
  la durée estimée (`run_on`) ; un premier fichier en échec ne laisse pas de vide.
  Choix : un fichier fini avant ceux qui le précèdent attend (la place du
  suivant dépend de la vraie longueur du précédent) ; la barre d'état le dit
  (« … is ready and lands after the files selected before it »). Poser tout de suite
  puis déplacer coûterait un déplacement de clip (moteur, annulation) par fichier.
  Seule la seconde limite reste donc, comme choix.

### En-têtes de piste

| Effet | Piste | Statut |
|---|---|---|
| Un en-tête glissé fait défiler la liste des pistes (à moins de 32 px de son haut ou de son bas) et, depuis le 12/12/2026, celle des retours et du master (à moins de 14 px) | `app/header_drag.rs` | Corrigé (non vu) |
| Un effet se déplace dans sa chaîne, pas vers une autre piste ni entre chaînes d'un rack | `app/device_drag.rs` | Limite connue |
| Le glisser n'existe que dans Arrange, pas dans l'éditeur de Section ni dans Mix | `app/header_drag.rs` | Choix |

### Piano roll et doublement (12/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Déplacer le repère de départ d'un clip audio non bouclé ne raccourcit pas le clip : sa fin peut dépasser le fichier et rester silencieuse | `state/ui_types.rs`, `set_start_marker` | Limite connue |
| Un menu contextuel laissait la molette agir sur la vue derrière lui : tous la retiennent désormais, comme la liste d'un module de Grid | `app/views_shell.rs` | Corrigé le 14/12/2026 (non vu) |

### Step Sequencer (14/12/2026)

| Effet | Piste | Statut |
|---|---|---|
| Il écrit les notes du clip MIDI : pas de type de clip à part comme dans Live 13, donc pas de longueur, de vitesse ni de sens de lecture propres à une rangée | `domains/piano_roll/steps.rs` | Limite connue (écart avec Live) |
| Pas de voie de pitch bend par pas, pas d'ajout ni de réordonnancement de rangées ; les rangées qui n'ont pas 16 px de haut se font défiler à la molette | `widgets/step_sequencer.rs`, `app/views_step_sequencer.rs` | Limite connue |
| Changer la résolution ne déplace aucune note : deux notes d'un même pas n'en montrent qu'une. La voie du bas règle Velocity, Repeat et Chance de toutes les notes du pas depuis le 14/12/2026 ; Offset et Length aussi depuis le 29/12/2026 (Offset les déplace ensemble sans changer leur écart ni les sortir du pas) | `widgets/step_sequencer.rs` | Limite réduite le 29/12/2026 |
| « Steps » règle la longueur de la boucle : il n'apparaît que pour un clip bouclé | `app/views_step_sequencer.rs` | Choix |
| MPE (17/12/2026) : seule la zone basse est lue ; le geste d'une voix va au synthé soustractif seul (les autres instruments et les plugins l'ignorent) ; rien n'est enregistré ni affiché au piano roll, et il n'y a pas de sortie MPE. Un geste d'une note tenue sur un canal qui en tient deux n'agit que sur la dernière. Testé par des octets simulés, pas sur un vrai contrôleur | `foniq-core/src/mpe.rs`, `foniq-audio-io/src/midi_input.rs`, `foniq-instruments/src/synth.rs` | Limite |
| Multi-échantillons (17/12/2026) : les zones se posent par un dossier dont les noms disent la note (C4, 61) et la couche (v80, soft) ; pas d'éditeur de zones à la souris, pas de réglage par zone (accord, gain, boucle propres), pas de round-robin ; les zones se partagent les réglages du Sampler (découpe, boucle, enveloppes). Un fichier illisible à l'ouverture d'un projet est écarté (avertissement) et disparaît à la sauvegarde suivante. Seul l'écran de la carte Sampler est concerné : le Drum Rack n'a pas de zones. Essayé sur des sinus et des fichiers synthétiques, pas sur une vraie banque | `foniq-instruments/src/sampler.rs`, `sampler_layout.rs`, `app/update_media_samples.rs` | Limite |
| Sampler face à celui de Bitwig (22/12/2026) : découpage en tranches sans repères déplaçables à la main, sans grille calée sur le tempo (parts égales seulement), absent des pads et des zones multisample, analyse refaite à chaque chargement ; time-stretch à deux grains sans alignement de phase (battements possibles sur les sons tenus, attaques doublées à vitesse lente), sans calage sur le tempo ; pas de mode « cycles »; hauteur détectée sur le premier canal et l'échantillon principal seulement (pas les zones), tempo sur les fichiers assez longs ; éditeur de zones sans saisie de valeurs, ni ajout ou retrait d'une zone seule, ni réglage de la note Root seule, le temps Hold ne se règle qu'au potard (pas de point à glisser sur la courbe). La disposition « console » ne s'affiche qu'à partir de 960 × 200 ; non vue dans la vraie fenêtre | `foniq-instruments/src/sampler*.rs`, `widgets/sampler_console.rs` | Limite connue |
| Ableton Link (17/12/2026) : seuls le tempo et le départ/arrêt sont partagés, relevés au tick de l'interface (au mieux une dizaine de ms, jusqu'à la période de repos) ; pas de verrouillage de phase sur les mesures des autres, donc un départ tombe où on le demande, pas sur le prochain temps fort commun ; pas de `quantum` réglable. Deux sessions du même processus se trouvent et échangent (test `--ignored`) ; essayé ni avec Live ni avec un autre appareil. La compilation demande cmake et libclang (SDK C++ fourni par `rusty_link`) | `foniq-audio-io/src/link.rs`, `foniq-ui/src/app/link.rs` | Limite |

### Key Match et formes de dessin (26/12/2026)

| Limite | Piste | Statut |
|---|---|---|
| Key Match, mode Notes : la détection lit une seule note à la fois (80 à 1 200 Hz) ; un accord n'est pas corrigé, employer Transpose | `foniq-dsp/src/key_match.rs` | Assumée |
| Key Match retarde le son de 40 ms (compensées) ; jouer en direct à travers lui s'entend | `key_match.rs` | Assumée |
| Key Match : une tonalité relative (la mineur pour do majeur) a les mêmes notes, donc n'est pas transposée ; les formants ne sont pas préservés sur un grand écart | `key_match.rs` | Assumée ; son non jugé à l'oreille |
| Key Match, Gain, Cabinet, formes de dessin : non essayés à la souris dans la vraie fenêtre | interface | À vérifier |

## 4. Zones relues

- 29/12/2026 (troisième série) : sortie et entrée MIDI, synchronisation, MPE,
  Link, entrée audio ; import et export MP3 ; FLP ; audio vers MIDI ;
  enregistrement des fichiers ; mise à jour ; kits et presets ; prises, découpe,
  tempo ; formes d'automation et Key Match ; découpage et zones du Sampler ;
  flux d'état VST3.

- 29/12/2026 (suite) : réglages continus et choix des effets et instruments ;
  commandes de `foniq-session` et `foniq-cli` ; bypass des effets dans le
  moteur ; aller-retour DAWproject ; MIDI (effets, fichiers) ; import Ableton.

- 29/12/2026 : journaux du fuzz de nuit sur GitHub ; tous les effets intégrés
  balayés pour les sauts au changement d'un réglage ; vélocité des six synthés ;
  `foniq-session`, rack d'effets, import DAWproject et MIDI.

- 26/12/2026 : `foniq-session` et `foniq-cli` (entiers) ; instruments et effets
  de `foniq-dsp` (en partie) ; annulation, enregistrement et réouverture des
  instruments à échantillons.

- 15/12/2026 : tous les effets DSP et les dix instruments intégrés passés à
  des balayages de propriétés (blocs de 1 à 517 images, 1, 3 et 6 canaux,
  fréquences de 8 à 384 kHz, NaN, aller-retour des réglages, ordre des
  réglages, « reset égale instance neuve »), plus la liste de changements de
  mesure, le gain DAWproject, la chronologie des clips, l'écriture MIDI, les
  sauvegardes et le Step Sequencer. Relu sans défaut : chronologie des clips,
  écriture MIDI, `backup.rs`, Step Sequencer.

- 14/12/2026 : tempo de scène côté moteur, ce qui suit un instrument plugin ou
  un retour retiré, barre de presets, fichiers manquants et relien. Relu sans
  défaut trouvé : écriture et sauvegardes du projet, kits de batterie,
  désarmement d'une piste supprimée, clavier de l'ordinateur.

- 14/12/2026 : presets de rack lus dans un fichier, automation après un
  changement de rack ou d'instrument, messages qui échappaient au gel, gel et
  tempo, choix sans effet et annulation, noms de thèmes, export MIDI des scènes.
  Relu sans défaut trouvé : follow actions, export de stems, marqueurs de warp,
  enregistrement et overdub MIDI.

- 14/12/2026 : dessin de toute l'interface au rendu logiciel avec des valeurs
  aux extrêmes, ouverture de projets abîmés (réglages, boucles, câblage,
  doublons), lecture des fichiers MIDI. Non couverts : import DAWproject et
  fichiers audio corrompus.

- 14/12/2026 : raccourcis et relevés quand le rack est masqué, commandes de
  clip du piano roll (contrôleurs, gestes sans effet, départ d'un clip non
  bouclé), opacités dessinées par le piano roll. Non couverts : les autres
  dessins avec le rendu logiciel, qui panique sur toute couleur hors bornes.

- 13/12/2026 : messages de l'interface jamais envoyés, renommages dans le
  navigateur, import de fichier MIDI, doublement d'un clip, barre du piano
  roll. Non vus à l'écran : « Bounce In Place » et l'aide des boutons.

- 13/12/2026 : réglages aberrants de tous les effets et instruments (rien
  trouvé), annuler/rétablir/réouverture des pistes, clips, effets, automation,
  modulateurs, repères et grille, projets aux nombres absurdes, import
  DAWproject, saisies au clavier. Non couverts : clips audio à la géométrie
  aberrante, plug-ins externes.

- 12/12/2026 : grille de clips de Perform (gestes vides, annulation,
  rétablissement, réouverture), clips d'automation, accès aux vues de Perform.
  Non couverts : duplication d'une scène avec audio, clavier matériel.

- 12/12/2026 (seconde série) : annulation, rétablissement et réouverture sondés
  après chaque édition ; gestes sans effet ; résultats différés ; gel ; claviers,
  repères, fichiers manquants, reprise d'automation, export MIDI, patch de Grid.
  Non couverts : découpe d'une note ou d'un clip disparu (étape vide possible,
  inaccessible à la souris), audition, latence des plugins.

- 12/12/2026 (après la 1.2.0) : remplacement du projet (bounce, automation,
  boucle, Capture, apprentissage MIDI), annulation et moteur, pistes gelées,
  suppression d'un retour, changement de fréquence, réglages à pas entiers.
  Sondés sans défaut confirmé : réglages tirés au hasard, préréglages d'usine,
  aller-retour enregistrement. Non élucidé : ParametricEq, Vinyl et Rack
  diffèrent légèrement entre blocs d'une image et blocs longs.

- 12/12/2026 (avant la 1.2.0) : mise à jour intégrée, enregistrement et noms de
  fichiers, préréglages, kits de batterie, saisie des valeurs, repères, import
  MIDI, clips d'automation, clavier d'ordinateur, workflows du site et des versions.
- 12/12/2026 : piano roll et saisie pas à pas, décodage audio, import MIDI et
  DAWproject (entrées abîmées au hasard), étirement, détection et séparation
  (signaux extrêmes), encodeurs d'export, champs de renommage, noms de fichiers
  écrits, et 600 suites d'actions au hasard dans l'Arrange.

- 12/12/2026 (modules Wavetable et Sampler) : voix et effet de Grid, filtres et
  effets à rebouclage face aux valeurs non finies, affichages à bornes
  calculées, découpe, copie et jonction de clips (actions tirées au hasard),
  raccourcis sous l'éditeur Grid, étirement. Sondés sans défaut trouvé :
  lecture de projets abîmés, fichiers MIDI aléatoires, Sampler et Drum Rack.
  Non relus : audition, latence des plugins.
- 12/12/2026 : boutons marche/arrêt de Settings (clavier d'ordinateur), gestes de la surface de Grid (molette, pavé tactile, double clic, réouverture).

- 11/12/2026 : boîtes de dialogue (clavier, molette, Échap), retrait et
  déplacement dans un rack, molette et annulation, modulation de Grid..

- 11/12/2026 : éditeur et voix de Grid, Capture (faders, instruments), sélection
  des clips d'automation, superpositions sur la zone de travail, cibles d'un
  rack. Non relus : audition, observation des appareils, compensation de
  latence.

- 11/12/2026 (Grid, habillage) : carte et éditeur Grid, voix de l'instrument, annulation des réglages d'appareil, raccourcis des clips d'automation.
- 13/12/2026 : aller-retour DAWproject champ par champ et import de fichiers d'autres logiciels, pré-écoute, saisie pas à pas et clavier d'ordinateur ; sondes aléatoires (annulation, réouverture, lecture en direct contre rendu, vues, lanceur, fichiers MIDI). Les « probables » déjà relevés sur la Capture des réglages, le lancement « At End » et le saut calé pendant un changement de tempo sont corrigés dans le code. Reste non relus : compensation de latence, observation des appareils. DAWproject n'écrit toujours ni appareils ni automation de piste.
- 11/12/2026 (8e passe) : environnement Grid neuf (patch, voix, appareils, domaine, éditeur, sauvegarde, annulation, copie de piste), remise à zéro d'un projet, ajout rapide.
- 11/12/2026 (7e passe) : ajout rapide (Ctrl+P), saisie pas à pas, saisie de valeurs au clavier, repères, fondus, séparation en stems, remise à zéro d'un projet. Les deux défauts alors probables sont corrigés (8e passe).
- 11/12/2026 (6e passe) : piano roll, marqueurs de warp et de transitoires, transport, scènes, chaînes de rack, automation, contrôleurs MIDI, Capture des réglages. Probables, non corrigés : Capture n'enregistre ni les paramètres d'instrument ni les autres faders de la sélection qui suivent celui qu'on déplace ; le crayon d'automation annonce le total des points de la voie (un test l'attend).
- 11/12/2026 (5e passe) : presse-papiers, découpe et suppression de plage, création de clips MIDI, chargement d'un instrument plugin. Choix confirmé le 11/12/2026 : après un rectangle, Suppr retire les clips entiers et Couper la plage seule ; ne pas le changer.
- 11/12/2026 (4e passe) : bounce, gel et aperçu de projet (rien trouvé), découpe aux marqueurs et vers un Drum Rack, duplication, mute de clip, repères, retrait d'un effet, d'un instrument et d'un retour (références restantes). Relevé, non changé : l'automation d'un effet retiré reste sur la piste, nommée « Missing effect » ; un instrument plugin remplacé par un autre plugin n'a pas été relu. Non relus : observation des appareils, compensation de latence, capture.
- 11/12/2026 (3e passe) : export MIDI de l'Arrange et des scènes, import MIDI (plan et destination), effets MIDI, enveloppe de gain (rognage, jonction, bornes source, découpe, export DAWproject), jonction des clips. Relevé, non changé : un clip dont le seul traitement est une enveloppe de gain part en DAWproject avec son fichier d'origine et l'enveloppe en commentaire, qu'un autre logiciel ignore (choix qui garde la courbe éditable à la réouverture).
- 11/12/2026, navigateur : sélection (clic, Ctrl, clic droit), lieux Pinned, Recent et tags, arbre des dossiers, recherche. Pré-écoute audio et MIDI du moteur survolée : rien trouvé.
- 11/12/2026 : les deux défauts « probables » du moteur relevés le 10/12/2026 (ci-dessous), confirmés à la lecture et corrigés.
- 10/12/2026, engine : lanceur de clips (lancement, lots, prise, édition en lecture), tempo et transport, métronome et décompte, rendu hors ligne, lecture audio et MIDI des clips, horloge des modulateurs. Cinq défauts corrigés (chapitre 5). Probables, non reproduits : à la fin d'une prise de longueur libre, un lancement « At End » en attente sur la même piste garde son ancienne échéance (`engine_clip_record.rs`, `finish_record_events`) ; un tempo changé pendant la lecture alors qu'un saut calé attend à un échantillon de là pourrait le laisser en attente (arrondis différents dans `keep_arrange_beat`). Non relus : audition, observation des appareils, compensation de latence, capture.

- 10/12/2026 : barre de transport (Swing), `rack.rs` sur plus de deux canaux, filtre de `hybrid_voice.rs`, glisser de clips (`drag_steps.rs`).

Le 10/12/2026, import MIDI, racks et préréglages de rack, Drum Rack, fichiers
manquants, clavier de l'ordinateur et enregistrement MIDI. Défaut de l'overdub au
chapitre 5, correction
compilée et testée le 10/12/2026. Rien trouvé ailleurs. La limite de
l'arrondi à 4 temps de l'import MIDI est levée (chapitre 5, compilé et testé).

Le 10/12/2026, MIDI learn, follow actions, prises, warp, transitoires, découpage en
Drum Rack, fondus, duplication, mute et gel de piste. Défaut du bounce sur place au
chapitre 5, correction
compilée et testée le 10/12/2026. Rien trouvé ailleurs. Le bounce sur place
supprimait sans avertir les Clips Perform et les sections de la piste : une fenêtre
demande confirmation (compilé et testé, non vu à l'écran).

Le 10/12/2026, plages et mixeur : coupe, suppression et recouvrement des clips,
groupes et retours, scènes et grille de Perform. Défauts trouvés au chapitre 5,
corrections
compilées et testées le 10/12/2026. Rien trouvé dans les scènes ni la grille.

Le 10/12/2026, saisies et piano roll : transport de l'interface, saisies numériques,
messages du piano roll, lecture et écriture des fichiers MIDI, repères. Défauts
trouvés au chapitre 5, corrections
compilées et testées le 10/12/2026. Rien trouvé dans les
fichiers MIDI.

Le 10/12/2026, copie et automation : presse-papiers des clips, points d'automation,
copie d'un clip d'automation vers une autre piste. Défauts trouvés au chapitre 5,
corrections
compilées et testées le 10/12/2026.

Le 10/12/2026, transport : lecture, saut, boucle, tempo, métronome et décompte du
moteur ; prise MIDI en overdub. Défauts corrigés : la boucle et le tempo changé
pendant la lecture (chapitre 5).

Le 10/12/2026, effets MIDI et routage : `midi_effects.rs`, son habillage des
instruments (`midi_fx.rs`) et les rendus qui les construisent ; `routing.rs`,
choix et restauration des sidechains, MIDI From, solo. Défauts trouvés : solo
d'un groupe et tonalité à l'aperçu (chapitre 5). Rien trouvé dans l'arpégiateur,
Chord, Velocity, Humanize ni les boucles de routage.

Le 10/12/2026, suite : dans le core, les voies d'automation, le tempo, les follow
actions, la géométrie de boucle des clips et l'enveloppe de gain avec tous les
endroits qui écrivent ou rejouent le son d'un clip. Défauts trouvés autour de
l'enveloppe seulement (chapitre 5). Non relus : `midi_effects.rs`, `onset.rs`,
`routing.rs`, `warp_marker.rs`.

Le 10/12/2026, recherche de bugs dans le moteur et l'interface : le travail non
commité récent (molette des potards, scope sorti sur l'Arrange, hauteur de la
voie de vélocité, Granular Synth, retard de piste, MIDI en direct) et tout le
trajet du drapeau « muet » d'un clip (moteur, Join, lanceur, Sections, capture,
exports). Rien trouvé dans le retard de piste, le MIDI en direct ni les endroits
où le Granular Synth doit suivre le Hybrid.

Le 05/12/2026 (Convolution Reverb) : la fabrique d'effets et ses appelants
dans l'interface (presets, rack, ajout d'appareil, écran d'accueil) ; les
cartes « image » (Vocoder, Cabinet, Vinyl) et « simples ». Trouvé : effets
construits à chaque image par la barre de presets (corrigé). À surveiller :
`devices.rs` construit encore un effet à l'ajout pour lire sa latence, et
`welcome.rs` pour les paramètres d'un retour (une fois par action).

Le 05/12/2026, essais de plantage par entrées hostiles (tests ajoutés, voir
chapitre 5) : les 31 effets intégrés (fréquences de 8 à 384 kHz, 1 à 16
canaux, blocs de 0 à 2048 trames, tampon de longueur non multiple des canaux,
réglages hors bornes, NaN, infinis, échantillons empoisonnés, sidechain de
toute forme) et les 9 instruments (les 256 valeurs de hauteur et de vélocité,
décalages hors du bloc, pitch bend et modulation non finis, échantillons
vides, d'une trame, de 12 canaux, à 0 Hz) n'ont montré aucun panic ni sortie
non finie. Lecteur de fichiers MIDI (20 000 fichiers abîmés) et analyse des
messages MIDI en direct (toutes les suites de trois octets), rendu hors ligne
de clips hostiles (hauteurs > 127, temps non finis, boucles inversées, tempos
de 1 et 999 BPM, 4000 notes sur un temps) et ouverture d'un projet endommagé
de bout en bout (chargement, vue, rendu, sauvegarde) : trois défauts trouvés
et corrigés. Non couvert : le dessin des canevas (piano roll) avec ces
valeurs, qui demande une fenêtre ; il ne fait que des calculs en flottants.

Le 04/12/2026, travail du thread de l'interface pendant la lecture (`handle_tick`,
auto-sauvegarde, écritures de fichiers, pointeurs d'état des plugins) : les
écritures synchronisées de `ui.json` et `plugins.json` sont corrigées (chapitre
5) ; thèmes, presets et kits s'écrivent sur clic ou hors du thread. Probable,
non confirmé dans l'application : `capture_device_state` lit un plugin chargé
sans le pont par un pointeur brut ; il n'est sûr que tant que le moteur garde
l'instance (vrai dans l'application, faux dans un test sans moteur, où la
capture plante). Un plugin isolé (pont) peut faire attendre la sauvegarde
jusqu'à 10 s sur le thread de l'interface : `ui-stalls.log` le dirait.

Le 04/12/2026, Hybrid Synth (`hybrid.rs`, `hybrid_voice.rs`, sa carte) :
temps réel (aucune allocation au rendu, tables d'ondes construites à la
création), NaN et dénormaux, voix mono et legato, glide lent (bloquait sur
l'arrondi, corrigé avant livraison), enveloppe AD avec un palier à zéro (ne
finissait pas, corrigé avant livraison).

Le 04/12/2026, charge du moteur à l'arrêt (`engine_graph.rs`, `engine_chains.rs`,
`render_pool.rs`, `effect_sleep.rs`, rendu des instruments à l'arrêt) : défauts
corrigés ci-dessus, coût fixe restant noté au chapitre 3.

Le 03/12/2026, entrée MIDI matérielle de bout en bout (ports, analyse des
messages, touches tenues et pédale, commandes du moteur, files de notes des
hôtes CLAP, VST3 et du pont) : défaut corrigé ci-dessous.

Le 03/12/2026, lecture des clips audio par le moteur (`playback_source.rs`,
`render_audio_of`), suivi du tempo des clips warpés (`app/media_import.rs`,
`engine_clip_tempo.rs`), décomptes et bornes des prises de clip, aperçu de
l'écran d'accueil. Reste noté : un export lancé avant l'arrivée d'un nouvel
étirement rend l'ancien à l'ancien tempo.

Le 03/12/2026, sûreté du calcul multi-cœur et du callback audio
(`render_pool.rs`, `engine_chains.rs`, `audio_stream/callback.rs`, rôle audio
CLAP sur les fils) et valeurs non finies dans la chaîne : voir l'historique.
Revue de conception des graphes d'instruments et d'effets contre la charte
(`docs/charte-graphique`) : écarts listés au chapitre 3.

Le 03/12/2026, changement de fréquence de la sortie (`app/audio_settings.rs`,
`audio_stream.rs`, `stream_config.rs`) et paramètres matériels du CPAL ALSA
embarqué : la fréquence demandée était prise « au plus proche » sans contrôle
(corrigé), la conversion du projet ne se fait que s'il contient du son
(voulu) ; une sortie reconfigurée hors ASIO n'a pas de repli (refusée, elle
garde l'ancienne).

Le 02/12/2026, pré-écoute du navigateur (`engine_audition.rs`, préparation
WARP) : une boucle en WARP a un fondu de 5 ms à chaque tour (voulu, pour ne pas
dériver du projet) ; rien d'autre relevé.

Le 02/12/2026 : Mallets, Plucked String et Analog Drums (réglages, points à la
souris), presets d'usine mesurés, placement des menus contextuels, fenêtre Missing Files
(recherche, relien, annulation, nouveau projet),
installation des mises à jour (remplacement et retour en arrière, fichiers
laissés), séparation en stems (somme, silence, clip changé entre-temps).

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

Le 09/12/2026 : Granular Synth (sources, voix, carte, presets) ; la prise en
charge des instruments par le fichier de projet et la relecture y a été vérifiée.

Le 30/11/2026 : ordre des pistes et des groupes dans Arrange (ajout,
sélection, glisser des en-têtes, menus contextuels, annulation).

## 5. Historique des corrections

### 01/01/2027 — vumètre général souvent rouge, fuzz de nuit

- Vumètre général : le calcul est juste (crête de la sortie, en dBFS) ; les démos
  montent à -1 ou 0 dBFS. Le rouge commençait à -3 dBFS, il commence désormais à
  -1 dBFS (barre de contrôle, en-têtes de piste, cartes d'appareils). La table de
  mixage reste rouge à partir de 0 dBFS.
- Fuzz de nuit : « Interface messages » échoue sur `main`, qui n'a pas encore les
  corrections. Les 1 200 graines des nuits des 28, 29 et 31/12 et du 01/01 passent
  sur `automation-keymatch-fixes`.
- Captures du README refaites en 1.3.1 ; la légende d'Arrange annonçait un Vinyl
  et un Cabinet que la démo n'a plus.

### 29/12/2026 (après le push) — CI : Clippy

La CI prend le Rust stable du jour (1.101.0), la machine de développement la 1.93 :
Clippy y échouait depuis trois commits sans que rien ne le montre en local. Trois
remarques corrigées, sans effet sur le comportement : `then_some` dans
`foniq-dawproject` (`import.rs`) et dans la grille de pas, module de tests de
`fader.rs` déplacé en fin de fichier.

### 29/12/2026 (troisième série) — vingt-deux bugs, trois limites

Fichiers audio et projets :

- Export MP3 : la fin du son était coupée.
- Export MP3 : une trame muette en tête et aucune indication du délai de
  l'encodeur. Le fichier porte désormais l'en-tête LAME.
- Import MP3 et Ogg : le silence ajouté par l'encodeur n'était pas retiré.
  Dans un projet existant, un clip MP3 commence de ce fait 25 à 50 ms plus tôt.
  L'amorce AAC/M4A reste (bibliothèque).
- Enregistrer à travers un lien symbolique remplaçait le lien par un fichier, et
  les permissions étaient perdues.
- `.flp` : un titre hors du latin 1 était mal lu.
- Conversion en MIDI et correction de hauteur : les notes graves n'étaient pas
  entendues à 96 et 192 kHz.

MIDI, entrée audio et synchronisation :

- Sortie matérielle : notes et pédale tenues au changement de port ou à la
  fermeture.
- Sortie matérielle : supprimer une piste (ou l'annulation qui la rejoue)
  laissait ses notes tenues sur l'appareil.
- Sortie matérielle : les messages d'un même bloc pouvaient partir dans le
  désordre.
- Entrée : une note-off arrivée après une nouvelle note sur le canal était jetée.
- MPE : relâcher une ancienne note effaçait les gestes de la plus récente.
- Synchronisation : un départ entre deux doubles croches décalait l'appareil.
- Link : un tempo refusé par Foniq était renvoyé aux autres participants.
- Entrée audio : un retard accumulé restait pour toujours.

Interface :

- Saisie d'un diviseur de tempo : « 1/8 », tel qu'il est affiché, valait 1.
- Join d'un clip warpé : lecture à l'échantillon le plus proche, différente de la
  lecture.
- Formes d'automation : le glisser d'une ligne ou d'une onde cessait de suivre
  hors de la voie.

Sampler :

- Annuler le déplacement d'une coupe ou d'une zone démontait et rechargeait tout
  le projet dans le moteur (plugins rechargés, fenêtres fermées, son coupé).
- Les zones dont le fichier manquait revenaient à l'enregistrement après qu'on
  les avait remplacées ou effacées.
- Charger un multisample ou « Clear zones » ne marquait pas le projet comme
  modifié et ne s'annulait pas : on pouvait quitter sans qu'on propose
  d'enregistrer.

Plugins :

- VST3 : une position absurde demandée par un plugin dans son flux d'état
  plantait l'hôte.
- Effet mis en bypass pendant que son plugin se reconfigurait : au retour, le son
  direct retombait presque au silence avant de remonter. Régression du fondu de
  bypass de la série précédente, restée invisible parce que seuls les tests
  `--lib` de `foniq-plugin-host` avaient été lancés (`tests/recovery_processing.rs`).

Limites levées (chapitre 3) :

- La sortie MIDI matérielle envoie la molette de hauteur, la molette de
  modulation et l'aftertouch de canal écrits dans les clips.
- Import MIDI : les molettes écrites sur une piste sans note rejoignent les notes
  de leur canal.
- « Missing Files » liste aussi les échantillons disparus des Samplers, pads,
  tables d'Hybrid et modules de The Grid, et les relie.

Lignes périmées du chapitre 3 corrigées (rien à changer dans le code) : nombres
d'un `AddClip`, Trim de plusieurs clips, mesures des Sections, contrôleurs à la
Capture.

Constaté : `app/views_perform.rs`, `views_perform_pads.rs`,
`views_perform_instrument.rs`, `views_perform_playhead.rs`,
`views_perform_record.rs`, `views_perform_sections.rs` et
`domains/perform_tests.rs` ne sont déclarés nulle part, donc ni compilés ni
testés. Laissés en place.

### 29/12/2026 (suite) — vingt autres bugs

Son (les sauts mesurés par balayage) :

- Sustain d'une note tenue : il sautait (Sampler, FM, Wavetable, Granular et
  les autres enveloppes), puis de même dans Hybrid ; il glisse désormais.
- Sampler : déplacer Start ou End, ou changer le type de filtre, Stretch,
  Freeze ou Loop, claquait sur une note tenue (fondu de 2 ms).
- Hybrid : Resonance et Character glissent.
- Phaser : Stages (fondu de 20 ms) et Centre, Depth, Feedback, Mix.
- Reverb (Low Cut, High Cut), Saturator (Post Filter), Imager (croisements),
  Auto Pan (Shape), Transient Shaper (Output, Attack, Sustain).
- Mettre un effet en bypass coupait le son traité d'un coup : fondu de 64
  échantillons, comme à la réactivation. Deux tests du moteur qui attendaient la
  coupure instantanée vérifient maintenant le fondu puis le son direct.

Ligne de commande :

- `set_track_instrument`, `set_sampler_source` et `set_drum_pad` sur une piste
  audio remplaçaient ses clips par un instrument muet : refusés.
- `add_note_clip` sur une piste audio créait un clip qui ne joue jamais : refusé.
- Régler un effet enregistré par une ancienne version mettait à zéro les
  réglages absents au lieu de leur valeur par défaut.
- `save_as` et `--save` vers `morceau.als` (ou `.json`…) écrivaient un projet
  Foniq par-dessus ce fichier : `.foniq` est ajouté, comme dans l'interface.

Imports :

- Ableton : une piste coupée arrivait non coupée (`<On>` du mixeur lu à la place
  de `<Speaker>`). La fixture de test reproduit maintenant les deux éléments.
- Ableton : les effets et automations non repris n'étaient pas signalés.
- MIDI : un fichier dont le seul changement de tempo vient après le début
  s'ouvrait tout entier à ce tempo au lieu de 120 jusque-là.

### 29/12/2026 — fuzz de nuit, réglages qui claquaient, session et imports

Fuzz de nuit (GitHub) :

- Un projet abîmé avec un pan ou un gain non fini ou hors bornes faisait
  planter l'interface au dessin d'un potard (`lyon`, « p.x.is_finite() »). Gain,
  pan et envois sont bornés au chargement, et le potard borne ce qu'il dessine.

Session et CLI :

- Le rendu et la lecture de la CLI ignoraient toute l'automation.
- `set_bpm` est refusé avec une piste gelée ou une voie de tempo ; les clips
  étirés gardent leurs temps quand le tempo change.
- L'enregistrement garde une copie de la version écrasée ; `--save` n'écrit plus
  après une commande refusée.
- Le message d'un rendu silencieux parle de l'Arrange, plus de la pré-écoute.

Son :

- Pitch Shifter : clic à chaque grain dès qu'il transposait (fondu inversé), et
  en tournant le réglage.
- Synthés : rejouer une note tenue avec une autre vélocité ne saute plus (suivi
  en 5 ms).
- Réglages de niveau ou de mélange appliqués d'un coup, désormais lissés :
  Ring Modulator (Mix), Frequency Shifter (Mix, et Shift passant par zéro),
  Cabinet (Mix, Output, et fondu de 20 ms pour Cabinet, Mic et Distance),
  Tremolo, Multiband Dynamics, Parametric EQ, Transient Shaper, DeEsser
  (Output, Listen), Microshift (Mix), Vocoder (Mix, Gain), Vinyl (Wow, Mix),
  Grid FX (Mix, Output). Test : `foniq-dsp/tests/turned_knobs.rs`.

Rack et import :

- Effect Rack : une bande Spectral intérieure n'avait jamais son étage ; les
  paramètres à partir de 100 d'un effet intérieur visaient l'effet voisin.
- DAWproject : dans un clip imbriqué, seul le premier audio était lu, à la
  mauvaise place.

Limites réduites : générateur et signature, Offset et Length du Step Sequencer,
changements de tempo d'un fichier MIDI.

### 26/12/2026 (nuit) — Distorsion et constats des agents

- Key Match : la partie sèche du Mix est retardée comme la partie traitée ; rien n'est corrigé tant que la piste en sidechain n'a pas donné de tonalité.
- Session : annuler un changement de tempo laisse la tête et la boucle sur leurs temps.
- Ligne, Sinus, Carré : la courbe hors de la zone tracée ne change plus.
- DAWproject ouvert par la session : les médias manquants sont signalés.

### 26/12/2026 (soir) — cinq corrections

- Sampler et Drum Rack : rejouer ou voler une voix qui sonne ne claque plus ; son dernier niveau s'éteint en 2 ms (`a_note_played_again_does_not_click`, qui échoue sans le correctif : saut de 0,80).
- Flanger et Chorus : Delay, Depth, Feedback et Mix glissent en 20 ms au lieu de sauter (`a_turned_knob_glides_instead_of_crackling`). Rate n'est pas concerné.
- Frequency Shifter : les historiques de 8 canaux sont faits d'avance, plus d'allocation sur le thread audio ; au-delà, le canal reste tel quel.
- Session : au changement de tempo, la boucle et la tête arrêtée restent sur leurs temps (`a_tempo_change_leaves_the_stopped_playhead_and_the_loop_on_their_beats`).
- `foniq-cli` : `--live` sans `--play` lit les commandes comme `--stdin` au lieu de les ignorer.

- Arrange : ce qui reste d'un clip de notes recouvert, découpé ou muté par plage ne commence plus après 16 384 temps (il revenait sur ses voisins à la réouverture). Trouvé par la graine de fuzz 20808000001 ; `what_is_left_of_an_overwritten_clip_starts_within_the_limit`.

Restes du découpage de `foniq-project` retirés : l'exemple `empty_project` et les anciens tests (`damaged_files`, `format_freeze`, `project_format_v1`, `compat`), déplacés dans les nouvelles crates, ne compilaient plus. Les anciennes copies dans `foniq-project/src` ne sont plus compilées mais restent à supprimer.

Compilation réparée : le binaire `project-format-v1-proof`, resté en double dans `foniq-project` après la création de `foniq-project-file`, est supprimé.

### 26/12/2026 — clap, vélocité en couleurs, bugs des agents, fuzz de nuit

- Corrigé : le Decay du clap d'Analog Drums était celui de la caisse claire
  (`CLAP_DECAY` ajouté ; les anciens projets gardent leur son).
- Corrigé (fuzz de nuit) : un clip de notes dupliqué ou déplacé très loin était
  replacé au rechargement.
- Corrigé : retirer une piste par la session laissait ses références ; changer
  d'instrument laissait le plugin ; rendu sans durée d'un Arrange sans fin.
- Corrigé : Mallets, rejouer ou voler une barre claquait ; Plucked, dénormaux.
- Corrigé : l'annulation ne rechargeait pas le son d'Hybrid ; la wavetable
  rouverte était rééchantillonnée ; zones de Sampler et clips non résolus
  perdus à l'enregistrement.
- Corrigé : « Mises à jour » s'affichait avec un carré à la place du « à ».
- Limites levées : clip au-delà de 16 384 temps, valeurs non finies des
  modulateurs, groupes d'un Live Set listés après leurs pistes.

### 22/12/2026 — clavier d'ordinateur : note rejouée au changement de vue

- Corrigé : changer de vue touche enfoncée relâchait la note puis la
  répétition du système la rejouait. La touche est retenue jusqu'à son
  relâchement.
- Vérifié par des tests d'enregistrement et de réouverture : potards, tranches
  et son du Sampler ; wavetable importée d'Hybrid.
- Mitraillage des pads : aucun décrochage audio signalé par l'application.

### 22/12/2026 — Restant : craquements en mitraillant un pad

- Signalé après correction. Non reproduit : le signal calculé (instrument, puis
  moteur avec le kick) n'a pas de cassure de plus qu'une frappe seule.
- Pistes : décrochages de la sortie audio (compteur dans l'info-bulle CPU),
  casque Bluetooth, tampon de 512 échantillons.
- Mis de côté le 22/12/2026 : pas encore essayé avec la carte son.

### 22/12/2026 — Analog Drums : craquement à la refrappe

- Corrigé : rejouer un tambour qui sonnait encore (Sustain, long Release)
  coupait son onde net, puis le niveau repartait de zéro. La nouvelle frappe
  part désormais du niveau en cours et les deux sons se croisent en 8 ms ;
  Sustain est figé à la frappe, comme Attack.
- Non vérifié : à l'oreille.

### 22/12/2026 — Analog Drums : craquement d'attaque

- Corrigé : avec une attaque nulle ou très courte, la frappe craquait. Elle
  entre désormais en 1,5 ms au minimum ; l'attaque est figée à la frappe, la
  modifier ne fait plus sauter un tambour qui sonne.
- Non vérifié : à l'oreille.

### 22/12/2026 — Analog Drums : une couleur par pad

- Chaque tambour a sa couleur, reprise par son pad, sa barre Decay, son
  enveloppe, ses potards et son onglet.

### 22/12/2026 — Analog Drums : potards trop petits

- Corrigé : les réglages s'affichaient en petites lignes. Ils reprennent la
  taille des autres instruments ; les pads sont réduits pour leur faire place.

### 22/12/2026 — Analog Drums : enveloppe ADSR par tambour

- Ajouté : Attack, Sustain et Release par tambour ; la courbe du tambour joué
  (pad, clavier d'ordinateur ou MIDI) remplace le graphe Decay, qui reste sur
  l'onglet Kit. Sustain à 0 (défaut) : le son est celui d'avant.
- Limites : la lecture des clips ne change pas l'onglet affiché ; le Clap suit
  le Decay de la Snare ; les deux charlestons et les deux toms partagent leur
  enveloppe.
- Non vérifié : à l'oreille ; les gestes dans l'application.

### 22/12/2026 — fuzz étendu, couleurs, grains animés, Analog Drums

- Fuzz à graines ajouté pour les 10 instruments, tous les effets et les
  fichiers de wavetable (`FONIQ_FUZZ_SEEDS`). Aucun plantage trouvé
  (20 000 à 50 000 graines demandées).
- Couleurs : EQ par bande comme le Parametric EQ ; Wavetable, FM, Granular et
  Subtractive par section (`widgets/section_hue.rs`).
- Granular : les grains qui sonnent s'affichent sur le scope de la source.
- Analog Drums : 12 réglages (niveau par tambour, Clap Tone et Spread, Open
  Length, Tom Tune et Sweep, Cym Tone), rangés en onglets par tambour ;
  toucher un pad ouvre le sien. Les valeurs par défaut gardent le son d'avant.
- Limites : 32 grains affichés au plus, partagés entre les voix ; pas de
  panoramique par tambour ; le fuzz des effets ne couvre pas le sidechain.
- Non vérifié : à l'oreille ; l'animation et les gestes dans l'application.

### 22/12/2026 — clavier d'ordinateur muet hors d'Arrange

- Corrigé : le clavier MIDI d'ordinateur ne jouait que dans la vue Arrange. Il
  joue maintenant aussi en Perform et Mix (comme Ableton Live). Activé, ses
  touches passent avant le lancement de clips en Perform.

### 22/12/2026 — Hybrid : wavetable en 3D, couleurs, bibliothèque

- Ajouté : l'oscillateur Wavetable se dessine en profondeur ; une couleur par
  section ; bouton « Library » sur le scope (tables d'usine et importées, avec
  aperçus 3D, et import). Le fichier importé est copié dans le dossier de
  réglages (`wavetables`) et enregistré avec le projet (`table`).
- Limites : 64 tables importées affichées ; ni renommage ni suppression depuis
  la bibliothèque ; Timbre ne change rien quand une table précise est choisie.
- Non vérifié : à l'oreille ; les gestes et l'import dans l'application.

### 22/12/2026 — têtes de lecture et bouton « Fit »

- Ajouté : le scope montre où le Sampler lit (un trait par voix, ou par grain,
  d'autant plus haut et vif qu'il s'entend), 50 fois par seconde pour la piste
  affichée. Les zones d'un multisample n'ont pas de trait.
- « Sync N BPM » devient « Fit N → M BPM » (son → projet).

### 22/12/2026 — scope du Sampler sur la vue Arrange

- Ajouté : un bouton dans l'en-tête de la carte envoie la forme d'onde (ou la
  carte des zones) par-dessus l'arrangement, comme pour le Parametric EQ. Un
  seul scope sorti à la fois. Le zoom y est distinct de celui de la carte.
- Non vérifié : le rendu et les gestes dans l'application.

### 22/12/2026 — zoom sur la forme d'onde du Sampler

- Ajouté : Ctrl + clic gauche zoome ×2 au pointeur ; en gardant le bouton,
  monter ou descendre zoome, glisser de côté fait défiler ; « show all » revient
  au son entier. Le zoom n'est pas enregistré avec le projet.
- Non vérifié : les gestes à la souris dans l'application.

### 22/12/2026 — tranches à la souris, valeurs glissables

- Ajouté : les coupes du Sampler se glissent sur la forme d'onde ; un
  double-clic en ajoute ou en retire une (comme le Simpler de Live). Elles sont
  enregistrées avec le projet (`cuts`, champ facultatif), annulables et prises
  en compte à l'export. Slices et Gain se glissent comme Sensitivity.
- Choix : une fois les coupes placées à la main, Sensitivity et Slices laissent
  la place au bouton « Manual N × », qui revient aux coupes automatiques.
- Non vérifié : à l'oreille ; les gestes à la souris dans l'application.

### 22/12/2026 — densité, zero crossing, détection et zones du Sampler

- Ajouté : Density (2 à 8 grains), Zero-X (les coupes vont au passage par zéro
  le plus proche, à 5 ms près, sans changer les réglages), détection de la
  hauteur et du tempo, carte des zones à glisser.
- Corrigé : déplacer un potard sans effet sur les coupes ne les recalcule plus.
- Non vérifié : à l'oreille ; les gestes à la souris dans l'application.

### 22/12/2026 — Freeze, grains, couleurs du Sampler

- Ajouté : Freeze, Position et Motion (tirage à germe fixe : un export se
  répète) ; couleurs par section ; Sensitivity se règle en glissant sa valeur.
- Évité : une voix One-shot gelée n'aurait jamais fini ; le relâchement de la
  touche la termine désormais (test).
- Non vérifié : à l'oreille ; le glisser à la souris dans l'application.

### 22/12/2026 — time-stretch du Sampler

- Ajouté : réglages Stretch, Speed (0,25 à 4) et Grain (10 à 200 ms). Deux
  grains croisés par voix, sans allocation ; à vitesse et hauteur d'origine le
  son est inchangé. Le rebouclage passe par un modulo : un pas plus long que la
  boucle ne la fait plus sortir de ses bornes. Fuzz : 60 000 séquences.
- Non vérifié : à l'oreille (qualité non jugée) ; l'onglet Stretch ouvert, que
  la galerie en arrière-plan ne permettait pas de cliquer.

### 22/12/2026 — découpage en tranches du Sampler

- Ajouté : tranches aux attaques ou en parts égales, jouées à partir de la note
  Root ; analyse hors thread audio, carte de 64 tranches copiée par la commande
  `SetSamplerSlices` (ni allocation ni libération sur le thread audio) ; même
  découpage à l'export. Fuzz étendu (60 000 séquences).
- Non vérifié : à l'oreille et à la souris dans l'application ; analyse d'un
  échantillon de plusieurs minutes (mémoire et durée non mesurées).

### 22/12/2026 — volume du Sampler, fuzz, trois limites d'import

- Sampler : le potard « Volume » (ancien « Gain ») est sous l'enveloppe d'amplitude à toutes les largeurs ; il n'existait que sur les cartes étroites.
- Tests de comportement (`sampler_behaviour_tests.rs`) et fuzz à graines (`sampler_fuzz_tests.rs`, `FONIQ_FUZZ_SEEDS`) : 60 000 séquences sans panique ni valeur non finie.
- Limites levées : solo et groupes d'un Live Set, signatures d'un fichier MIDI, puis Hold et gain au-delà de 0 dB du Sampler.
- Carte du Sampler : disposition « console » sur carte large (mode à gauche, forme d'onde au centre avec hauteur, filtre et enveloppe dessous, sortie à droite). Corrigé au passage : la galerie de développement (`--features dev-gallery`) ne compilait plus.
- Zone relue : `foniq-instruments/src/sampler*.rs`. Aucun bug trouvé.

### 17/12/2026 — traduction de l'interface (socle) et manuel à jour

Socle `i18n` (Fluent, `locales/en.ftl` et `fr.ftl`), réglage de langue dans Settings > Appearance,
écran d'accueil traduit (modèles et résumé avec pluriels). Tests : mêmes clés et mêmes variables
dans chaque langue, pluriels, langue inconnue lue « Auto ». Limite connue : le reste de l'interface
reste en anglais (menu Fichier, noms des pages de Settings et page Apparence traduits ensuite) ; vu par vous à l'écran le 17/12/2026 (« c'est ok ») ; les largeurs fixes des autres zones restent à vérifier quand elles seront traduites.
Manuel (FR et EN) : MPE, Multi du Sampler, Parametric EQ, Ableton Link, langue, menu des scènes,
trois termes au glossaire. Mise en page non vérifiée ; MPE non essayé sur un vrai contrôleur.

### 17/12/2026 — couleur d'un clip (Arrange) non affichée avant déplacement

Vu par vous : après un changement de couleur d'un clip par le clic droit, la vue Arrange garde
l'ancienne couleur jusqu'à ce que le clip soit déplacé. Cause : la couche statique d'une piste
(`widgets/timeline/lane_layers.rs`) est mise en cache sous une clé qui hache tout ce qu'elle dessine,
sauf la couleur propre du clip (clips audio et clips de notes). Un déplacement change la position,
donc la clé, donc redessine ; une couleur seule ne la changeait pas. La clé tient maintenant
compte de la couleur. Test : `a_lanes_cached_layer_is_redrawn_when_a_clip_is_given_another_colour`
(échoue sans le correctif). Vérifié par vous à l'écran le 17/12/2026 : le bug a disparu.
Fausse piste le même jour, à ne pas refaire : j'avais lu la remarque comme visant les scènes de Perform ;
leur couleur se met bien à jour (deux tests dans `app/scene_tests.rs`).

### 16/12/2026 — zéro `unwrap()` verrouillé par clippy

`clippy::unwrap_used = "deny"` pour tout le workspace (`[workspace.lints.clippy]`,
`[lints] workspace = true` dans chaque crate, `clippy.toml` : `allow-unwrap-in-tests`).
Il n'y avait plus que 10 occurrences hors tests (4 fichiers de tests d'intégration de
`foniq-project`, `foniq-stem-worker/tests/tiny_model.rs` : `#![allow]` ; `engine/test_support.rs` :
`expect` explicite) ; les fixtures de plugins de test s'en exemptent dans leur `Cargo.toml`.
`clippy::expect_used = "warn"` ajouté : les 79 `expect()` hors tests ont été résorbés (moteur, DSP, projet, plugins, interface) : 0 avertissement ; seuls 2 restent, au démarrage (`AudioEngine::new`, `App::new`), avec `#[allow]` motivé. La CI ne tolère plus de nouvel `expect()` (`-D warnings`).
Vérifié : un `unwrap()` ajouté dans `foniq-core` fait échouer `cargo clippy`.
Au passage, clippy `-D warnings` (que la CI exécute) échouait sur du code des découpages du jour
(`return` inutiles, motifs `{ .. }` sur variantes unitaires, trop d'arguments) : corrigé.
Régression trouvée par les tests d'intégration du moteur (non lancés jusque-là) : le sinc lisait
du silence au-delà de la fin des données, donc un niveau tenu fléchissait en fin de clip
(0,00389 au lieu de 0,00391). Le signal est maintenant prolongé en miroir à travers la dernière
trame (comme déjà au début), et une lecture au-delà des données reste silence : les rampes
warpées finissent plus près des valeurs exactes (24,93 au lieu de 22,35 pour 25).

### 16/12/2026 — fonctions de message de `foniq-ui` chaînées

Six `update` de 580 à 710 lignes passent en 3 à 5 parties chacune (`foniq-ui` : 2632 tests passent). Limites : les vues
(`view_context_menu_overlay` 872, `view_arrangement` 788) et les `update` de canvas
(`PianoRollWidget::update`, `clips.rs`) restent en un bloc.

### 16/12/2026 — fonctions longues du moteur scindées (suite)

`render_effect_node` 255 lignes, `dispatch_command` en sept parties de 137 à 220 lignes.
Limite : `render_effect_node` garde un cœur de 255 lignes (emprunts partagés).

### 16/12/2026 — treize fichiers de plus sous 1 000 lignes

Seul `engine.rs` (registre de modules, 1 182 lignes) dépasse encore 1 000 lignes ;
`dispatch_command` est chaînée en trois parties. Détail dans REVUE-UNWRAP-ET-FICHIERS.md.

### 16/12/2026 — `render_routing_graph` scindée en étapes

La fonction du callback (1 150 lignes) est répartie sur `engine_graph.rs` et
`engine_graph_nodes.rs`. Suite : `render_routing_graph` 126 lignes, `render_source_node` 183. Limite : `render_effect_node` fait encore 326 lignes (emprunts partagés sur tout son cœur).

### 16/12/2026 — quatre fichiers de plus sous 1 000 lignes

`shortcuts`, `bridge/helper`, `browser`, `audio_clip_detail`. Limite : `engine_graph.rs`
reste une fonction de 1 150 lignes (`render_routing_graph`) et `engine.rs` un
long registre de modules ; voir REVUE-UNWRAP-ET-FICHIERS.md.

### 16/12/2026 — six fichiers de plus sous 1 000 lignes (suite)

`mixer.rs`, `view.rs`, `stems.rs` (tests déplacés), `update_media.rs`,
`grid_editor.rs` et `piano_roll/mod.rs` (code réparti par sujet). Il reste
19 fichiers de plus de 1 000 lignes.

### 16/12/2026 — six fichiers de plus sous 1 000 lignes

`foniq-project/lib.rs`, `track.rs`, `keyboard.rs` (leurs tests sortent dans un
fichier à côté) et trois fichiers de tests (retrait des médias d'instrument,
DAWproject, présentation des presets). Il reste 25 fichiers de plus de
1 000 lignes ; voir `REVUE-UNWRAP-ET-FICHIERS.md`.

### 16/12/2026 — trois grandes fonctions scindées

`rebuild_from_loaded_project`, `PianoRollState::update` et `App::new` sont
découpées en étapes (la plus longue : 151 lignes pour `App::new`, dont la liste
des champs ; 110 pour la plus longue étape du chargement de projet). Même
comportement, même ordre des appels. Détail dans `REVUE-UNWRAP-ET-FICHIERS.md`.
Limite : `restore_track` fait encore 110 lignes et `initial_state` 119 (des
champs à remplir).

### 16/12/2026 — six fichiers de code découpés

`playback_source.rs`, `project_io.rs`, `capture.rs`, `param_entry.rs`,
`app/mod.rs` et `piano_roll.rs` passent sous 1 000 lignes (le plus gros : 931).
Aucun comportement changé. Limites : `App::new` (450 lignes),
`rebuild_from_loaded_project` (600) et `PianoRollState::update` (700) restent des
fonctions d'un bloc, à scinder en étapes. Détail dans
`REVUE-UNWRAP-ET-FICHIERS.md`.

### 16/12/2026 — six fichiers de tests découpés

`engine_command_allocation_tests`, `engine_clip_launcher_tests`, `render_tests`,
`playback_source_note_insertion_tests` (moteur), `audio_clip_detail_tests` et
`arrangement/tests/audio_markers` (interface) passent chacun sous 1 000 lignes
(le plus gros morceau fait 906 lignes). Aucun test n'a changé ni disparu ; le
détail est dans `REVUE-UNWRAP-ET-FICHIERS.md`.

### 16/12/2026 — noyaux du filtre précalculés par vitesse

Les poids du filtre passe-bas ne sont plus calculés à chaque frame : une table
(`sinc::fast_kernels`, créée par `prepare()` hors du fil audio, environ 4 Mo)
garde, pour chaque vitesse par pas d'un huitième (1,125 à 8), 257 lignes de
poids dont la somme vaut un. Une lecture mélange les deux lignes voisines de la
position et fait le produit avec les échantillons, sans rien calculer d'autre
(`FilterWindow` ne porte plus que des références). Une vitesse est arrondie au
pas du dessus : le filtre ne laisse jamais passer plus qu'il ne faut (au plus
un huitième de bande en moins).

Même mesure qu'au 15/12/2026 (`--release`, stéréo, blocs de 512 à 48 kHz,
part du budget de 10,67 ms) :

| Clips simultanés | vitesse 1 | 0,9 | 1,3 | 2 | 4 | 8 |
|---|---|---|---|---|---|---|
| 8  | 1,2 % | 3,4 % | 3,6 % | 4,3 % | 6,8 % | 11,5 % |
| 32 | 5,4 % | 14 % | 14 % | 17 % | 27 % | 46 % |

Le pire cas mesuré (32 Clips à 8×) passe de 130 % à 46 %. Reste : en dessous de
la vitesse normale, c'est la lecture sinc simple (`read`) qui coûte le plus
(14 % à 32 Clips) ; même limites de mesure (sans effets ni mixeur), non écouté.

### 15/12/2026 — coût CPU de la lecture sinc, mesuré puis réduit

Mesure en `--release` (rendu du moteur seul, stéréo, blocs de 512 images à
48 kHz, soit 10,67 ms de budget ; part du budget par bloc) :

| Clips simultanés | vitesse 1 | 0,9 | 1,3 | 2 | 4 | 8 |
|---|---|---|---|---|---|---|
| 8  | 1,4 % | 3,7 % | 7,1 % | 9,4 % | 21 % | 32 % |
| 32 | 5,9 % | 15 % | 28 % | 43 % | 68 % | 130 % |

Première version du filtre : 18 % (8 clips à 2×) et 51 % (32 clips à 2×).
Gain venu de `sinc::FilterWindow` : les poids ne dépendent pas du canal, ils
sont calculés une fois par image pour tous les canaux, puis appliqués par un
produit scalaire (sans test de bord quand la fenêtre est dans le Clip).

Reste : le calcul des poids domine. À 8× avec 32 Clips le bloc dépasse son
budget ; une table de noyaux par vitesse ou un rendu préparé du Clip étiré
règlerait ce cas extrême. Mesure faite sur un processeur de développement, sans
effets ni mixeur autour : le coût réel d'un projet est plus haut.

### 15/12/2026 — filtre passe-bas à l'accélération

Quand un Clip est lu plus vite que la normale (tempo, étirement, hauteur
montée), le noyau sinc s'élargit du rapport de vitesse (`sinc::read_filtered`,
jusqu'à 8 fois) : les aigus que la sortie ne peut pas tenir sont filtrés au lieu
de se replier dans la bande audible. La vitesse est lue sur le pas de la
position source ; la première image d'un bloc regarde une image devant pour
qu'un bloc ne commence jamais à une autre coupure que celle où le précédent a
fini, et un saut de boucle (pas plus grand que le précédent) ne compte pas
comme une vitesse. À vitesse normale ou plus lent, rien ne change.

Limites : non écouté ; le coût monte avec la vitesse (jusqu'à 128 points à
8 fois) ; la toute fin d'un Clip lu vite sonne un peu (le filtre dépasse la
dernière frame). Quatre tests du moteur passent à une tolérance pour la même
raison.

### 15/12/2026 — interpolation sinc pour la lecture des Clips

La lecture entre deux frames (tempo, étirement, hauteur) passe de la cubique à
un sinc fenêtré Kaiser de 16 points (`foniq-core/src/sinc.rs`, table de 512
phases mélangées deux à deux, créée hors du fil audio par `prepare()` dans
`PreparedPlaybackSource::new`). Un ton à 0,3 fois la fréquence d'échantillonnage
est lu avec une erreur 20 fois plus faible qu'en linéaire. Une position entière
(lecture à vitesse normale) reste lue telle quelle, sans coût. Avant la
première frame le signal est reflété ; après la dernière, silence.

Limites : pas de filtre passe-bas à l'accélération (lecture plus rapide que la
normale : du repliement reste possible) ; non écouté. Trois tests du moteur
qui comparaient des rampes brisées par des marqueurs de warp à la valeur exacte
comparent maintenant à une tolérance (le sinc oscille un peu aux cassures).

### 15/12/2026 — qualité de la sortie audio

- **Lecture des Clips à vitesse ou hauteur changée** : interpolation cubique
  (Catmull-Rom, `DecodedAudio::sample_cubic`) à la place de la linéaire, dans
  le moteur et la conversion en Drum Rack. L'interpolation linéaire éteignait
  les aigus et repliait du crénelage dans la bande audible ; l'erreur sur un
  sinus passe d'un facteur dix au moins. Une position entière est lue telle
  quelle ; avant la première frame la pente est prolongée (une rampe reste
  exacte).
- **Sortie vers un périphérique en nombres entiers** (8, 16, 24 bits) :
  tramage triangulaire d'un pas et plafonnement à la pleine échelle
  (`audio_stream/output_dither.rs`), sans allocation dans le rappel audio. Le
  silence exact reste silencieux. Les formats flottants et 32 bits ne changent
  pas.

Limite : non écouté (application non lancée) ; l'export avait déjà son tramage.

### 15/12/2026 — deux défauts : note qui reste bloquée et fige du tempo

1. **Note bloquée avec le Humanizer** (`midi_effects.rs`) : une touche relâchée
   avant que son note-on retardé ne sonne envoyait le note-off avant le
   note-on, et la note sonnait pour toujours (environ une fois sur cent
   cinquante dans un tirage de touches rapides). Le note-off attend
   maintenant le note-on en attente de la même touche.
2. **Fige du tempo automatisé** (`tempo.rs`) : un point de la courbe de tempo
   très loin dans le morceau (un fichier abîmé peut contenir n'importe quel
   battement) faisait parcourir des milliards de pas à `seconds_at`,
   `beat_at` et `tempo_steps` : plusieurs secondes de blocage à 1e8 battements,
   et une mémoire qui gonfle. La somme s'arrête à 65 536 battements ; au-delà
   le tempo reste à la valeur atteinte.

Un test de non-régression chacun.

### 15/12/2026 — bouton Follow de la barre de transport

Un bouton Follow (icône : une flèche qui traverse une tête de lecture, `widgets/follow_sign.rs`) à côté de Click dans la barre de transport : allumé, Arrange
se décale pendant la lecture pour garder la tête de lecture visible (la vue
tourne la page quand la tête dépasse le bord droit, et revient en arrière après
une boucle ou un repositionnement). Allumé par défaut, mémorisé dans les
réglages de l'interface. Il suit aussi une prise enregistrée au-delà de la fin
du morceau. Limites : il ne s'applique qu'à Arrange (pas à Perform ni aux
éditeurs de clip) et il reprend la main si l'on fait défiler à la main pendant
la lecture ; il faut alors l'éteindre.

### 15/12/2026 — cinq défauts de valeurs extrêmes et six gros fichiers découpés

Cinq défauts corrigés dans `foniq-core`, trouvés en soumettant les fonctions
publiques à des valeurs extrêmes (NaN, infini, `u64::MAX`) :

1. `frames_at_rate` : une durée hors de portée repartait de zéro au lieu de
   s'arrêter à la dernière image.
2. `FrameClipTimeline::start_before` : dépassement d'entier pour une boucle
   couvrant presque toute la source.
3. `FrameClipTimeline::occurrences_of` : même dépassement.
4. `BeatClipTimeline::clamp_start` / `accepts_start` : panique si le début de
   la source n'est pas un nombre (`f64::clamp`).
5. `AutomationLane::value_at(NaN)` : panique (indice `idx - 1`) ; en prime,
   `insert_point` d'un battement NaN cassait l'ordre des points, et
   `make_clip` acceptait un début ou une fin infinis.

Cinq tests de non-régression. Les six plus gros fichiers (`views_detail.rs`,
`state/mod.rs`, `browser_state.rs`, `devices.rs`, `browser_tests.rs`,
`views_arrangement.rs`) passent sous 900 lignes ; voir
`docs/REVUE-UNWRAP-ET-FICHIERS.md`.

### 15/12/2026 — revue des unwrap() et découpe des gros fichiers

Les 57 `unwrap()` du code de production sont remplacés (plugins CLAP, mixeur,
routage, interface) ; il reste 84 `expect(` à revoir. `device_presets.rs`
passe de 5 504 à 2 184 lignes. Suivi dans `docs/REVUE-UNWRAP-ET-FICHIERS.md`.

### 15/12/2026 — couleur par bande du Parametric EQ, onze défauts, code mort

Parametric EQ : une couleur par bande (exception à la charte graphique, notée
dans `docs/charte-graphique/`) : badge et bordure du tableau, courbe et point
du tracé, boutons de la bande choisie ; grise si la bande est contournée.

Onze défauts corrigés (vingt demandés : seuls ceux prouvés sont comptés) :

| Défaut | Fichier |
|---|---|
| Vocoder : `reset()` laissait le bruit et la phase de la porteuse, donc le rendu différait de la lecture | `foniq-dsp/src/vocoder.rs` |
| Vinyl : `reset()` laissait le bruit, le wow et le hasard | `foniq-dsp/src/vinyl.rs` |
| Imager : un signal mono passait sans traitement, le Solo de bande était ignoré | `foniq-dsp/src/imager.rs` |
| Plucked, Mallets, Granular : `reset()` gardait l'âge de la note (et le trémolo de Mallets) | `foniq-instruments/src/` |
| Parametric EQ : le tracé arrondissait le type de bande autrement que le moteur | `foniq-dsp/src/parametric_eq.rs` |
| Repères de warp : réduire ou étirer une carte pouvait laisser les deux bornes sur la même image source (carte immobile) ; elle est maintenant abandonnée | `foniq-core/src/warp_marker.rs` |
| Carte de mesures : un changement répétant la signature en vigueur restait dans la carte | `foniq-core/src/meter.rs` |
| DAWproject : un niveau à −inf dB était lu comme 0 dB (gain 1) au lieu du silence | `foniq-project/src/dawproject.rs` |

Code mort retiré : quatre enveloppes de `AppState` (`pixels_per_beat`, `visible_beats`,
`beat_to_x`, `x_to_beat`), des `allow(dead_code)` périmés de `theme.rs`, le
champ `UserTheme.path`, et les fichiers jamais compilés restés des Sections et
de Note Repeat (moteur, Perform).

Limites levées : un groupe qui n'a plus de piste ni de groupe se supprime de lui-même (piste supprimée, retirée du groupe ou déplacée ailleurs ; `remove_empty_groups`) ; aide au survol sur les boutons de bande du Parametric EQ ;
ligne « seules les notes sont enregistrées » corrigée (déjà levée le
14/12/2026).

### 14/12/2026 — scènes, plugins, retours, presets, relien : cinq bugs

| Effet | Piste |
|---|---|
| Avec une piste gelée, lancer une scène à tempo changeait le tempo du moteur pendant que l'interface refusait de le suivre (introduit par la correction du même jour) | `app/clip_launcher.rs` |
| Remplacer un instrument plugin gardait ses voies d'automation et ses mappings, qui pilotaient les paramètres du suivant | `app/rack_chains.rs` |
| Supprimer un retour laissait ses voies de send dans les clips et les Sections de Perform | `app/actions.rs`, `release_sends_to` |
| La barre de presets gardait le nom d'un preset de l'instrument remplacé | `domains/device_presets.rs` |
| **Plantage** (version de test) : d'autres fichiers disparus pendant un relien faisaient passer le compte sous zéro | `app/missing_files.rs` |

### 14/12/2026 — gel, racks, choix sans effet : dix bugs, trois limites

| Effet | Piste |
|---|---|
| Un fichier de rack (ou un projet) portait des valeurs d'appareils et des bornes de macro hors limites, envoyées telles quelles au son | `domains/rack.rs`, `fit_to_devices` |
| Charger un autre rack laissait l'automation, les mappings MIDI et les modulateurs piloter l'appareil venu à la même place | `app/rack_chains.rs` |
| Remplacer ou retirer un instrument gardait ses voies d'automation sur les réglages du nouveau | `app/rack_chains.rs`, `release_instrument_lanes` |
| Une piste gelée acceptait un sample, un pad, un plugin et des effets MIDI | `app/frozen_guard.rs` |
| Changer le tempo désaccordait une piste gelée de son audio rendu : le tempo est tenu tant qu'une piste est gelée (Live le laisse changer : écart assumé) | `domains/transport.rs` |
| Un rack, un preset ou un kit refusé affichait quand même son nom (ou « Loaded kit ») | `app/rack_presets.rs`, `app/device_presets.rs`, `app/drum_kits.rs` |
| Valider le tempo sans le changer créait une étape d'annulation et vidait Rétablir | `app/unchanged_edits.rs` |
| Rechoisir le même effet MIDI ou le même groupe de choke faisait de même | `app/unchanged_edits.rs` |
| Un thème enregistré sous le nom d'un thème intégré n'était plus jamais chargé : le nom est refusé | `app/update_media.rs` |
| Export MIDI des scènes : le tempo et la signature d'une scène sans notes étaient perdus | `app/scene_midi.rs` |

Trois limites : Tape, Exciter et Microshift sur 32 canaux, voie du Step
Sequencer sur toutes les notes d'un pas, aide au survol étendue.

### 14/12/2026 — pads du Step Sequencer avec un kit

| Effet | Piste |
|---|---|
| Un kit dans un Drum Rack : les pads vides apparaissaient comme des rangées « Pad N », les rangées tombaient à une dizaine de pixels et un nom de sample long débordait de sa colonne. Seuls les pads garnis (la première banque si le rack est vide) et ceux que le clip joue sont montrés, sur 16 px au moins, les noms longs abrégés | `app/views_step_sequencer.rs`, `widgets/step_sequencer.rs` |

Vérifié par tests et par une image rendue hors fenêtre avec un kit d'usine.

### 14/12/2026 — projets et fichiers abîmés, Perform : dix bugs, trois limites

| Effet | Piste |
|---|---|
| **Plantage mémoire** : une boucle de clip MIDI quasi nulle (fichier abîmé) faisait tracer des milliards de répétitions au piano roll. Seuls les passages visibles et d'au moins 8 px sont dessinés | `widgets/piano_roll/draw.rs` |
| Gel : les rayures « warp périmé » d'un long clip audio très agrandi étaient tracées sur toute sa largeur, des centaines de milliers par image | `widgets/timeline/clips_draw.rs` |
| **Plantage** : un réglage d'instrument hors bornes dans le projet (éditeur d'enveloppe Wavetable, dessin des Mallets) | `app/project_io.rs` |
| Réglage d'effet hors bornes dans le projet : la carte le montrait tel quel et le moteur recevait la valeur brute du fichier | `app/project_io.rs` |
| Fichier MIDI à delta aberrant : clip de centaines de millions de temps, raboté seulement à la réouverture. Borné à la lecture | `foniq-core/src/midi_file.rs` |
| Step Sequencer : choisir un nombre de pas finissant avant le repère de départ ne faisait rien | `domains/piano_roll.rs` |
| Sorties de groupe ou envois en boucle dans un fichier : le moteur refusait tout le câblage, l'export échouait | `app/project_sections.rs` |
| Piste ou retour écrit deux fois : chargé deux fois, câblage refusé de même | `app/project_sections.rs` |
| Un clip MIDI en sourdine de Perform ou d'une Section redevenait audible à la réouverture | `app/project_sections.rs` |
| Conversion d'une Section en clips Perform : les notes des clips en sourdine étaient réunies aux autres, la molette et l'aftertouch restaient à leurs anciens temps ou se perdaient | `app/perform_clips_adoption.rs` |

Limites levées : solo d'une bande de l'Imager ; toutes les rangées du Step
Sequencer (molette) ; aide au survol du panneau instrument de Perform.
Garde-fou ajouté : un réglage d'instrument envoyé par message est borné.

### 14/12/2026 — Step Sequencer, rack de Perform, onze bugs, trois limites

| Effet | Piste |
|---|---|
| Plantage avec le rendu logiciel : la poignée d'une note forte du piano roll (vélocité 100 ou plus) demandait une opacité supérieure à 1. `theme::with_alpha` la borne | `theme.rs` |
| Rack sur Devices ou masqué : Suppr et Ctrl+D agissaient sur les notes sélectionnées, hors de vue, au lieu des clips | `app/update_media.rs` |
| Panneau masqué ou console sous Arrange : Ctrl+A, les flèches, la grille, le zoom et la saisie pas à pas visaient le piano roll invisible | `app/views_detail.rs` |
| Rack masqué : le spectre de l'EQ et la courbe des LFO continuaient d'être relevés | `app/eq_devices.rs`, `app/modulator_devices.rs` |
| « Crop » laissait molette et aftertouch à leurs anciens temps | `domains/piano_roll.rs` |
| Doubler un clip ne doublait pas molette et aftertouch | `domains/piano_roll.rs` |
| Saisie pas à pas : sur un clip non bouclé à repère de départ, le curseur revenait au début avant la fin jouée | `domains/piano_roll/step_input.rs` |
| Quantification d'un clip non bouclé à repère de départ : une note de la fin reculait d'un pas | `domains/piano_roll.rs` |
| Quantifier des notes déjà calées ajoutait une étape d'annulation vide et effaçait le rétablissement | `domains/piano_roll.rs` |
| De même en rechoisissant la gamme ou la grille de swing du clip | `domains/piano_roll.rs` |
| De même avec « Crop » d'un clip sans note, la division d'un clip au plus court et une boucle inchangée | `domains/piano_roll.rs` |

Ajouts : onglet « Step Sequencer » du panneau (après Clip et Devices), bouton
qui affiche ou masque le rack en vue Perform (gardé dans `ui.json`).

### 13/12/2026 — trente bugs (rendu, réouverture, annulation, DAWproject)

| Effet | Piste |
|---|---|
| Tremolo, vinyle : le LFO et le pleurage s'arrêtaient au repos de l'effet, le temps dépendant de la taille des blocs | `tremolo.rs`, `vinyl.rs` |
| Tremolo, Imager, Limiter, rack : à la mise au repos, les réglages lissés restaient à mi-chemin et s'entendaient à la reprise | `foniq-dsp` |
| EQ paramétrique : la bande dynamique sonnait différemment selon la taille des blocs, et gardait son gain après une remise à zéro | `parametric_eq.rs` |
| Hybrid Synth : une note restait bloquée en passant d'une enveloppe AD à ADSR pendant qu'elle sonnait | `hybrid_voice.rs` |
| L'EQ de canal retiré d'une piste revenait à la réouverture | `app/project_io.rs` |
| Des marqueurs de warp disparaissaient à la réouverture (clip étiré au-delà de l'audio restant, clip bouclé ou découpé). Une carte hors d'ordre est désormais abandonnée en entier à la lecture ; l'assertion du test des cartes abîmées suit | `warp_marker.rs` |
| Après une annulation, le moteur rejouait une automation que l'on avait reprise à la main | `app/project_replay.rs` |
| Dix tests de découpe de `foniq-ui` cassés par le retrait du code mort (ils sautaient la synchronisation du montage de test) ; la découpe elle-même n'était pas en cause | `arrangement/test_support.rs` |
| DAWproject, perdus à l'aller-retour : repères, retard et swing de piste, effets MIDI, options de lancement, groupe replié, couleur, grille de groove, gamme et départ des clips de notes, molette et aftertouch, probabilité et répétitions (avec la boucle), swing du projet | `dawproject.rs` |
| DAWproject : l'automation de tempo et les changements de mesure étaient écrits mais jamais relus | `dawproject.rs` |
| DAWproject : un projet fait de retours seuls s'exportait mais ne se réimportait pas | `dawproject.rs` |
| DAWproject d'un autre logiciel : volume en décibels lu comme un gain linéaire, panoramique de −1 à 1 lu à gauche, fondus ignorés, notes comptées en secondes mal placées, notes d'un clip imbriqué perdues | `dawproject.rs` |

### 13/12/2026 — « Bounce In Place », code mort, trois limites

| Effet | Piste |
|---|---|
| « Bounce In Place » n'avait plus aucun bouton : il est revenu dans le menu de l'en-tête de piste (pistes du projet non gelées), comme dans Bitwig ; le raccourci Ctrl+Alt+B marchait toujours | `app/views_overlays.rs` |
| Échap n'annulait pas le renommage d'un tag ou d'un dossier de tags du navigateur | `app/keyboard.rs`, `app/rename_focus.rs` |
| L'import d'un fichier MIDI perdait la molette de hauteur, la modulation et l'aftertouch | `midi_file.rs`, `domains/midi_file_import.rs` |
| Doubler un clip MIDI jouait par-dessus le clip suivant : ce qu'il recouvre est maintenant écrasé, comme pour un clip allongé à la souris (le test qui doublait par-dessus un voisin attend désormais son retrait) | `domains/piano_roll.rs`, `app/actions.rs` |
| Les boutons du piano roll n'avaient pas d'aide au survol | `app/views_detail.rs` |
| Code mort retiré : messages d'interface et commandes moteur jamais envoyés (spectre de piste, durée de clip MIDI), fonctions et éléments sans usage, fichiers orphelins (carte d'échantillons, forme d'onde), dépendance `rustfft` de `foniq-instruments`. Les tests qui passaient par ces messages utilisent les gestes réels | tout le projet |

### 13/12/2026 — retrait du code mort

| Effet | Piste |
|---|---|
| Moteur : lecture, file d'attente et enregistrement des Sections, Note Repeat et coupure de piste quantifiée retirés (commandes, évènements et types devenus inutiles). Les tests des fonctions actives lancent désormais des Clips ; ceux du swing sur les Clips et de l'évènement de mute immédiat sont conservés. 777 tests moteur, contre 879 avant : la différence sont les tests des fonctions retirées. Les données des Sections des anciens projets sont inchangées | `foniq-engine`, `foniq-core/src/perform.rs` |
| Un projet enregistré à l'époque des Sections (document de version 1) ne pouvait plus être enregistré : « cannot save document version 1 with this Perform layout ». La version suit désormais le contenu écrit. Aucun test ne le voyait, l'application de test étant restée en mode Sections | `project_format_v1.rs` (`save_project_v1`) |
| Retirés : messages jamais envoyés ; Sections, pages de pads, Note Repeat, 16 Levels et mute quantifié côté interface ; réglages « Fixed computer velocity » et « Track mute quantization » (les anciens `ui.json` se relisent). Les Sections d'un ancien projet sont toujours converties en clips et gardées dans le fichier | `domains/perform`, `app/` |

### 13/12/2026 — priorités 26 et 47, recherche de bugs

| Effet | Piste |
|---|---|
| Un projet abîmé (clip MIDI de durée démesurée, ou boucle quasi nulle) figeait l'application | `midi.rs`, `clip_timeline.rs` |
| Import DAWproject : « NaN » ou « inf » donnaient une note muette, un marqueur de départ infini ou des décalages audio aberrants | `dawproject.rs` |
| Changement de fréquence : un projet dont seuls les retours portent des appareils n'était pas reconstruit | `app/project_sample_rate.rs` |
| Le réglage groupé du décalage retardait aussi le Master et les retours, qui n'ont pas ce réglage ; la réouverture l'oubliait | `domains/arrangement/project_tracks.rs` |
| L'égaliseur retiré du Master ou d'un retour revenait à la réouverture | `app/project_io.rs` |
| Une passe d'automation de longueur nulle (fichier abîmé) donnait un battement NaN à la retouche | `automation_clip.rs` |

### 12/12/2026 — limites Perform et automation, code mort

| Effet | Piste |
|---|---|
| Dans Perform, sans clip sélectionné, changer la couleur d'une piste ne faisait rien | `app/update_timeline.rs` |
| Avant le choix d'un projet, F4 enregistrait une Section que rien n'affichait | `app/mod.rs`, `app/project_io.rs` |
| La Capture n'avait plus ni bouton ni état dans Perform (seulement F5) | `app/views_perform_header.rs` |
| Créer un clip sur une case occupée, ou agir sur un clip disparu, laissait une étape d'annulation vide | `app/unchanged_edits.rs` |
| Retoucher une répétition d'un clip d'automation était perdu : la retouche va maintenant dans la première passe | `automation_clip.rs`, `domains/automation.rs` |
| Effacer une plage ou capturer par-dessus un clip d'automation laissait le clip, qui réécrivait ses points | `automation_clip.rs`, `app/capture.rs` |
| Un paramètre d'appareil se copie vers une piste qui a le même appareil | `domains/automation.rs` |
| La grille de l'éditeur de clip suit les changements de signature du morceau | `meter.rs`, `state/mod.rs` |
| Retrait des vues mortes (Sections, pads Track Mutes et Instrument) et du redimensionnement de leur surface | `app/views_perform*.rs` |

### 12/12/2026 — après la 1.2.0, seconde série

| Effet | Piste |
|---|---|
| Quantize, Warp, la retouche de hauteur et Separate Stems modifiaient les clips d'une piste gelée | `app/frozen_guard.rs` |
| Les effets et l'instrument d'une piste gelée se modifiaient sans qu'on l'entende | `app/frozen_guard.rs`, `devices.rs` |
| La reliaison de fichiers manquants, terminée après l'ouverture d'un autre projet, le remplaçait ; les éditions faites pendant ce temps étaient perdues | `app/missing_files.rs` |
| La conversion de fréquence, terminée après l'ouverture d'un autre projet, le remplaçait | `app/project_sample_rate.rs` |
| Des gestes sans effet créaient une étape d'annulation, marquaient le projet modifié et effaçaient le rétablissement : commandes de groupe, piste ou effet déjà en bout de liste | `app/unchanged_edits.rs` |
| Même défaut pour les commandes de clips sans clip choisi et la suppression ou la coupe d'une région vide | `app/unchanged_edits.rs` |
| Même défaut pour une valeur identique (nom, couleur, fader, panoramique, retard, envoi) | `app/unchanged_edits.rs`, `arrangement/ops.rs` |
| Même défaut pour une voie d'automation déjà là, sans point dans la plage ou sans clip d'automation choisi, et pour un instrument ou un pad absents | `app/unchanged_edits.rs` |

### 12/12/2026 — après la 1.2.0, 20 défauts

| Effet | Piste |
|---|---|
| En enregistrement en boucle, la prise n'était plus armée après un tour | `perform/loop_record.rs` |
| L'export d'une Convolution prenait l'espace par défaut au lieu de l'espace choisi | `effect.rs` (`settle`), `convolution.rs` |
| Saturator avec biais : « toc » de composante continue au démarrage | `saturator.rs` |
| Multiband Dynamics : le gain de rattrapage montait en fondu au début d'une lecture ou d'un export | `multiband_dynamics.rs` |
| Analog Drums : le volume réglé montait en rampe sur la première note | `analog_drums.rs` |
| La CI de `main` échouait : un test vérifiait encore la signature de l'ancienne clé de publication. Il porte désormais sur une clé jetable fabriquée par OpenSSL, donc indépendante des remplacements de clé | `update_install.rs` |
| Dans un Rack, l'espace, l'enceinte et la porteuse du Vocoder s'affichaient en nombres | `param_entry.rs` |
| Un bounce ou un gel terminé après un changement de projet se posait dans le nouveau | `app/bounce.rs` |
| Le patch des effets Grid était perdu à la réouverture (pistes, retours, master) | `app/project_io.rs`, `ui_types.rs` |
| Les pastilles de couleur du master ne faisaient rien et la couleur n'était pas restaurée | `arrangement/ops.rs`, `app/project_io.rs` |
| Annuler perdait les envois des retours et des groupes dans le moteur | `app/project_replay.rs` |
| L'automation du master (et, à l'annulation, ses modulateurs) restait dans le moteur d'un projet à l'autre | `app/project_io.rs`, `project_replay.rs` |
| Après « New Project », le moteur bouclait encore la région de l'ancien projet | `app/project_io.rs` |
| Une Capture ou un enregistrement de section en cours s'écrivait dans le projet suivant | `app/project_io.rs` |
| Sur une piste gelée, le piano roll modifiait encore les notes | `app/frozen_guard.rs`, `piano_roll.rs` |
| Un apprentissage MIDI en attente survivait à « New Project » | `app/project_io.rs` |
| Voix et octaves de Plucked, Mallets, Hybrid et Granular acceptaient des fractions | `param_entry.rs` |
| Une fraction tapée sur un paramètre entier était gardée telle quelle | `app/param_entry.rs` |
| Un changement de fréquence du périphérique coupait la boucle d'Arrange et perdait sa région | `app/project_sample_rate.rs` |
| Supprimer un retour laissait les modulateurs reliés à son envoi | `arrangement/project_tracks.rs`, `modulation.rs` |

### 12/12/2026 — avant la version 1.2.0, 20 défauts

| Effet | Piste |
|---|---|
| La publication d'une version échouait : `release.yml` n'était plus un YAML valide | `.github/workflows/release.yml` |
| Relancer le déploiement du site échouait toujours (deux artefacts du même nom) : le site en ligne restait ancien | `.github/workflows/pages.yml` |
| Au démarrage, FONIQ supprimait les fichiers `X.old` de son dossier dès que `X` existait, y compris ceux de l'utilisateur | `update_install.rs` |
| La mise à jour pouvait réinstaller une version plus ancienne (version proposée puis retirée) | `update_install.rs` |
| Une version retirée restait proposée | `update_check.rs` |
| Une mise à jour en échec laissait le dossier `.foniq-update` et le paquet | `update_install.rs` |
| AppImage : un fichier `.new` restait après un échec | `update_install.rs` |
| Enregistrer « Mix v1.2 » écrivait « Mix v1.foniq », au risque d'écraser un autre projet | `app/update_project.rs`, `saved_file.rs` |
| Même troncature aux exports MIDI, MIDI de scènes et DAWproject | `app/stem_export.rs`, `app/update.rs` |
| Même troncature aux préréglages de rack | `app/rack_presets.rs` |
| Un préréglage d'appareil « Basse v1.2 » était enregistré sans extension, introuvable ensuite | `app/tasks/device_presets.rs` |
| Un second fichier de réglages refusé écrasait la copie `.rejected` du premier | `saved_file.rs` |
| Un numéro de repère au maximum (fichier retouché) faisait planter l'ajout d'un repère | `cue_marker.rs` |
| Un clip d'automation de longueur démesurée figeait l'application | `automation_clip.rs` |
| Un réglage en secondes, validé sans changement, était divisé par 1000 | `domains/param_entry.rs` |
| « 1 s » saisi dans un champ en millisecondes valait 1 ms | `domains/param_entry.rs` |
| Un nom de pad long ou spécial empêchait d'enregistrer le kit | `domains/drum_kits.rs` |
| Un nom d'échantillon très long faisait échouer l'écriture des sons du kit | `domains/drum_kits.rs` |
| En 7/8, « Next Beat » sautait hors du temps de la mesure | `domains/cue_markers.rs` |
| Un nom de piste MIDI vide ou rempli de zéros donnait une piste sans nom | `midi_file.rs` |

### 12/12/2026 — listes déroulantes de Grid, 19 défauts

Demande : les réglages à choix des modules de Grid ouvrent une liste déroulante
au pointeur (un triangle les signale), comme les sélecteurs de Bitwig. Trois
limites réduites : boucle et repliement du Sampler, défilement des retours
pendant un glisser. Chaque défaut a un test, sauf l'annulation de la boîte de
dialogue. La duplication de notes « à la suite » a été annulée ensuite : Ctrl+D
duplique volontairement en place (un test existant le demande).

| Effet | Piste |
|---|---|
| Le « + » d'une piste créait toujours le clip MIDI au temps 0, sur les précédents | `domains/piano_roll.rs` |
| « Double » sans limite : quelques appuis de plus figeaient l'application | `domains/piano_roll.rs` |
| « Double » faisait jouer une note tenue par-dessus sa copie | `domains/piano_roll.rs` |
| Saisie pas à pas : après un clip raccourci, les notes s'écrivaient hors du clip | `domains/piano_roll/step_input.rs` |
| Saisie pas à pas : rejouer une note l'ajoutait une seconde fois | `domains/piano_roll/step_input.rs` |
| Quantize empilait deux notes de même hauteur sur le même pas | `domains/piano_roll.rs` |
| Quantize déplaçait toutes les notes même avec une sélection | `domains/piano_roll.rs` |
| Quantize poussait une note de fin jusqu'au bord du clip, où elle ne sonnait plus | `domains/piano_roll.rs` |
| « Halve » rallongeait un clip plus court que 0,25 temps | `domains/piano_roll.rs` |
| Un WAV annonçant 0 Hz faisait paniquer le décodage | `foniq-audio-io/src/file_io.rs` |
| DAWproject : « NaN » ou « inf » en volume ou panoramique passait dans le projet | `foniq-project/src/dawproject.rs` |
| DAWproject : clips et notes de durée nulle, positions démesurées importés | `foniq-project/src/dawproject.rs` |
| Annuler le choix d'un échantillon rouvrait l'éditeur Grid fermé entre-temps | `app/update_media.rs` |
| Renommer une prise puis un clip sans valider renommait la prise | `domains/view.rs` |
| Un nom fait d'espaces était accepté : piste ou clip sans nom | `domains/view.rs` |
| Créer un dossier de tags pendant un renommage de tag renommait le tag | `domains/browser.rs` |
| Exports de stems : un long nom en caractères larges dépassait 255 octets | `app/stem_export.rs`, `app/stems.rs` |
| Export audio : un nom de fichier long faisait échouer le fichier temporaire | `app/tasks/render.rs` |
| Deux thèmes aux noms voisins (« Nuit é », « Nuit è », ou non latins) s'écrasaient | `themes.rs` |

### 12/12/2026 — modules Wavetable et Sampler, 21 défauts

Modules Wavetable et Sampler ajoutés à Grid (réf. Bitwig). « Tout voir » a un
bouton (Fit), chaque patch garde sa vue, 64 modules au lieu de 32. Chaque défaut
a un test, sauf la carte Plucked (couverte par celui de `widgets/within.rs`).

| Effet | Piste |
|---|---|
| EQ : fenêtre très petite, les étiquettes des axes arrêtaient l'application (`clamp` à bornes inversées) | `widgets/eq_display.rs`, `widgets/within.rs` |
| EQ : même arrêt sur la bulle de lecture | `widgets/eq_display.rs` |
| Spectre multibande : même arrêt sur le nom des points | `widgets/multiband_spectrum_display.rs` |
| Compresseur : même arrêt sur le nom du nœud | `widgets/compressor_display.rs` |
| Filtre : même arrêt | `widgets/filter_display.rs` |
| Plucked : même arrêt quand on tire une corde | `widgets/plucked_display.rs` |
| Grid FX : un LFO ou un autre générateur relié à la sortie était endormi avec l'entrée silencieuse | `foniq-core/src/grid_voice.rs` |
| Une valeur non finie restait à jamais dans les filtres Biquad de l'EQ de piste | `foniq-dsp/src/rbj.rs` |
| Même défaut dans Filter | `foniq-dsp/src/filter.rs` |
| Même défaut dans les filtres Butterworth (Multiband Dynamics) | `foniq-dsp/src/butterworth_filter.rs` |
| Même défaut dans Parametric EQ | `foniq-dsp/src/eq_response.rs` |
| Echo : un échantillon proche du plus grand nombre laissait la boucle non finie | `foniq-dsp/src/echo.rs` |
| Exciter : même défaut | `foniq-dsp/src/exciter.rs` |
| Grid : une enveloppe (ou un Sampler) déclenchée par Clock redémarrait après le relâchement : note bloquée | `foniq-core/src/grid_voice.rs` |
| Découper à un cheveu d'un bord créait un clip MIDI de durée nulle | `domains/arrangement/media_ops.rs` |
| Joindre des clips MIDI laissait sous le résultat le clip situé entre eux | `domains/arrangement/media_ops.rs` |
| Même défaut pour les clips audio | `domains/arrangement/audio_join.rs` |
| Copier une sélection qui effleure un clip MIDI copiait un clip de durée nulle | `domains/arrangement/clip_copies.rs` |
| Une coupe laissait des notes de longueur nulle | `domains/arrangement/fragment_geometry.rs` |
| Éditeur Grid ouvert : Panic et le clavier d'ordinateur ne répondaient plus | `app/keyboard.rs` |
| Un fichier annonçant moins de 1000 Hz arrêtait l'application à l'étirement (division par zéro) | `foniq-dsp/src/time_stretch.rs` |

### 12/12/2026 — clavier d'ordinateur et surface de Grid

Compilé et testé avec la demande suivante, non vu à l'écran.

1. Settings > MIDI : le bouton du clavier d'ordinateur changeait de texte mais
   pas de couleur. Il prend la couleur d'accent quand le clavier est actif.
2. Trois limites de la surface de Grid réduites : double clic sur le fond pour
   voir tout le patch, défilement à deux doigts pour déplacer (Ctrl/Cmd pour
   zoomer), vue retrouvée à la réouverture de l'éditeur. Trois tests ajoutés
   (`widgets/grid_editor_tests.rs`).

### 11/12/2026 — exports, tâches de fond et garde-fous (quatrième série)

Dix défauts corrigés, chacun avec un test quand il était testable :

1. `write_audio_file_dithered` (export audio) écrivait le fichier final avec
   `std::fs::write` : une coupure laissait un export tronqué. Écriture atomique
   (`replace_file`).
2. `write_wav_file_as` (WAV, stems) : même défaut, même correction.
3. Préparation de la résidence d'une Section (`app/actions.rs`) : un
   `expect` sur la jointure du thread de travail faisait paniquer la tâche si
   le travailleur plantait. `Section::prepare_playback_source_in_background`
   renvoie une source vide à la place.
4. Idem pour Section Record (`app/section_record.rs`).
5. Export des stems : un nom de piste de plus de 255 octets faisait échouer
   l'écriture ; le nom est borné à 100 caractères (test).
6. Séparation de stems d'un clip (`app/stems.rs`) : même borne.
7. `GainEnvelope::with_point` sur une enveloppe pleine renvoyait l'index 0 :
   l'appelant saisissait le premier point au lieu de celui sous le pointeur.
   Renvoie maintenant le point le plus proche (test).
8. `resample_audio` découpait chaque canal jusqu'à la longueur du premier :
   panique si les canaux étaient de longueurs différentes. Longueur commune
   (test).
9. `DecodedAudio::duration_seconds` avec une fréquence nulle donnait NaN/∞ ;
   renvoie 0 (test).
10. `Scale::shift` avec un très grand nombre de degrés bouclait des
    milliards de fois en bout de clavier ; sortie dès qu'aucune note ne suit
    (test).

Zones relues sans défaut : `cue_marker`, `follow_action`, `perform`,
`drum_kit`, `transient`, `clip_stretch`, `midi_expression`, `tempo`,
`midi_recording` (quantification, prise).

Restant : `RackState::sanitized` ne valide pas `mapping.param` contre les
descripteurs (le DSP le tolère) ; l'exemple Grid « Load » garde le panoramique
et le zoom précédents.

### 11/12/2026 — DAWproject, verrous et messages (troisième série)

| Défaut corrigé | Fichier |
|---|---|
| Un verrou empoisonné par un thread en panne faisait paniquer chaque lecture de la palette, des couleurs, des polices et du pont des plugins : une panne en cascade | `theme.rs`, `typography.rs`, `typography/user_text.rs`, `bridge/child.rs` |
| Un message enveloppé deux fois (geste d'annulation dans une section, ou l'inverse) tombait sur un `unreachable!` | `app/update.rs` |
| DAWproject : un nom avec saut de ligne ou tabulation revenait avec des espaces | `dawproject.rs`, `escape` |
| DAWproject : un gain ou un panoramique non fini s'écrivait « NaN » | `dawproject.rs` |
| DAWproject : deux groupes se jouant l'un dans l'autre à l'import formaient un cercle | `dawproject.rs`, `leads_back` |
| DAWproject : un clip de notes à temps négatif ou non fini, ou une note à temps non fini, entrait tel quel | `dawproject.rs`, `finite_beats` |
| DAWproject : une boucle de notes sans longueur restait active | `dawproject.rs` |
| DAWproject : le mute du master était écrit mais pas relu | `dawproject.rs` |

### 11/12/2026 — fichiers, rack, journal et saisies (seconde série)

| Défaut corrigé | Fichier |
|---|---|
| Échap fermait les Réglages avant une boîte de dialogue dessinée au-dessus d'eux | `app/update_media.rs` |
| Un rack enregistré sur un fichier existant s'écrivait sur place : une coupure laissait un fichier tronqué | `domains/rack_presets.rs` |
| Même défaut pour l'export MIDI et l'export MIDI des scènes | `app/stem_export.rs` |
| Le crayon d'automation annonçait le total des points de la voie, pas ceux du trait | `domains/automation.rs` |
| Retirer une chaîne ou un effet d'un rack déplaçait l'effet montré dans la carte | `domains/rack.rs` |
| Taper « nan » ou « inf » dans le gain d'un clip passait au potard (valeur non finie) | `app/views_audio_clip.rs` |
| Un nom de fichier comme « Loop 1e2 » donnait un tempo de 100 BPM | `warp.rs` |
| Le journal de blocage de l'interface (`ui_stall`) pouvait paniquer en se réduisant, s'il avait des lettres accentuées au milieu | `ui_stall.rs` |
| Un fichier de rack avec un rack imbriqué laissait les mappings des effets suivants sur le mauvais effet | `foniq-core/src/rack.rs` |

### 11/12/2026 — dialogues, rack, molette et Grid

| Défaut corrigé | Fichier |
|---|---|
| Grid ignorait la molette de modulation, et la molette de pitch y changeait par paliers | `foniq-instruments/src/grid.rs` |
| Les cartes Grid et Grid FX montraient une barre de presets dont Charger et Enregistrer ne faisaient rien | `app/device_presets.rs` |
| Sous les Réglages et les demandes de confirmation, les touches (Suppr…) agissaient sur le projet caché | `app/keyboard.rs` |
| La molette traversait les boîtes de dialogue et faisait défiler ce qu'elles couvrent | `app/views_shell.rs` |
| Échap ne fermait ni les Réglages, ni la confirmation de suppression d'une piste, ni celle de fermeture | `app/update_media.rs` |
| Chaque cran de molette sur une bande de l'EQ créait une étape d'annulation | `widgets/eq_display.rs`, `widgets/wheel_undo.rs` |
| De même sur le potard de Swing d'une piste | `widgets/swing_knob.rs` |
| Retirer ou déplacer un effet d'un rack laissait l'automation, la modulation et les mappings MIDI sur son voisin | `domains/rack.rs`, `app/rack_chains.rs` |
| Retirer une chaîne ne suivait que les volumes et les interrupteurs, pas les réglages des effets des chaînes suivantes | `domains/rack.rs` |
| Un module ajouté à un patch Grid tombait hors de l'écran quand la vue était déplacée ou zoomée | `domains/grid.rs`, `widgets/grid_editor.rs` |
| Un raccourci en attente de saisie le restait en changeant de page des Réglages, et prenait la touche suivante | `app/update_services.rs` |

### 11/12/2026 — recherche de défauts et manuel

| Défaut corrigé | Fichier |
|---|---|
| Une piste gelée acceptait les modifications de Grid | `app/frozen_guard.rs` |
| Deux clics rapides sur une pastille de choix de Grid la remettaient à sa valeur par défaut | `widgets/grid_editor.rs` |
| La surface glissée d'un patch restait glissée en ouvrant un autre : modules hors de vue | `widgets/grid_editor.rs` |
| Déplacer un câble (débrancher puis rebrancher) demandait deux annulations | `widgets/grid_editor.rs` |
| Une voix de Grid volée ne relançait pas son attaque : avec Sustain à 0, la note restait muette | `foniq-core/src/grid_voice.rs` |
| La détection des queues d'écho allouait de la mémoire sur le thread audio | `foniq-core/src/grid_voice.rs` |
| La forme du LFO de Grid acceptait des valeurs entre deux formes sous automation | `foniq-instruments/src/grid.rs` |
| Après annulation, ou après avoir choisi autre chose, Suppr pouvait retirer un clip d'automation non voulu | `app/project_replay.rs`, `app/update_media.rs` |
| Capture (F5) n'enregistrait pas les potards des instruments intégrés, et le moteur ne connaissait pas leur valeur au repos | `app/capture.rs`, `mixer/channel_strip.rs` |
| Capture n'enregistrait que le fader touché, pas ceux de la sélection qui le suivaient | `app/capture.rs` |
| Sous l'éditeur Grid ou le scope de l'EQ, la vue cachée réagissait encore au survol (`stack` d'iced ne masque le curseur que pour la molette) | `widgets/covered.rs`, `app/views_shell.rs` |
| Les listes d'automation et de modulation offraient les 4 chaînes d'un rack, même absentes | `app/views_automation.rs` |
| La carte Grid FX écrivait « 1 cables » | `widgets/grid_card.rs` |

Limites réduites (chapitre 3) : module Steps dans Grid ; points de départ
Sequence et Wind ; aide au survol des modulateurs, d'Open Grid et du
contournement dans un rack.

Ensuite, dans un Effect Rack, les choix et interrupteurs des effets (Sync,
Routing…) affichaient un nombre : ils se lisent, se tournent et se saisissent
par leur nom (`domains/rack_choices.rs`, un test couvre tous les effets ; vu à
l'écran sur un Delay).

Ensuite : dans les Réglages, la molette en bout de page faisait défiler le
panneau situé derrière (`app/views_shell.rs`, vu à l'écran puis revérifié).

### 11/12/2026 : habillage de Grid, deux défauts et 3 limites

- Annuler ou rétablir ne renvoyait pas au moteur un réglage absent de l'une des deux listes (projet enregistré avant l'ajout de réglages à un instrument ou un effet) : l'interface montrait l'ancienne valeur, le son gardait la nouvelle (`domains/arrangement/control_swap.rs`).
- Ctrl+D sur un clip d'automation ne marquait pas le projet modifié (`domains/automation.rs`, `marks_dirty`).
- Limites levées : Suppr sur un clip d'automation ; queue d'un Delay dans Grid ; Pitch, Glide, LFO et enveloppe de Grid automatisables (limite réduite).

### 11/12/2026 : The Grid, deux défauts probables et 3 limites

- Après « Nouveau projet » ou la réouverture du même, les canaux, le point et le clip d'automation sélectionnés et la saisie pas à pas sont oubliés (`app/project_io.rs`).
- Projet plein : l'ajout rapide ne vise plus la piste sélectionnée qui ne convient pas ; rien n'est ajouté (`app/quick_add.rs`).
- Un gain de piste aberrant venu d'un fichier abîmé n'était pas borné (le pan l'était) : sortie non finie au rendu, et gain énorme en lecture. Borné à ±64 en direct et au rendu (`mixer.rs`, `safe_gain`) ; trouvé par le test du projet abîmé, que Grid FX a fait échouer.
- Dans le Grid neuf, corrigé avant livraison : un appareil supprimé laissait l'éditeur invisible avaler les touches.
- Limites levées : défilement de la liste des pistes sous un en-tête glissé ; Reset de Spyglass sans modification du projet ; aide au survol sur l'écran d'accueil et les raccourcis.

### 11/12/2026 : ajout rapide, touches tenues, virgule décimale, stems

Compilé sans avertissement ; 4 669 tests unitaires passés (8 ignorés). Application non lancée.

| Défaut | Correction |
|---|---|
| Ctrl+P puis un effet, avec une piste MIDI sélectionnée, créait une piste audio vide pour l'effet | L'effet se pose sur la piste sélectionnée |
| Saisie pas à pas : quitter la fenêtre en tenant une touche la laissait « tenue » (plus de note, curseur bloqué) | La perte de focus relâche aussi ces touches |
| Taper « -6,5 » sur un réglage donnait -6 sans prévenir ; l'inspecteur de clip et le swing refusaient la virgule | La virgule vaut un point |
| Une note du clavier d'ordinateur relâchée pendant que la palette Ctrl+P était ouverte restait coincée | Les relâchements passent toujours |
| Rogner un clip pendant la séparation de ses stems les posait décalés | La séparation est alors abandonnée avec « The Clip changed » ; un simple déplacement reste accepté |

Limites levées : débits MP3 variables V4 et V6 (menu File, ligne « VBR ») ; Separate Stems ne met plus en sourdine toute la piste, seulement le clip séparé ; aide au survol sur les boutons de repères. Le test des stems attend désormais la sourdine du clip, et non celle de la piste, pour cette raison.

### 11/12/2026 : rognage MIDI, sends, contrôleurs et sélection d'automation

Compilé et testé avec la passe suivante. Aucune limite du chapitre 3 levée dans cette passe.

| Défaut | Correction |
|---|---|
| « Crop » d'un clip MIDI bouclé, décalé ou raccourci déplaçait les notes ou faisait revenir des notes masquées | Il garde ce que le clip joue, à sa place ; la boucle est écrite en notes |
| Copier un clip d'automation de send vers une piste sans ce send n'avait aucun effet audible | Le send est créé côté moteur, comme pour une voie neuve |
| Un contrôleur MIDI mappé sur un fader déplaçait aussi les autres canaux sélectionnés | Seul le canal mappé bouge |
| Capture n'enregistrait pas les mouvements des sends, et leur automation luttait contre le potard | Ils sont enregistrés (`app/capture.rs`, `mixer/channel_strip.rs`) |
| Après avoir choisi un point d'automation puis un clip (ou replié les voies), Suppr effaçait le point au lieu du clip | La sélection du point est lâchée |

### 11/12/2026 : sélection sur plusieurs voies, clips empilés, instrument plugin

Compilé et testé le 11/12/2026, ainsi que les deux passes ci-dessous (marquées alors non compilées).

| Défaut | Correction |
|---|---|
| Copier après un rectangle sur plusieurs voies ne prenait que la première | Toutes les voies du rectangle (`domains/arrangement/duplicate.rs`, `selection_lanes`) |
| Couper, de même | Idem |
| Scinder, de même | Idem |
| Couper une plage laissait le clip voisin lié en fondu enchaîné à un clip supprimé | Le lien est rompu (`ops.rs`) |
| Créer un clip MIDI sur un autre (sélection ou double-clic) empilait les deux | Le nouveau prend la place, comme tout clip posé |
| Charger un instrument plugin à la place d'un autre gardait ses modulateurs et commandes MIDI | Ils sont libérés, sauf à la réouverture du même plugin (`app/midi_mapping.rs`) |
| Limite : la voie d'un groupe ne montrait pas les prises en cours | Elle les montre |
| Limite : pas d'aide au survol sur les boutons du mixeur | Ajoutée |

### 11/12/2026 : retrait d'appareils, découpe vers Drum Rack et 3 limites

**Non compilé ni testé** : les tests sont écrits mais pas encore lancés.

| Défaut | Correction |
|---|---|
| « Slice to Drum Rack » ignorait l'enveloppe de gain du clip | Elle est écrite dans les tranches (`app/drum_rack_preparation.rs`) |
| Découper un clip désactivé donnait des notes actives | Le clip MIDI reste désactivé |
| Retirer un effet laissait ses liens de modulateur, qui occupaient des places (« Missing effect ») | Ils sont retirés (`domains/modulation.rs`) |
| Retirer un effet laissait ses commandes MIDI : le contrôleur (pédale comprise) restait pris | Elles sont libérées (`app/midi_mapping.rs`) |
| Retirer ou changer l'instrument laissait ses commandes MIDI, qui agissaient sur un autre paramètre du nouveau | Même correction |
| Supprimer un retour laissait les commandes MIDI des sends vers lui | Libérées (`domains/arrangement/project_tracks.rs`) |
| Limite : 4 modulateurs par canal | 8 ; au-delà de 4, les onglets sont numérotés |
| Limite : pas d'aide au survol sur les boutons des voies d'automation | Ajoutée |
| Limite : la voie d'un groupe ne montrait pas la sélection de temps | Elle la montre (`widgets/group_lane.rs`) |

### 11/12/2026 : enveloppe de gain, jonction de clips, scènes MIDI et 3 limites

**Non compilé ni testé** : les tests sont écrits mais pas encore lancés.

| Défaut | Correction |
|---|---|
| Export des scènes en MIDI : les notes d'un clip désactivé étaient écrites | Écartées, le clip garde sa place (`app/scene_midi.rs`) |
| Étirer un clip audio vers la gauche faisait glisser son enveloppe de gain sur le son | Elle reste en place, la partie gagnée tient le premier niveau (`clip_trims.rs`) |
| Même glissement en saisissant Source Start ou Source End | L'enveloppe suit le son (`audio_clip_inspector.rs`) |
| Joindre un clip mono et un clip stéréo perdait le canal droit du stéréo, ou laissait le mono à gauche seul | Le résultat a la largeur du plus large (`audio_join.rs`) |
| Joindre des clips MIDI retirait leur grille de swing | Gardée quand ils la partagent (`media_ops.rs`) |
| Joindre des clips retirait leur couleur | Celle du premier clip est gardée |
| Limite : la chaîne d'appareils ne défilait pas pendant le glisser d'un effet | Elle défile près d'un bord (`app/device_drag.rs`) |
| Limite : 8 cibles par modulateur | 16 |
| Limite : pas d'aide au survol sur les boutons des voies de prise | Ajoutée |

### 11/12/2026 : vue MAP retirée, six bugs du navigateur et 3 limites

La vue MAP du navigateur (carte des échantillons) est retirée : il ne reste que la liste.

| Défaut | Correction |
|---|---|
| Ajouter un tag à une sélection dont une partie l'avait déjà le retirait à cette partie (et arrêtait une version de développement) | Tous les fichiers le reçoivent (`domains/browser.rs`) |
| Depuis Pinned, Recent ou un tag, déplier un dossier ne l'affichait pas | Le lieu spécial est quitté |
| Supprimer le seul tag du lieu affiché laissait une liste de tags vide | Retour aux dossiers (`state/browser_tags.rs`) |
| Un son sélectionné par clic droit n'était pas lu : cliquer ensuite dessus ne jouait rien | Il est lu sans être joué (`app/update_media.rs`) |
| Même défaut après une sélection par Ctrl+clic (y compris un fichier MIDI) | Même correction |
| La recherche était sans effet dans Pinned, Recent et les tags | Elle filtre ces listes par nom de fichier |
| Limite : 48 grains par voix dans le Granular Synth | 112 |
| Limite : Humanize retenait 256 événements | 512 |
| Limite : pas d'aide au survol dans la colonne du navigateur (sections, actions, retrait d'un dossier) | Ajoutée |

### 11/12/2026 : en-tête du rack, deux bugs du moteur et 3 limites

Compilé et testé avec la session suivante, le même jour : tout passe.

| Défaut | Correction |
|---|---|
| L'en-tête du panneau de détail (Clip, Devices, nom de la piste) prenait environ 48 px | Environ 28 px : marge haute et écart de 4 px, boutons plus bas (`views_detail.rs`, `segment_group.rs`) ; planchers du panneau audio et du piano roll réduits de 20 px |
| Un lancement « At End » en attente à la fin d'une prise de longueur libre gardait son échéance d'avant la prise : il ne partait jamais | Il part à la fin de la première boucle de la prise (`engine_clip_record.rs`) |
| Tempo augmenté pendant la lecture, un saut calé à un échantillon de la tête restait en attente (arrondis différents) | Le saut reste devant la tête (`engine_clip_tempo.rs`) |
| Limite : en Perform, la courbe des LFO suivait la position d'Arrange | Elle suit l'horloge de Perform (`modulator_devices.rs`) |
| Limite : Follow et la grille de swing d'un clip n'avaient pas d'aide au survol | Ajoutée (`views_clip_swing.rs`) |
| Limite : la voie de vélocité s'effaçait tôt dans un panneau bas | 20 px de plus grâce à l'en-tête |

### Bugs de l'engine et 3 limites (10/12/2026)

| Défaut | Correction |
|---|---|
| Vue Clips : les LFO et sources aléatoires des modulateurs restaient figés à leur première valeur (l'horloge recevait toujours la position 0) | L'horloge des modulateurs suit celle de Perform (`engine_graph.rs`) |
| Boucle d'Arrange active, lecture lancée après sa fin : les clips audio étaient encore lus dans la boucle (le plus souvent du silence), alors que les notes suivaient la tête | Seul un bloc qui atteint la fin de la boucle revient à son début (`playback_source.rs`) |
| Boucle d'Arrange dépassant la fin du morceau : la lecture s'arrêtait au dernier clip sans boucler | L'arrêt automatique attend si la fin de boucle est devant (`transport.rs`) |
| Un tempo non numérique reçu par le moteur faussait toutes les positions | Ignoré (`transport.rs`) |
| Un clip lancé « At End » gardait son échéance quand on changeait la longueur du clip en cours : il partait au milieu d'une boucle | L'échéance suit l'édition (`engine_clip_record.rs`) |
| Limite : les clics du décompte n'étaient pas retardés de la compensation de latence | Retardés comme le métronome |
| Limite : en Perform, la modulation n'était mise à jour qu'une fois par bloc audio | Tranches de 64 images, comme dans Arrange |
| Limite : le menu d'un clip d'automation ne proposait que 16 pistes | Toutes les pistes, liste défilante |

Deux tests d'intégration (`clip_insertion`, `note_clip_insertion`) échouaient depuis la
correction « tempo changé pendant la lecture » : ils attendaient l'ancien échantillon de la
tête (16 au lieu de 14), mis à jour.

### Potard Swing du transport et 3 limites (10/12/2026)

| Défaut | Correction |
|---|---|
| Le potard Swing du projet prenait de la place dans la barre de transport sans usage pour Antonin | Retiré, avec son code ; la barre tient sur une rangée dès 1554 px (compacte) et 1690 px. Le Swing de piste (inspecteur de clip, Perform) reste ; la valeur de projet est toujours lue et enregistrée |
| Filtre Vowel : la largeur de Swarm était perdue | La différence gauche/droite passe par les mêmes formants |
| Rack sur une voie de plus de 8 canaux : les canaux au-delà de 8 n'étaient pas retardés | Retardés jusqu'à 32 canaux |
| Copie de clip par un geste réglé sur Alt : l'aimantation était suspendue | L'aimantation reste active tant qu'Alt sert à copier |

Du plus récent au plus ancien. Dernier lancement complet des tests : 4179 réussis,
4 ignorés, aucun échec (02/12/2026, workspace complet).

### 10/12/2026 : Tempo doublé de Raw à Warp, cas restants

- Une boucle de 16 mesures lue à moitié de son tempo ne pouvait pas être relue au
  double (32 mesures n'étaient pas admises), et une lecture au-delà de 200 BPM non
  plus : Warp jouait jusqu'à deux fois plus vite. La lecture va désormais à l'octave
  la plus proche du projet sans limite de mesures : la vitesse reste entre 0,7 et
  1,4 fois celle de Raw (`warp.rs`, `nearest_reading`).
- Un fichier déposé sans avoir été pré-écouté arrivait au tempo brut détecté, donc
  parfois doublé (`app/media.rs`).
- Le fantôme de glisser en Warp avait la longueur de la lecture brute et non celle
  du clip créé (`state/mod.rs`).
- Changement de règle : une boucle d'une mesure dans un projet deux fois plus lent
  est lue à moitié de son tempo (une demi-mesure) au lieu de jouer à demi-vitesse.



- `assets/demo-throne.foniq`, générée par `make_throne_demo` : set Exotic Trap à
  140 BPM sur mi phrygien dominant, 8 pistes, 6 scènes qui suivent la 10e minute du
  mix de référence (chute, passage nu, accroche clairsemée, voix) ; mélodies
  originales, aucun échantillon. Ajoutée aux paquets et au test des démos Perform.
  Rendu hors ligne : niveaux par bande à 2 ou 3 dB de la référence sur l'accroche,
  aucun échantillon saturé. Non écoutée à l'oreille ni ouverte dans l'application.
- Le premier rendu d'écoute envoyé était à la mauvaise fréquence (rendu à 44,1 kHz,
  écrit en 48 kHz) : 9 % trop rapide. Le projet de démo n'était pas touché.

### 10/12/2026 : Exécutables des plugins en double et aperçu d'enregistrement

- `cargo build` affichait quatre avertissements « output filename collision » : le
  paquet de l'application et `foniq-plugin-host` déclaraient les mêmes exécutables
  `foniq-plugin-bridge` et `foniq-plugin-scan`. Ceux de l'hôte, qui ne servent qu'à
  ses tests, s'appellent `foniq-host-bridge` et `foniq-host-scan` (compilé et testé, plus d'avertissement).
- La longueur dessinée pendant un enregistrement libre de Clip suit la signature
  (compilé et testé).

### 10/12/2026 : Signatures autres que 4/4

- Un fichier MIDI importé était arrondi à des mesures de 4 temps ; il suit la
  signature de la mesure où il est posé (celle de la scène dans un emplacement de
  Clip), de même que son fantôme et son pré-écoute (`midi_file_import.rs`).
- Un clip MIDI créé dans Arrange durait 4 temps quelle que soit la signature.
- La longueur du morceau, près de la vue d'ensemble, comptait des mesures de 4 temps.

Reste en 4 temps : le nombre de mesures des sections Perform.

### 10/12/2026 : Overdub MIDI sur un clip muet

- En enregistrement MIDI avec overdub, les notes d'un clip muet situé sous la prise
  étaient fusionnées dans le nouveau clip et redevenaient audibles
  (`app/midi_recording.rs`). Le clip muet est désormais recouvert sans être fusionné.

### 10/12/2026 : Bounce sur place et ce qui écoutait la piste

- Après un bounce sur place, les sidechains alimentés par la piste restaient sur la
  piste supprimée (le compresseur ne réagissait plus) et les contrôleurs MIDI du
  volume, du panoramique et des départs étaient oubliés. Ils passent sur la nouvelle
  piste audio (`track_freeze.rs`). Une entrée en resampling revient à l'entrée par
  défaut : seule une piste d'instrument peut être rééchantillonnée.

### 10/12/2026 : Suppression d'une plage de temps et noms des retours

- Supprimer ou couper une plage de temps laissait le morceau audio en place dès que
  son début ne tombait pas sur un échantillon entier (à 130 BPM, la plupart des
  temps) : la coupe était faite, mais pas la suppression (`ops.rs`).
- Un retour ajouté après la suppression d'un autre reprenait la lettre d'un retour
  existant, et un groupe faisait sauter une lettre ; la première lettre libre est prise.

### 10/12/2026 : Champ du tempo et déplacement de notes

- Taper « nan » comme tempo était accepté et faussait toutes les positions ; la saisie
  est refusée. La virgule est acceptée, et un tempo à décimales (87,5) ne s'affiche
  plus arrondi à l'entier.
- Aux flèches, des notes sélectionnées butant sur le début du clip ou sur la note la
  plus haute ou la plus basse s'empilaient ; la sélection s'arrête d'un bloc.
- « Double » après « Halve » superposait les notes cachées et leurs copies ; les
  copies les remplacent maintenant.

### 10/12/2026 : Tempo changé pendant la lecture de l'Arrange

- La tête de lecture gardait sa position en échantillons et sautait donc à un autre
  temps musical. Elle garde maintenant son temps, comme les notes, les clips warpés,
  la boucle et la vue Clips (`engine_clip_tempo.rs`, choix d'Antonin). Les clips
  audio non warpés, placés en secondes, se décalent par rapport à elle ; rien ne
  change pendant un enregistrement d'arrangement.

### 10/12/2026 : Copie d'une plage et point d'automation sélectionné

- Copier ou couper une plage de temps gardait toute l'enveloppe de gain du clip audio,
  écrasée dans le fragment ; elle est découpée comme à la coupe (`clip_copies.rs`).
  Les notes répétées coupées par la plage gardent aussi la durée de leurs coups.
- Supprimer un point d'automation placé avant le point sélectionné laissait la
  sélection un cran trop loin : Suppr effaçait ensuite le mauvais point.

### 10/12/2026 : Lecture après la fin de la boucle

- Boucle active, une lecture lancée après sa fin était ramenée dans la boucle au
  bout d'un bloc ; elle continue maintenant, comme dans Live (`transport.rs`).

### 10/12/2026 : Solo d'un groupe, aperçu et tonalité

- Un groupe en solo coupait les retours (reverb, delay) de ses pistes, et un groupe
  placé dans un autre devenait totalement muet. Un groupe en solo se comporte
  maintenant comme ses pistes en solo (`routing_solo.rs`, `soloed_buses`) ; un retour
  en solo ne change pas.
- L'aperçu d'un projet (écran d'accueil) ignorait la tonalité pour un effet Scale qui
  la suit, contrairement à la lecture et à l'export.

### 10/12/2026 : Enveloppe de gain des clips audio

- Bord droit redimensionné : le moteur ne recevait pas la nouvelle enveloppe et jouait
  l'ancienne étirée sur la nouvelle longueur, autre chose que le dessin.
- Dans un même glisser, raccourcir puis rallonger perdait les points dépassés, et chaque
  mouvement vers la droite ajoutait un point (jusqu'à la limite de 256).
- Join et le son rendu (export DAWproject d'un clip warpé, étiré ou inversé, séparation
  en stems) ignoraient l'enveloppe.
- Au passage : deux avertissements clippy dans `foniq-plugin-host/tests/routing.rs`
  faisaient échouer `cargo clippy --all-targets -D warnings` ; la ligne du chapitre 1
  sur `same_pitch_release…` est retirée (le test passe).

### 10/12/2026 : Clips désactivés, molette, scope sorti, vélocité

Chaque point a son test de non-régression, sauf la hauteur de la voie de vélocité
et la tonalité du piano roll citées plus bas comme telles.

- Un clip désactivé s'entendait : dans le lanceur de clips et les Sections
  (`perform/sections.rs`, `muted: false` en dur), après une capture vers l'Arrange,
  après Join (audio et MIDI : le résultat était actif et contenait le son muet), dans
  l'export MIDI et DAWproject (et un `enable="false"` n'était pas relu).
- La capture vers l'Arrange perdait l'enveloppe de gain des clips audio (non couvert
  par un test).
- Molette des potards : dans la seconde suivant un cran, une valeur changée autrement
  (Ctrl+Z, preset, autre onglet) était ignorée et le cran suivant la ramenait.
- Scope sorti sur l'Arrange : en changeant de piste ou d'onglet il restait, couvrant
  l'espace de travail sans bouton pour le refermer. Il suit maintenant sa carte.
- Voie de vélocité : quand le panneau affichait moins que la hauteur gardée, le bord
  ne bougeait pas au début du glisser (zone morte ; non couvert par un test).
- Limites levées : lanceur de clips et clips muets vérifié ; piano roll dans la
  signature de l'endroit du clip ; tonalité du projet gardée en DAWproject.

### 10/12/2026 : Scopes Wavetable d'après une image, sept tables de plus

- La vue du matin restait confuse et un point avec sa ligne suivait Position : refaite
  d'après l'image fournie (`widgets/wavetable_display.rs`), point, ligne et grille retirés,
  glisser dans le scope pour Position.
- Sept tables ajoutées (`wavetables.rs`). Évité au passage : le Hybrid Synth répartissait
  Timbre sur toutes les tables, donc les nouvelles auraient changé le son des projets
  enregistrés ; il reste sur les cinq premières (`table::CLASSIC`).
- Tests : chaque table distincte et mobile, chacune sans harmonique au-delà de son niveau,
  glisser sans saut en une étape d'annulation. Vu en image rendue hors fenêtre, pas écouté.

### 10/12/2026 : Perspective déformée des wavetables

- Les scopes OSC A et OSC B empilaient les cycles à plat sur toute la largeur, avec un
  grand débattement : ils se croisaient et la profondeur ne se lisait pas.
- Correction : projection orthogonale à 86 % du cadre, angle et largeur de cycle bornés
  sur les cartes larges, échantillons tenus dans la pile ; Position se glisse le long du
  rail en profondeur (`widgets/wavetable_display.rs`). Tests ajoutés
  (`wavetable_display_tests.rs`) : même taille de la première à la dernière frame, pile
  dans le cadre à cinq tailles, glisser relu, tailles nulles et Position non finie.
- Relu au passage : `widgets/plot_points.rs` (prise, glisser, relâchement), rien trouvé.
- Vu en image rendue hors fenêtre (quatre largeurs), pas dans la vraie fenêtre.

### 09/12/2026 : Molette imprécise sur les potards

- Cause : un cran de molette valait 2 % de la plage, arrondi ensuite pour les choix
  (Octave : 6 crans pour passer de 0 à -1), et plusieurs crans reçus avant le redessin
  repartaient tous de l'ancienne valeur. Sub (0..1 affiché en dB) sautait de 6 dB.
- Correction : `ParamFormat::wheel` (`domains/param_entry.rs`) déplace la valeur selon
  ce qu'affiche le potard : 1 dB pour les niveaux, 1 cran pour les choix et entiers,
  1/12 d'octave pour les fréquences, 1 point pour les pourcentages ; Maj ralentit.
  Le potard repart de son dernier cran pendant un geste (`effect_knob.rs`). Tests ajoutés.
- Étendu ensuite : cartes d'effets génériques, multibande, égaliseur de tranche, rack
  (paramètres et bornes de macro), effets MIDI (entiers), panoramique (2 points) et retard
  de piste (1 ms).
- Modulateurs aussi (`ModField::wheel`) : taux et temps par part d'eux-mêmes (au moins 1 ms),
  phase par 5 degrés (Maj : 1), pourcentages et quantités par point.
- 10/12 : tous les paramètres des instruments et effets intégrés vérifiés par test
  (`param_wheel_tests.rs` : un cran, relu sur l'appareil, change la lecture). Corrigés : choix
  et interrupteurs restés bloqués (`wheel_format`), temps et fréquences très bas, Drive,
  Reverb Room Size, ratios FM (pas de 0,5). Aussi : sends, macros et volume de chaîne du rack,
  clip audio, swing, sensibilité des transitoires (1 point au lieu de 5).
- Reste : le glisser reste linéaire sur la plage.
- À essayer dans l'application : molette sur Octave, Sub, Cutoff du Subtractive Synth.

### 09/12/2026 : Deux démos Exotic Trap

- `demo-trap-bazaar.foniq` (Midnight Bazaar) et `demo-trap-minaret.foniq` (Golden Minaret), générées par `make_trap_demo`, ajoutées aux paquets et au test « chaque piste s'entend ». Rendu hors ligne : crête 0,89, rien de non fini, le pont plus léger que le refrain. Mélodie sur la gamme phrygienne dominante, la tonalité du projet réglée sur Phrygien (la tierce majeure est hors de cette gamme : un dessin avec « accrocher à la gamme » la corrigerait).

### 09/12/2026 : Hauteur de la barre vélocité / chance / répétition

- Le bord haut de la barre sous le piano roll se glisse (40 à 240 px, gardée dans `ui.json`, champ absent = 64 px) ; le piano roll garde au moins quelques touches. Test : glissé vers le haut, bornes, valeur non finie.

### 09/12/2026 : Scope des Parametric EQ, Multiband Dynamics et Duck sur l'arrange

- Bouton de l'en-tête du Parametric EQ, du Multiband Dynamics et du Duck : leur scope seul passe sur toute la zone de travail, au-dessus de l'arrange ; réglages, tableau et mètres restent sur la carte. Un seul scope à la fois, fermé par le bouton de la carte (pas de croix sur le scope) ou par la suppression de l'effet. Tests : ouverture, remplacement, suppression, EQ natif refusé, Duck et Multiband, largeur des en-têtes à cinq boutons.

### 09/12/2026 : Granular Synth (priorité 54)

- Nouvel instrument `InstrumentKind::GranularSynth` (état `granular_synth` dans le fichier, ancien code inchangé) : sources bouclées générées (`granular_source.rs`), voix de grains (`granular_voice.rs`), réglages et rendu (`granular.rs`), carte et trois affichages à points (`widgets/granular_*.rs`), 14 presets, formats de valeurs, automation, enregistrement et relecture du projet.
- Tests : le son borné et fini de chaque source avec chaque filtre et des grains de 5 à 500 ms, le LA 220 Hz (et l'octave, et la molette de hauteur) mesurés à la FFT, rendu identique quel que soit le découpage du tampon, Position et Scan (brillance de la source), fenêtre (pic au Skew, dessus plat), réponse du filtre dessinée, bornes des réglages, accord à six voix sous 0 dBFS, boucle des sources sans raccord ; côté interface, glisser des points et points dans le tracé, présets appliqués puis relus et sonnants.
- Fiches périmées retirées du chapitre 3 (vérifiées dans le code) : le Transient Shaper a son anticipation de 1 ms depuis le 08/12/2026 (`LOOKAHEAD_SECONDS`, test `the_latency_is_a_millisecond_and_a_reset_forgets_the_delay`) ; le Comb du Hybrid Synth ne pouvait pas descendre sous 15 Hz, mais le potard Cutoff commence à 20 Hz : la limite n'était jamais atteinte.
- Au passage : les fins de ligne CRLF de trois fichiers de l'interface, un temps réécrites en LF par un script de la session, ont été remises avant la livraison.

### 08/12/2026 : clips d'automation (menu, duplication, copie vers une piste)

- Voir la ligne du chapitre 3. Tests : `a_duplicate_follows_its_clip_and_repeats_what_it_held`, `a_clip_copied_into_another_lane_leaves_its_own_alone` (cœur), `the_clip_last_pressed_is_the_one_command_d_duplicates`, `a_clip_copies_to_the_same_lane_of_another_track_and_not_to_a_device` (domaine), `a_right_click_on_a_bar_opens_its_menu_and_deletes_nothing`, `pressing_a_bar_picks_its_clip` (widget). Changement de comportement voulu : le clic droit sur une barre ne supprime plus, il ouvre le menu.

### 08/12/2026 : retard de piste, échelle du Visual Mix

- Retard de piste (« Track delay », 0 à 100 ms) : `TrackInfo::track_delay_ms`
  (ignoré dans le fichier quand il vaut 0, absent des anciens projets = 0),
  `EngineCommand::SetTrackDelay`, ligne à retard par piste (`mixer/track_delay.rs`,
  allouée à la création de la piste, aucune allocation au callback). Elle est posée
  sur le signal de la piste juste avant le fader, pour que la piste, ses envois avant
  et après fader et ses mesures sonnent ensemble ; aux deux endroits qui traitent un
  nœud (`engine_graph.rs`, et `engine_chains.rs` pour le rendu multicœur : le
  rendu hors ligne y passe, un premier essai ne posant le retard qu'au premier
  endroit n'a pas retardé l'export, vu par `the_track_delay_shifts_the_offline_render_like_live_playback`).
  Un rendu d'une seule piste ou d'un seul clip (`BounceMode::Track`, `Clip`) laisse le
  retard de côté, la piste le reprenant une fois replacée (`render_prepare.rs`) ; geler
  ou bouncer en place donne le retard à la nouvelle piste (`track_freeze.rs`).
  Annuler/rétablir : le retard fait partie de `ProjectTrack` (instantané) et de
  `swap_changed_controls` (renvoi au moteur). Potard : `KnobWidget::delay`, en
  Arrange (`track_header.rs`, dans la rangée du fader), Mix (`mixer_strip.rs`, dans la
  rangée du pan : la tranche garde sa hauteur) et Perform (`views_session.rs`).
  Tests : 7 sur la ligne (impulsion exacte, mono, plus de deux canaux, bornes et NaN, pas de
  rejeu d'ancien son, glissement), 2 en lecture directe, 2 en rendu hors ligne (avec et
  sans retard), allocation de la commande, bornes et envoi par le message, retour par
  `swap_changed_controls`, aller-retour du fichier et ancien fichier, potard, gel.
  Non écouté, non vu dans l'application.
- Visual Mix : la scène réduit l'échelle verticale sous -40 dB (`stage_position`,
  `SILENCE_ZONE` = 4 % de la hauteur au lieu de 15 %) ; retouchée le même jour sur votre retour (« zoomer à 300 % pour voir ») : le plancher est maintenant -20 dB (6 % de la hauteur), les points passent de 7 à 11 px, les textes de 9-10 à 12-13 px, la marge de 18 à 24 px. Potard de retard en Arrange : rangée du fader de 12 à 18 px (le potard et sa valeur), hauteur minimale d'une piste de 62 à 68 px (`TrackHeight::MIN`) ; Mix : 24 à 27 px. Sans transformer l'échelle de la fenêtre, ni vu dans l'application. Avant la retouche : les niveaux utiles occupent
  plus de la scène, donc la vue est plus grosse à l'écran, et le silence reste atteignable
  en bas. Le test qui plaçait l'unité aux trois quarts a été corrigé : elle est un peu
  plus bas qu'avant, changement voulu. Non vu dans l'application.

### 08/12/2026 : fondu enchaîné des prises, signature des paquets

- Prises (`domains/arrangement/takes.rs`, `comp_range`) : une partie montée rejoint
  les Clips du montage par un fondu enchaîné lié (`link_crossfade_pair`, 4 ms). Elle
  recouvre d'abord toute sa plage ; puis le Clip coupé à son début est rallongé de
  4 ms sous elle (`resize`) et celui coupé à sa fin avance de 4 ms (`audio_start_trimmed`),
  chacun seulement si son audio le permet et si ce n'est pas le même son au même
  endroit (`same_sound`). Le montage d'une même plage une seconde fois (changer de prise)
  ne laisse aucun reste. Tests du fichier : `a_part_joins_the_comp_by_a_crossfade_that_crosses_the_same_frames`,
  `comping_the_same_stretch_again_leaves_no_scrap_of_the_old_part`,
  `a_part_with_nothing_beneath_keeps_its_short_fades_and_links_nothing`,
  `the_same_sound_joined_to_itself_is_not_crossfaded`,
  `an_old_clip_that_ends_under_the_part_crosses_over_at_its_start_only`. Deux tests
  existants (`the_latest_pass_plays_and_earlier_ones_can_be_comped_back`,
  `recording_over_a_clip_keeps_it_as_a_take`) attendaient la géométrie sans
  recouvrement : leurs positions comptent maintenant les 176 images (4 ms à 44,1 kHz)
  du fondu, changement voulu. Non écouté dans l'application.
- Signature (`update_install.rs`, `release.yml`, `scripts/`) : voir la ligne du
  chapitre 3. La paire de clés a été créée ici ; la clé privée n'est pas dans le
  dépôt. Test de référence `the_release_key_accepts_what_the_workflow_signs_and_nothing_else`
  (signature faite par `openssl pkeyutl -sign -rawin`, comme la CI), qui a d'ailleurs
  attrapé une faute de recopie de la clé publique.

### 08/12/2026 : trois limites du chapitre 3 levées en partie

- Duck en mode Beat : la colonne de source de sidechain n'est plus proposée
  (`widgets/sidechain.rs`, `shows_for`) ; les routes déjà posées sont gardées.
  Test `a_duck_on_the_beat_shows_no_source_and_comes_back_with_the_sidechain`.
- Key Finder : la lecture porte l'accord utilisé (`KeyMeter::tuning_cents`,
  trouvé par Auto Tune ou réglé) et le cadran l'écrit. Tests
  `the_reading_says_the_tuning_it_was_made_under`, `a_silent_finder_reports_no_tuning`.
- Imager : des scopes sans mesure l'expliquent (`scope_note`).
- Vocoder : mesure par bande. `take_scope` rend l'enveloppe de chaque bande
  (`band_level_byte`, 0 = -60 dB, 255 = 0 dB, `head` = nombre de bandes en
  service, ignorée par la carte si elle ne correspond pas au réglage) sur le
  chemin `EffectScope` déjà existant, sans allocation. La carte (`VocoderBands`)
  remplit chaque bosse selon ce niveau ; sans mesure, elle reste dessinée pleine.
  Le Vocoder est ajouté aux deux listes de `device_meters.rs` (`is_metered`, sinon
  la mesure n'est jamais demandée, et `metered`) ; `clear_readings` vide aussi
  `scope`, pour que les bandes ne restent pas figées quand les mesures cessent
  (bypass, autre piste). Tests `the_bands_report_the_level_of_the_modulator_they_hear`,
  `the_reading_follows_the_number_of_bands_and_falls_silent_as_the_bands_die_away`,
  `a_band_reading_is_in_range_for_any_envelope`,
  `the_vocoder_bands_fill_as_far_as_the_device_measures_them`,
  `a_visible_vocoder_receives_the_level_of_its_bands`. Non vu dans l'application.
- Non retenues après examen : Humanize (la file de 256 événements est déjà
  sûre), trim de plusieurs clips (déjà fait pour toute la sélection), message
  « Schema error » d'ONNX Runtime (écrit avant la création de l'environnement,
  non réglable ici et non vérifiable sans la bibliothèque).

### 06/12/2026 : Mute et trim de clips, scope du Multiband, Key Finder

| Changement ou correction | Où |
|---|---|
| Mute Clip (audio et MIDI) : champ `muted` de bout en bout (clip UI, `ClipInfo`/`NoteClipInfo` avec valeur par défaut, `EngineClip`/`EngineNoteClip`, drapeau à l'insertion pour que tout `AddClip` le respecte), commande `SetClipMuted` (coupe aussi les notes tenues), menu contextuel « Mute Clip / Unmute Clip », clip voilé dans la ligne de temps. Une sélection mixte est d'abord muée, puis rallumée ensemble. Tests UI (6) et moteur (`a_muted_clip_plays_nothing_while_its_neighbour_does`) | `domains/arrangement/clip_mute.rs`, `commands.rs`, `engine_drain_commands.rs`, `playback_source.rs`, `mixer/groove.rs`, `widgets/timeline/clips_draw.rs` |
| Trim Start / End to Playhead dans le menu contextuel des clips audio et MIDI (réutilise les découpes existantes : le contenu garde sa place au trim du début) | `domains/arrangement/clip_trims.rs`, `app/views_overlays.rs` |
| Multiband Dynamics : scope de spectre par bande (analyse FFT partagée avec l'Imager, `band_analysis.rs`), 4 tests | `multiband_spectrum_display.rs`, `multiband_dynamics.rs` |
| Nouvel effet Key Finder : relevé `KeyMeter` (chroma, 24 ajustements, tonalité, confiance), `take_key_reading` → `EffectKey` → `CardPanelState::key`, cadran en cercle des quintes (majeures dehors, relatives mineures dedans, cellules éclairées par l'ajustement) et barres de chroma. 6 tests DSP (do majeur, tonalités mineures, accord à 428 Hz, silence et reset, entrées hostiles, changement de profil) et 4 tests du cadran | `foniq-dsp/src/key_finder.rs`, `key_finder_tests.rs`, `foniq-core/src/effect.rs`, `widgets/key_finder_display.rs` |

### 06/12/2026 : Imager 4 bandes, et trois limites levées

| Changement ou correction | Où |
|---|---|
| Nouvel effet Imager : quatre bandes (croisements Linkwitz-Riley 24 dB/oct, arbre avec all-pass de compensation pour une somme plate), une largeur mid/side par bande, lissée sur 8 ms. Carte : courbe en marches des largeurs (poignées de palier et de croisement déplaçables à la souris) et un scope par bande, sous son palier, avec le spectre après l'effet (FFT 2048, 96 barres). Un NaN ou l'infini en entrée est remplacé par 0 avant les filtres. Tests : somme plate de 50 Hz à 12 kHz, mono à Width 0, bande qui n'élargit que ses fréquences, scopes, silence, entrées hostiles, fréquences d'échantillonnage extrêmes, poignées du plot | `foniq-dsp/src/imager.rs`, `imager_tests.rs`, `widgets/imager_display.rs` |
| Nouveau relevé `BandSpectraMeter` (4 × 96 octets, sans allocation) : `AudioEffect::take_band_spectra`, événement `EffectBandSpectra`, panneau de la carte | `foniq-core/src/effect.rs`, `foniq-engine/src/engine_effect_meters.rs`, `events.rs`, `app/device_meters.rs` |
| Limite levée : le Tremolo se synchronise au tempo (Sync : 2 mesures à la triple croche, verrouillé sur la position du morceau en lecture comme l'Auto-Pan). Le point de Rate du graphe ne bouge plus quand Sync est actif. Test `synced_it_runs_at_the_songs_note_length_and_follows_its_position` | `tremolo.rs`, `widgets/shaping_display.rs` |
| Limite levée : le DeEsser a une écoute de la bande (Listen). Test `listen_gives_the_band_alone_and_the_meter_reads_the_reduction` | `de_esser.rs`, `widgets/simple_fx_device.rs` |
| Limite levée : le DeEsser a un vumètre de réduction (barre au centre de la bande sur le graphe) | `de_esser.rs`, `widgets/shaping_display.rs`, `app/device_meters.rs` |

### 05/12/2026 : séparation IA qui ne tournait pas

*Suite (06/12/2026) : les paquets livrent l'ONNX Runtime de Microsoft, voir « Distribution ».*

Sur un processeur sans AVX2, le worker plantait (SIGILL, code 132) dès le
chargement d'ONNX Runtime et FONIQ retombait sans bruit sur la séparation
intégrée : la « séparation IA » entendue était en fait le calcul. Le worker
vérifie AVX2 et explique quoi faire ; la fonction `system-ort` charge
l'ONNX Runtime du système (`ORT_DYLIB_PATH` ou les dossiers usuels).
Vérifié avec `libonnxruntime1.21` de Debian et HT-Demucs : 30 s séparées en
35 s. Mesure sur quatre extraits de démos (batterie, basse, autres connus) :
séparation intégrée 2,9 dB de SDR moyen, HT-Demucs 10,8 dB ; un affinage
hybride (Wiener + masques du calcul) les dégradait à 8,9 dB et n'a pas été
gardé.

### 05/12/2026 : démos Lofi, Psytrance et Minimal

Trois démos ajoutées, jouées par les instruments intégrés seuls :
`demo-lofi.foniq` (Rainy Window), `demo-psytrance.foniq` (Fractal Bloom),
`demo-minimal.foniq` (Quiet Machinery), et leurs générateurs dans
`crates/foniq-ui/examples/`. Chaque piste s'entend (test), les niveaux sont
mesurés ; **non écoutées**.

### 05/12/2026 : Clippy sans avertissement, ancien nom retiré

| Correction | Où |
|---|---|
| Clippy (toutes cibles, toutes features) donnait 17 avertissements : aucun ne reste sous Linux | `hybrid_voice.rs`, `vocoder.rs`, `engine_chains.rs`, `render_execute.rs`, `clip_slot.rs`, `modulator_display.rs`, `foniq-plugin-host/tests` |
| Le test du nombre d'effets attendait 31 au lieu de 35 | `foniq-core/src/effect.rs` |
| Un test du moteur échouait sous charge : une seule chaîne lente, que le thread audio pouvait toujours faire seul | `engine_stop_load_tests.rs` |
| Les références à l'ancien nom sont retirées (lecture des anciens projets, reprise des anciens réglages, remplacement des anciennes installations, site, README, historique) ; un crédit à l'auteur d'origine reste dans la section Licence du README | `app_folder.rs`, `extension.rs`, `Cargo.toml`, `foniq.iss`, `site/index.html`, `README.md` |

### 05/12/2026 : tout le projet visible en Arrange à l'ouverture

Ouvrir un projet gardait le zoom et le défilement d'avant : un long morceau
n'était vu qu'en partie. La vue Arrange cadre maintenant tout le morceau à
l'ouverture, et de nouveau quand la fenêtre donne sa taille si le projet a
été ouvert avant (au lancement). Test :
`an_opened_project_shows_whole_in_arrange`.

### 05/12/2026 : Convolution Reverb, Tremolo, DeEsser, Transient Shaper

| Changement ou correction | Où |
|---|---|
| Nouvel effet Convolution Reverb, d'après REVerence : convolution partitionnée sans latence (64 trames directes, partitions FFT de 64 puis de 1024 réparties sur le bloc), réponse reconstruite par morceaux hors du chemin critique et fondue, rien n'est alloué au rendu. Carte : réponse en dB avec RT60, ER/Tail, pré-délai, et EQ du signal traité, points déplaçables. Tests `convolution_tests.rs` (sortie égale à la convolution exacte, pré-délai, changement d'espace sans clic, valeurs extrêmes) | `foniq-dsp/src/convolution*.rs`, `widgets/convolution_display.rs`, `widgets/picture_fx_device.rs` |
| Trois effets de Cubase absents de FONIQ : Tremolo, DeEsser, Transient Shaper (EnvelopeShaper), chacun avec graphe à points et presets | `foniq-dsp/src/{tremolo,de_esser,transient_shaper}.rs`, `widgets/shaping_display.rs` |
| Bug confirmé par trace : la barre de presets de chaque carte construisait un effet à chaque image pour lire ses paramètres (`presentation` → `factory_presets` → `with_extras` → `create_effect`). Coûteux pour tous (allocations par image) et bloquant pour la Convolution Reverb. Les paramètres sont lus dans une table faite une fois (`factory::param_descriptors`), que le rack utilise aussi. Test `cached_descriptors_are_the_effects_own` | `foniq-dsp/src/factory.rs`, `domains/device_presets.rs`, `domains/rack.rs` |
| Limite levée : l'export MIDI d'un tempo automatisé prenait la valeur au début de chaque quart de temps, quand la lecture prend celle du milieu : les notes du fichier dérivaient de celles entendues. Il écrit désormais les paliers de la lecture (`tempo::tempo_steps`). Test `tempo_steps_time_every_beat_as_playback_does` | `foniq-core/src/tempo.rs`, `app/stem_export.rs` |
| Limite levée : le micro du Cabinet se déplace à la souris (Mic Position, Distance). Test `dragging_the_microphone_sets_its_position_and_distance` | `widgets/picture_fx_device.rs` |
| Limite levée : Wow et Flutter du Tape ont leurs points sur la courbe de dérive. Test `every_point_reads_back_its_own_settings` | `widgets/color_fx_display.rs` |

### 05/12/2026 : version 1.1.0 et site remis à jour

| Changement | Où |
|---|---|
| Version 1.1.0 (espace de travail, README) | `Cargo.toml`, `README.md` |
| Site : Perform décrit en vue Session (scènes, mixeur par colonne, retours, groupes), F1 à F3 et les pages à pads retirés des raccourcis, neuf instruments (Hybrid Synth et Mallets ajoutés avec leurs cartes), 31 effets (Vinyl, Cabinet, Vocoder) ; visite à seize touches refaite | `site/index.html` |
| Captures refaites avec la 1.1.0 sous Linux (fenêtre 1600 × 1000) : Perform et clip sur `demo-perform.foniq`, Arrange et Mix sur Northern Signal (`demo-anthem.foniq`) ; `og.png` et les captures du README aussi ; neuf images de l'ancienne grille à pads supprimées | `site/images/`, `docs/*.png` |
| README : plugins recevant molettes et aftertouch, instruments et effets à jour | `README.md` |

Les gros plans « automation » et « warping » restent ceux de la 0.8.1.

### 05/12/2026 : essais de plantage, plugins toujours isolés, gestes MIDI vers les plugins

| Correction | Fichiers |
|---|---|
| Une note de hauteur supérieure à 127 dans un clip (projet abîmé, ou clavier défectueux enregistré) faisait paniquer le thread audio : décalage d'un masque de 128 bits et index hors du tableau des 128 touches (`mixer.rs:486`), en release aussi. La piste se taisait pour de bon, et en rendu hors ligne l'export échouait. Ces notes ne sont plus planifiées. Tests `hostile_note_clips_render_without_panicking` et `a_damaged_project_opens_shows_and_plays_without_a_panic` (échouaient) | `mixer/groove.rs`, `render_hostile_tests.rs`, `app/hostile_project_tests.rs` |
| Après un panic rattrapé dans la chaîne d'une piste, le tampon du nœud restait à la piste (entre ses deux échanges) : le test de silence des chaînes le découpait vide et paniquait hors de la garde, sur le thread audio. Le tampon est rendu au nœud. Prouvé en retirant le filtre ci-dessus : avec ce seul correctif, la piste se tait proprement et le rendu dit pourquoi, au lieu d'un second panic (`engine_graph.rs:250`) | `engine_chains.rs` |
| Analyse des messages MIDI en direct : un octet de données à 0x80 ou plus (message tronqué, contrôleur défectueux) donnait une hauteur ou un contrôleur au-delà de 127. Ces messages sont ignorés. Tests `refuses_data_bytes_with_the_top_bit_set`, `every_byte_sequence_parses_into_midi_range_values` | `foniq-audio-io/src/midi_input.rs` |
| Import d'un fichier MIDI : un fichier avec beaucoup de notes tenues et des relâchements orphelins figeait l'import (appariement quadratique : 3,8 s en release pour 60 000 notes, des minutes au-delà). Une file par canal et par touche le rend linéaire (0,02 s). Un en-tête SMPTE à -128 faisait paniquer `midly` en debug ; refusé avant, et l'analyse est gardée contre tout panic. Tests `unmatched_note_offs_on_a_crowded_file_read_in_linear_time` (échouait), `random_bytes_never_panic_the_reader` (échouait) | `foniq-core/src/midi_file.rs` |
| Sans `foniq-plugin-bridge` à côté de l'application (lancée par `cargo run`, qui ne construit que `foniq`), les plugins étaient chargés dans le processus de FONIQ, sans le dire : un plugin qui plante fermait FONIQ. C'était le cas de l'instance de l'utilisateur (MÉMO du 04/12/2026). FONIQ sert désormais lui-même de pont (`foniq --plugin-bridge`) et de scanner (`foniq --plugin-scan`) quand les assistants manquent : les plugins restent toujours hors du processus. Vérifié : scan de Synth MultiBand par `foniq --plugin-scan`, démarrage et arrêt du pont intégré | `src/main.rs`, `bridge/child.rs`, `scanner.rs`, `scan_helper.rs` |
| Trois limites levées (chapitre 3) : les plugins d'instrument reçoivent le pitch bend, la molette de modulation et l'aftertouch de canal joués au clavier, remis au repos par Panic et au changement de piste. CLAP : messages MIDI sur le premier port de notes ; VST3 : paramètres déclarés par `IMidiMapping` ; plugins isolés : nouvel événement du pont. Aucune allocation au rendu. Tests `a_clap_instrument_hears_the_wheels_and_aftertouch_as_midi`, `a_vst3_instrument_hears_the_wheels_and_aftertouch_on_its_mapped_parameters`, `the_wheels_and_aftertouch_reach_a_plugin_in_its_bridge`, `plugins_get_each_gesture_as_midi_and_back_at_rest`, tests de `midi_expression.rs` | `foniq-core/src/midi_expression.rs`, `clap_host/instance.rs`, `vst3_host/instance.rs`, `bridge/*`, `engine_drain_commands.rs`, `domains/hardware_keys.rs` |
| Nouveaux tests d'entrées hostiles, qui passaient déjà : effets intégrés (`hostile_input_tests.rs` de `foniq-dsp`), instruments (`hostile_input_tests.rs` de `foniq-instruments`) | `foniq-dsp`, `foniq-instruments` |

### 04/12/2026 : plus de son hors 44,1 kHz, mixeur tronqué en plein écran

Reproduit dans la vraie application (Linux, sortie `pipewire`, démo D&B,
changement de fréquence déclenché pendant la lecture, son relevé par
`pw-record`) : après le passage à 48 kHz, la barre d'état disait « Kick &
Snare: Device was activated at a different sample rate » et la sortie restait
muette ; revenir à 44,1 kHz rendait le son. Le flux audio lui-même (cpal,
ALSA, PipeWire) fonctionne à toutes les fréquences, à l'ouverture comme à
chaud.

| Correction | Fichiers |
|---|---|
| Au changement de fréquence, le moteur adoptait la nouvelle fréquence mais le projet n'était rechargé que s'il contenait de l'audio : les instruments et effets (plugins, Delay, Exciter…) restaient activés à l'ancienne fréquence, et le moteur les mettait en silence. Un projet qui contient des appareils est désormais rechargé lui aussi. Vérifié dans l'application : son à 48 et 96 kHz après le changement (crêtes 0,55 et 0,51 contre 0 avant). Test `switching_the_device_rate_remakes_a_project_of_instruments_without_audio` ; le test `…_without_audio_converts_nothing` devient `…_without_audio_or_devices_converts_nothing` : un projet sans audio mais avec des appareils doit maintenant être rechargé | `app/project_sample_rate.rs`, `app/sample_rate_reopen_tests.rs` |
| Sous Arrange, les tranches du mixeur étaient étirées à la hauteur de la carte du Mix (toute la colonne moins le panneau des appareils) et non à celle du panneau : en plein écran 1920x1080, un pupitre de 546 px dans un panneau de 371 px, donc un défilement. Elles s'étirent désormais au panneau où elles sont. Test `under_arrange_the_strips_fit_the_pane_on_a_full_screen_window` (échoue sans le correctif) ; vérifié par capture en plein écran | `app/views_mixer.rs`, `app/views_shell.rs` |
| Journal des gels : plus d'alerte de silence avant le premier message de l'interface (la fenêtre s'ouvre, ce n'est pas un gel) | `ui_stall.rs` |

### 04/12/2026 : l'interface se figeait par moments pendant la lecture

Constaté sur l'instance ouverte (D&B.foniq, 327 Mo, Surge XT chargé sans le
pont) : le thread de l'interface relevé toutes les 5 ms via `/proc` restait
garé dans `jbd2_log_wait_commit` (attente du journal ext4), juste après des
écritures de `ui.json` et `plugins.json`. Le rendu d'une image de lecture,
mesuré à part sur ce projet, ne coûte que 2 ms en moyenne (vue, mise en page et
dessin), et la préparation d'une sauvegarde moins de 0,2 ms : ils ne sont pas en
cause.

| Correction | Fichiers |
|---|---|
| `ui.json` (58 appels : mixeur, Réglages, Browser, projets récents…) et `plugins.json` (à chaque fermeture des Réglages) étaient écrits avec un `fsync` sur le thread de l'interface. Un `fsync` attend le journal du disque, donc toute écriture en cours (auto-sauvegarde d'un gros projet, bounce) : plusieurs secondes de gel. Ils sont confiés à un thread d'écriture qui ne garde que le dernier contenu de chaque fichier ; les erreurs s'affichent dans la barre d'état ; tout est sur disque avant la fermeture (5 s au plus) et avant un redémarrage de mise à jour. Tests `the_writer_thread_keeps_only_the_newest_contents_and_lands_them`, `a_file_that_cannot_be_written_is_named_in_the_error` | `background_save.rs`, `ui_settings.rs`, `app/plugins.rs`, `app/update_project.rs`, `app/mod.rs` |
| Journal des gels : un chien de garde note dans `ui-stalls.log` (dossier des préférences, 512 Ko au plus) tout message ou toute vue de plus de 250 ms, et tout silence de plus d'une seconde hors du code de FONIQ (dessin, système de fenêtres, fenêtre d'un plugin), avec ce que faisait l'interface. Le thread de l'interface ne fait que noter deux nombres et un libellé borné à 96 octets. Tests `a_label_keeps_its_start_and_stops_formatting_a_long_message`, `a_label_never_cuts_a_character_in_half` | `ui_stall.rs`, `app/update.rs` |

### 04/12/2026 : trois limites levées (enveloppe AD/AR, LFO rapide, listes Carrier et Cabinet)

| Correction | Fichiers |
|---|---|
| L'éditeur d'enveloppe d'amplitude du Hybrid Synth dessinait un ADSR en mode AD et AR. AD tombe au silence (points Attack et Decay, qui ne règle que le temps), AR tient le niveau plein puis relâche (points Attack et Release). Tests `an_ad_envelope_falls_to_silence_and_its_fall_only_times_the_decay`, `an_ar_envelope_holds_full_level_then_releases`, `the_hybrid_modes_pick_their_shape` | `widgets/envelope_editor.rs`, `widgets/hybrid_device.rs` |
| La courbe d'un LFO se rafraîchissait à 30 images par seconde et un LFO rapide semblait figé ou à rebours. Elle passe à 60 images par seconde ; le chemin du point depuis l'image précédente est dessiné en traînée, et au-delà de 0,45 cycle par image le cycle entier s'éclaire sans point. Test `a_fast_lfo_leaves_a_trail_and_past_half_a_cycle_a_frame_blurs` | `widgets/modulator_display.rs`, `app/modulator_devices.rs`, `app/mod.rs` |
| Carrier du Vocoder et modèle du Cabinet se choisissaient par un potard à crans : ce sont des listes, comme le Carrier du Vocoder de Live. Test `carrier_and_cabinet_model_are_picked_by_name_in_their_order` | `widgets/picture_fx_device.rs` |

### 04/12/2026 : nouvel instrument Hybrid Synth

Synthé modulaire à la manière de Polymer de Bitwig : un oscillateur au choix
(Classic, Swarm, Pulsar, Sines, Wavetable) avec Shape et Timbre, sub et bruit ;
un filtre au choix (Ladder, SVF, Comb, Vowel, aucun) avec Character, suivi de
clavier et enveloppe propre ; enveloppe d'amplitude ADSR, AD ou AR ; Poly, Mono,
Legato et Glide. Carte à la manière de Polymer et du Subtractive Synth :
modules côte à côte (onglets quand la carte est étroite), affichages Oscillator
et Filter à la souris, deux éditeurs d'enveloppe, 14 presets. Enregistré dans le projet (`hybrid_synth`), automatisable.

| Vérification | Fichiers |
|---|---|
| Chaque oscillateur dans chaque filtre, réglages extrêmes, cinq notes de 24 à 127 : son fini, borné, et voix éteintes après le relâchement. Test `every_oscillator_through_every_filter_sounds_bounded_and_ends` | `hybrid_tests.rs` |
| Même son au bit près quel que soit le découpage des blocs (trame par trame, 37 trames, bloc entier), pour les 25 paires de modules ; et dans le moteur avec les huit autres instruments. Tests `rendering_in_any_cut_sounds_the_same`, `every_built_in_instrument_sounds_the_same_in_spans_as_frame_by_frame` | `hybrid_tests.rs`, `engine_stop_load_tests.rs` |
| Aucune allocation pendant le rendu (test commun à tous les instruments) | `tests/realtime_allocations.rs` |
| Sauvegarde et rechargement, réglages appliqués dans l'ordre ; 14 presets sans silence, saturation ni NaN. Tests `a_hybrid_synth_s_state_survives_a_save`, `saved_values_applied_in_order_read_back_and_sound_as_before`, `every_factory_preset_sounds_without_silence_overload_or_nan` | `track.rs`, `hybrid_tests.rs`, `device_presets.rs` |

### 04/12/2026 : la charge CPU ne redescendait pas à l'arrêt

Mesuré dans l'application release sous Windows (Northern Signal, 16 cœurs, CPU du
processus relevé par thread) : 62 % d'un cœur à l'arrêt avant, 20 % après ; en
lecture, 76 à 82 % dans les deux cas. Chiffre affiché par FONIQ : 24 % → 17 % à
l'arrêt. Moteur seul (`stop_load_of_the_demos`, ignoré) : 8,1 % → 5,1 % une fois
les queues éteintes.

| Correction | Fichiers |
|---|---|
| À l'arrêt, les 15 threads de rendu étaient réveillés à chaque bloc pour des chaînes muettes (environ 30 % d'un cœur au total, invisibles dans le chiffre affiché). Tant que chaque chaîne a fini le bloc précédent en silence (source et sortie), elles sont rendues sur le thread audio ; la première qui sonne rend la main au pool. Test `silent_stopped_chains_stay_on_the_audio_thread_until_one_sounds` | `engine_graph.rs`, `engine.rs` |
| Un instrument intégré était appelé une fois par trame même silencieux (aucun ne rend par bloc), à l'arrêt comme en lecture. À l'arrêt et sans Note Repeat, il est rendu par segments d'une note à la suivante, chaque note sur sa trame. Tests `a_stopped_instrument_renders_whole_spans_and_keeps_each_note_on_its_frame`, `a_built_in_synth_sounds_the_same_rendered_in_spans_as_frame_by_frame` | `mixer/note_repeat.rs`, `mixer/routed_notes.rs` |
| En lecture aussi, un instrument intégré est rendu d'une note à la suivante plutôt qu'une trame à la fois, sauf pendant un Note Repeat. Le son est identique au bit près pour les huit instruments, avec et sans arpégiateur. La lecture gagne peu (Northern Signal 25,2 → 24,5 % d'un cœur, moteur seul) : le coût est le calcul des voix. Les exports en profitent de même. Tests `every_built_in_instrument_sounds_the_same_in_spans_as_frame_by_frame`, `a_playing_clip_renders_its_instrument_in_spans_with_each_note_on_its_frame` | `mixer.rs` |
| Un effet à sidechain (6 Duck et 2 Compressor dans la démo) ne se reposait jamais. Il se repose quand son entrée et ses sidechains se taisent, et le premier son du sidechain le réveille. Test `an_effect_with_a_silent_sidechain_rests_and_wakes_when_the_key_sounds` | `engine_graph.rs` |

### 04/12/2026 : trois limites levées (Humanize, rack multicanal, Panic)

| Correction | Fichiers |
|---|---|
| Humanize : quand 64 notes attendaient déjà, un note off partait aussitôt alors que son note on attendait encore : la note restait bloquée (test qui échouait). La file tient 256 événements ; pleine, elle libère d'abord celui qui est dû le plus tôt, et un note on ne passe jamais devant un note off qu'il suit sur la même touche (une touche rejouée vite sonnait On, On, Off, Off). Tests `every_key_at_once_is_humanized_past_the_old_64_notes`, `a_crowd_past_the_queue_never_leaves_a_note_on_behind_its_note_off` | `foniq-core/src/midi_effects.rs` |
| Un rack sur une voie de plus de deux canaux laissait tout passer sans traitement. Il travaille la première paire et retarde les canaux 3 à 8 de sa latence, sans allocation sur le thread audio. Tests `a_rack_on_more_than_two_channels_works_the_first_pair_and_keeps_the_rest_in_time`, `a_rack_on_many_channels_never_crashes_and_leaves_those_past_eight` | `foniq-dsp/src/rack.rs` |
| Panic laissait un instrument désaccordé ou en vibrato quand la molette qui l'avait réglé n'était plus suivie (contrôleur débranché, autre piste visée). Panic remet pitch bend et modulation au repos sur chaque instrument, comme un MIDI Reset. Test `panic_puts_the_wheels_back_at_rest` | `engine_drain_commands.rs`, `views_control_status.rs` |

### 04/12/2026 : le modèle HT-Demucs refusé dans Réglages > Stems

| Correction | Fichiers |
|---|---|
| Le vrai export HT-Demucs (`htdemucs_fp16weights.onnx`) était refusé : « does not fix the number of stems », car sa sortie `stems` ne nomme que des dimensions symboliques (`Addstems_dim_0…3`). Un modèle qui laisse ce nombre ouvert est accepté ; le worker le lit dans la première réponse du modèle (2 à 8 stems stéréo, sinon erreur). Vérifié avec le vrai modèle : un kick 808 séparé va à 99,9 % dans Drums (−18 dBFS, les autres sous −65). Tests `a_model_that_names_every_output_dimension_is_taken`, `a_model_that_leaves_its_stems_open_gives_them_with_its_first_answer`, `an_empty_clip_gives_no_stems_rather_than_a_crash` | `foniq-dsp/src/onnx_model.rs`, `foniq-stem-worker/src/lib.rs`, `domains/stem_model.rs` |

### 03/12/2026 : écran d'accueil, points des courbes, navigation et piano roll

| Effet corrigé | Où |
|---|---|
| Le piano roll ne nommait que les do. Chaque touche porte son nom, comme dans Live ; le do de chaque octave reste plus grand. Test `every_key_of_the_piano_roll_is_named` | `widgets/piano_roll/draw.rs` |
| L'aperçu de l'écran d'accueil laissait muets les clips warpés, étirés ou transposés, les samples du Sampler et des pads de Drum Rack, et l'audio d'un fichier DAWproject. Les clips sont étirés comme à l'ouverture du projet, les samples lus, l'audio DAWproject lu dans l'archive ; les clips au-delà des 20 s écoutées ne sont plus lus. Tests `a_transposed_clip_is_heard_transposed_not_silent`, `a_dawproject_s_audio_is_read_from_inside_its_archive` | `app/project_preview.rs`, `foniq-project/src/dawproject.rs` |
| Un modèle par défaut renommé ou déplacé hors de l'application cessait de l'être. Son empreinte (taille et début du fichier) est gardée dans les réglages ; au démarrage, il est retrouvé dans le dossier des modèles ou son ancien dossier. Test `a_default_template_renamed_outside_the_application_stays_the_default` | `app/welcome.rs`, `domains/welcome.rs`, `ui_settings.rs` |
| Un clic ou un double-clic sur un clip ne rouvrait pas le panneau masqué sous l'Arrange. Un double-clic sur un clip le sélectionne et montre son éditeur, comme dans Live. Tests `a_double_click_on_a_clip_brings_back_its_editor`, `a_double_click_on_a_clip_selects_it_and_opens_its_editor` | `widgets/timeline/clips.rs`, `domains/view.rs` |
| À l'arrêt, un delay aux échos espacés de plus de 4 s perdait ceux qui restaient. Chaque effet dit combien de silence sa queue demande avant le repos (Delay 20 s, Echo 10 s). Test `a_slow_delay_rests_only_after_the_silence_it_asks_for` | `effect_sleep.rs`, `foniq-dsp/src/effect.rs` |
| Les courbes de quinze appareils ne se réglaient qu'aux potards. Un module commun (`plot_points.rs`) donne des points à la souris, une étape d'annulation par geste et le curseur main : Phaser, Echo, Auto-Pan, Drive, Limiter, Duck, Bitcrush, Chorus, Flanger, Pitch Shifter, Ring Modulator, Frequency Shifter, Tape, Exciter, Microshift, Vocoder et Position de Wavetable. Tests `plot_points_tests.rs` | `widgets/plot_points.rs`, `widgets/*_display.rs` |
| Un saut calé sur la mesure demandé pendant une Capture était immédiat. Il attend sa mesure comme hors Capture, puis ferme la Capture au saut (la réservation de retrait est un compteur atomique : rien n'alloue sur le thread audio). Test `a_jump_queued_during_a_capture_waits_for_its_bar_then_closes_the_capture` | `engine_transport_commands.rs`, `engine_tempo.rs` |
| La barre de contrôle passait sur deux rangées sous 1776 px. Entre 1640 et 1776 px, elle reste sur une rangée avec un transport compact (sans le temps écoulé ; Click, Map et la grille plus étroits), vérifié par le banc de mise en page avec la police normale et une police très large. Test `the_control_bar_is_one_row_when_it_fits_and_two_when_it_does_not` | `app/views_control_bar.rs`, `app/views_transport.rs` |

### 03/12/2026 : fichiers manquants, mises à jour et stems

| Effet corrigé | Où |
|---|---|
| Mallets n'avait pas de pédale propre. Nouveau réglage Pedal (automatisable, mappable) : à partir de la moitié, les étouffoirs sont levés et une touche relâchée sonne jusqu'à ce que la pédale remonte, comme sur un vibraphone. Ajouté à la fin des réglages : un ancien projet s'ouvre pédale relâchée. Test `the_pedal_lets_a_bar_ring_after_its_key_until_it_comes_up` | `mallets.rs`, `widgets/mallets_device.rs` |
| Séparation en stems : l'image stéréo de chaque stem était apprise sur tout le clip. Elle l'est maintenant par tranches de 8 s, avec l'image du clip entier comme a priori léger, et passe d'une tranche à l'autre en fondu. Sur une guitare qui passe de gauche à droite : Other 8,0 dB au lieu de 7,3. Le chant d'essai garde ses 4,4 dB (une tranche). Test `an_instrument_that_moves_is_followed_stretch_by_stretch` | `foniq-dsp/src/stems.rs` |
| Au-delà de deux canaux, les canaux suivants reprenaient le second. Chaque paire (et un dernier canal seul) est séparée à part, par la séparation intégrée comme par le modèle. Tests `each_pair_of_channels_is_separated_on_its_own`, `a_model_hears_each_pair_of_channels_and_every_stem_keeps_them_all` | `foniq-dsp/src/stems.rs`, `app/stems.rs` |
| La séparation n'avait ni progression ni annulation. La barre du bas montre « Stems », sa progression et Cancel ; le worker ONNX est suivi par ses lignes `progress` et arrêté au besoin ; rien n'est gardé d'une séparation annulée. Une seconde demande attend la première. Tests `a_cancelled_separation_changes_nothing_and_frees_the_next`, `the_built_in_separation_stops_and_reports_its_progress`, `a_separation_stops_when_asked` | `app/stems.rs`, `app/views_shell.rs`, `foniq-dsp/src/stems.rs` |
| Les bounces, pistes gelées et stems d'un projet jamais enregistré allaient dans le dossier temporaire, que le système peut vider. Ils vont dans Documents/FONIQ/Unsaved Renders (comme Live garde les enregistrements d'un Set non enregistré) | `app/bounce.rs` |
| La recherche des fichiers manquants s'arrêtait après 400 000 fichiers et prenait le premier fichier du nom. Plus de plafond : le dialogue compte les fichiers vus et a un bouton Stop. Parmi les fichiers du même nom, elle écarte ceux trop courts pour leurs clips (durée lue dans l'en-tête) et préfère celui dont les dossiers finissent comme ceux de l'original. Tests `of_two_files_of_the_name_the_one_long_enough_in_the_same_folders_wins`, `a_stopped_search_ends_and_counts_what_it_looked_at`, `a_clip_says_how_long_its_file_must_be_unless_warped` | `domains/missing_files.rs`, `app/missing_files.rs`, `foniq-audio-io/src/file_io.rs` |
| Une mise à jour refusait de s'installer avec des modifications non enregistrées. Le bouton devient « Save and install » : il enregistre, puis installe une fois l'enregistrement fini ; un Save As abandonné ou un échec annule l'installation. Tests `an_unsaved_project_is_saved_before_an_update_goes_in`, `the_update_goes_in_once_the_save_is_done` | `app/update_services.rs`, `app/update_project.rs`, `app/views_shell.rs` |
| Une version publiée sans `SHA256SUMS.txt` s'installait sans vérification. Toute version après 1.0.0 doit avoir ses sommes, sinon rien n'est installé. Test `a_sum_is_read_from_a_sums_file_and_checked` | `update_install.rs` |

### 03/12/2026 : plein écran

| Effet corrigé | Où |
|---|---|
| Aucun moyen de passer la fenêtre en plein écran. Bouton en haut à droite de la barre (dernier élément, en une ou deux lignes) et raccourci F11 réglable, comme Bitwig et Live sous Windows. L'application lit le mode réel de la fenêtre avant de le changer : une sortie par le système ne demande pas deux clics. La barre tient sur une ligne à partir de 1776 px au lieu de 1730. Tests `fullscreen_tests.rs` | `app/views_control_bar.rs`, `app/actions.rs`, `domains/view.rs`, `shortcuts.rs` |

### 03/12/2026 : boutons sous l'Arrange, pré-écoute Warp, CPU à l'arrêt

| Effet corrigé | Où |
|---|---|
| Rien ne permettait de masquer l'éditeur et le rack sous l'Arrange ni d'y voir la console. Deux boutons à droite de l'aide, dans la barre du bas, montrent l'un ou l'autre, ou rien pour n'avoir que le séquenceur (comme les boutons de panneau du pied de fenêtre de Bitwig). Le choix est gardé. Tests `arrange_panes_tests.rs` | `app/views_shell.rs`, `domains/view.rs`, `ui_settings.rs` |
| Pré-écoute : passer de Raw à Warp doublait le tempo d'une boucle dont le tempo entendu est à moitié (Drum and Bass lu à 87). Sa longueur valait alors 1 mesure à 87 au lieu de 2 à 174. Warp prend désormais la lecture la plus proche du tempo du projet. Test `warp_reads_an_ambiguous_loop_at_the_octave_of_the_project` | `warp.rs`, `state/browser_state.rs`, `app/media.rs`, `app/media_import.rs` |
| À l'arrêt, chaque effet de chaque piste restait calculé. Un effet natif silencieux depuis 4 s n'est plus appelé tant que rien ne l'atteint ; une commande, un son ou la lecture le réveillent dès leur bloc. Tests `effect_sleep_tests.rs` | `effect_sleep.rs`, `engine_graph.rs`, `engine_chains.rs`, `engine_drain_commands.rs` |

### 03/12/2026 : aperçu à écouter, clips warpés au tempo, signature des scènes, Perform

| Effet corrigé | Où |
|---|---|
| L'aperçu d'un modèle ou d'un projet n'était qu'un texte, et un fichier DAWproject n'en avait pas. Il dessine désormais les clips de chaque piste et fait écouter les 20 premières secondes de l'Arrange, rendues en arrière-plan sur le bus d'écoute du Browser ; un DAWproject a son aperçu, lu sans son audio. Tests `project_preview_tests.rs`, `a_rendered_preview_plays_only_if_still_asked_for_and_stops_with_the_screen`, `a_preview_reads_the_structure_and_writes_no_audio` | `app/project_preview.rs`, `app/welcome.rs`, `app/views_welcome.rs`, `foniq-project/src/dawproject.rs` |
| Après un changement de tempo pendant la lecture, un clip audio warpé jouait son étirement à l'ancien tempo depuis sa nouvelle place, puis débordait. Le moteur le lit désormais plus vite ou plus lentement (`tempo_rate`) jusqu'au nouvel étirement : il reste sur ses temps et finit sur sa mesure. Dans la vue Clips, le moteur règle lui-même les clips warpés en cours. Tests `a_stretch_for_another_tempo_reads_faster_and_ends_on_its_beat`, `a_warped_launcher_clip_reads_its_stretch_at_the_new_tempo`, `a_replaced_stretch_plays_at_its_own_speed_again`, `a_warped_arrange_clip_keeps_its_beats_while_its_new_stretch_is_made` | `playback_source.rs`, `engine_clip_tempo.rs`, `engine_drain_commands.rs`, `app/media_import.rs`, `domains/perform/sections.rs` |
| Un étirement arrivé après un second changement de tempo rejouait à vitesse normale au mauvais tempo : il garde maintenant la vitesse qui le cale sur le tempo actuel | `app/update_audio_edits.rs` |
| La signature d'une scène ne valait que pour le métronome, la quantification et le compteur. Décomptes (accent à chaque mesure de la signature), début et fin des prises de clip, longueurs d'enregistrement, follow actions et grille du piano roll la suivent ; la capture vers l'Arrange écrit chaque signature à la mesure où elle a été jouée et rend la précédente après. Tests `a_clip_take_starts_and_stops_on_the_bars_of_the_scene_signature`, `a_count_in_in_seven_eight_accents_each_bar_of_seven_eighths`, `follow_times_count_bars_and_beats_of_the_signature`, `the_signatures_perform_played_in_reach_arrange_at_their_positions` | `engine_clip_record.rs`, `engine_section_record.rs`, `follow_action.rs`, `app/capture.rs`, `domains/perform/capture.rs` |
| Perform : les pages Track Mutes et Instrument (16 pads) sont retirées de l'en-tête et de F1 à F3, à la demande | `app/views_perform_header.rs`, `app/keyboard.rs`, `domains/perform.rs` |

### 03/12/2026 : moteur en multi-thread, valeurs non finies, points des courbes

| Effet corrigé | Où |
|---|---|
| Un plugin du pont calculé sur un fil de calcul attendait sans échéance : les fils n'avaient pas celle du bloc. Test `workers_render_against_the_caller_s_deadline` | `render_pool.rs` |
| Une panique pendant le calcul d'une piste à part laissait un demi-bloc dans ses tampons (avec fils) ou arrêtait tout le moteur (sans fils). La piste se tait désormais dans les deux cas et l'interface est prévenue. Test `a_chain_that_panics_goes_silent_the_same_way_with_or_without_threads` | `engine_chains.rs`, `mixer.rs`, `engine_processing.rs` |
| Une panique du moteur sortait du callback audio, ce qui arrêtait le flux. Elle est rattrapée : silence et message. Tests dans `audio_stream/callback_tests.rs` | `audio_stream/callback.rs` |
| Un NaN ou un infini sortant d'un plugin restait pour toujours dans les reverbs et delays placés après lui, et pouvait atteindre la carte son. Il est mis à zéro, avec une alerte par instance (test `invalid_samples_are_silenced_and_reported_once`). La sortie vers la carte est nettoyée elle aussi | `foniq-plugin-host/src/wrappers`, `audio_stream/callback.rs` |
| Un export qui paniquait détruisait ses plugins hors du thread principal | `tasks/render.rs`, `stem_export.rs` |
| Le message d'échec d'un appareil montrait des identifiants au lieu du nom de la piste | `engine_events.rs` |
| L'éditeur d'enveloppe partagé envoyait toujours à l'instrument de la piste. Il suit maintenant l'appareil (pad de Drum Rack compris). Test `a_drum_pad_envelope_edits_that_pad_and_not_the_track_instrument` | `widgets/envelope_editor.rs` |
| Charte : enveloppes, coupures, Reverb et Delay sans point à la souris (voir le chapitre 2) | `synth_display.rs`, `reverb_display.rs`, `delay_display.rs` |

### 03/12/2026 : démo « Amber Meridian »

Ajout sans bug corrigé. `assets/demo-meridian.foniq`, écrite par
`examples/make_meridian_demo.rs`, rejoint les démos testées
(`demo_project_tests.rs`). Revue du fichier : toutes les notes mélodiques sont
dans do mineur, aucun clip ne se chevauche sur une piste, aucune note ne dépasse
son clip (une l'était dans le premier jet : le dernier pluck de chaque mesure,
raccourci). **À écouter** : équilibre du lead, des cloches et des basses, niveau
du master.

### 03/12/2026 : limites levées (chapitre 3) et sortie ALSA

| Effet corrigé | Où |
|---|---|
| Calcul sur plusieurs cœurs : un fil de calcul encore dans le bloc précédent pouvait voir le nombre de tâches du suivant et prendre une tâche de trop. Elle était alors calculée deux fois, et le bloc pouvait se terminer avant elle (course de données sur le thread audio). Repéré par un échec intermittent de `every_job_runs_exactly_once_run_after_run`. Le bloc précédent est fermé avant que tâche et compteurs changent ; le nouveau test `a_late_worker_never_takes_a_job_of_the_next_run` échouait 5 fois sur 8 avant la correction | `foniq-engine/src/render_pool.rs` |
| Sous Linux, une fréquence que le périphérique n'a pas prise (ALSA choisit « la plus proche » sans le dire) faisait tourner le moteur à une autre fréquence que la carte ; une taille de tampon exacte refusée à certaines fréquences. Garde-fous posés, bug d'origine non reproduit (voir chapitre 1) | `third_party/cpal-alsa/src/host/alsa/mod.rs` |

Limites levées :

- Results nomme « Samples » la racine des samples fournis, comme Library.
- Un clip d'automation porte le nom du paramètre automatisé.
- Le témoin d'écrêtage d'une piste, d'un groupe, d'un retour et du master
  reste allumé jusqu'au clic sur le vu-mètre, comme dans Live (Message
  `ClearClipWitness`).
- Le zoom et le cadrage du Visual Mix sont gardés quand on change d'onglet ou
  de vue ; le Visual Mix montre aussi le master (dessous) et les groupes.
- La carte Modulators se replie par un double-clic sur son titre ; le repli
  est enregistré avec le projet (champ `modulators` de `FoldedDevice`, absent
  des anciens fichiers).
- Chaque tour de la boucle d'Arrange tire à nouveau la probabilité des notes ;
  le premier tire comme l'export (`arrange_loop_pass` du moteur).
- Tape et Exciter saturent à deux fois la fréquence : repliement au moins
  4 fois plus faible (mesuré à 9 et 7 kHz). Tape garde sa latence, Exciter
  déclare 15 échantillons.
- Mallets : Tremolo et Rate (moteur des Vibes, un balancement pour toutes les
  notes) et Width (notes graves à gauche, aiguës à droite) ; à 0, le son est
  celui d'avant.
- Macros d'un Effect Rack : chaque paramètre mappé a ses potards Min et Max,
  comme la plage d'un mapping de Live ; le réglage passe au moteur sans
  reconstruire le rack (pas de queue coupée) et s'enregistre avec le rack
  (indices `range_param` à partir de 10 000).
- L'aimantation « 1 Bar » à « 8 Bars » d'Arrange tombe sur les vraies barres
  de mesure, changements de signature compris ; le piano roll trace ses
  barres et aimante selon la signature du projet (`GridConfig::meter`, non
  enregistré dans les réglages, recopié après chaque message).
- La longueur d'un clip (inspecteur) et l'affichage pendant un glisser de clip
  comptent dans la signature (`length_label_in`,
  `bars_beats_sixteenths_in`, `MeterMap::position_label`).
- Velocity (Curve, Low, High, Random) et Humanize (Timing, Force) se règlent
  par potards sur toute leur plage, un glisser faisant une seule annulation.
- Visual Mix : des pastilles au même endroit s'écartent en couronne autour de
  lui ; chacune se voit et se saisit, et le glisser déplace la vraie valeur.

- Une voie d'automation qui porte des clips garde sa valeur la plus haute sous
  la barre de titre : point et barre se voient et se saisissent chacun.
- La carte Modulators prend trois largeurs (460, 540, 620 px) selon la place
  de la section d'appareils ; la colonne des réglages se resserre et laisse au
  moins 200 px aux cibles.
- Une voie de prise se renomme d'un clic sur son nom (fenêtre « Rename
  Take ») ; le nom est enregistré et s'annule. Un nom vide ou inchangé ne
  laisse pas d'étape d'annulation.

- Un potard modulé montre par un anneau fin jusqu'où ses modulateurs le
  mènent, comme Bitwig : une enveloppe d'un côté, un LFO ou l'aléatoire des
  deux (`modulation_ranges_of`).
- Le décompte se choisit par un clic droit sur le bouton Click
  (« Count-In: None / 1 Bar / 2 Bars / 4 Bars »), comme le menu du métronome
  de Live.
- La recherche des fichiers manquants suit les liens ; chaque dossier n'est
  parcouru qu'une fois par son chemin réel, une boucle de liens s'arrête.

Zone relue : la grille d'aimantation (`state/ui_types.rs`, `timeline_snap.rs`)
et ses appelants, puis le renommage (`domains/view.rs`, `RenameRequest`). Pas
de défaut trouvé hors des limites levées. Non levée : l'automation des
paramètres internes d'un rack, qui demande au moteur l'échelle de ces
paramètres et une renumérotation quand un appareil bouge.

### 03/12/2026 : notes bloquées dans les plugins

| Effet corrigé | Où |
|---|---|
| Une note jouée sur un clavier MIDI pouvait rester tenue sans fin dans un plugin (constaté : un do 4 dans Surge XT avec un Arturia MicroLab, rien n'arrivant plus du clavier). Les notes en attente d'un plugin étaient triées par (position, appui) : à la même position, le relâchement passait avant l'appui. Une touche du clavier arrive au début du bloc ; frappée brièvement (appui et relâchement dans le même bloc, ou la même image de l'interface), elle était relâchée avant d'être enfoncée. Le tri garde maintenant l'ordre d'arrivée à une même position, sans allouer | `foniq-core/src/note_output.rs` (`sort_by_frame`), hôtes CLAP et VST3 (le pont passe par eux) |
| Au-delà de deux canaux, Tape et Exciter laissaient les canaux suivants sans leur latence : ils sortaient en avance sur les deux premiers | `tape.rs`, `exciter.rs` |

Ajout demandé : bouton Panic dans la barre de contrôle (avant le vumètre de
sortie), raccourci Ctrl+Alt+P réglable, comme le Reset MIDI de Cubase :
chaque instrument relâche ses 128 touches (plugins compris, la note bloquée
aussi), les répétitions de notes s'arrêtent, les touches tenues des claviers
sont oubliées ; la lecture continue.

Limites levées : Analog Drums suit la molette de pitch et le vibrato ; Tape,
Exciter et Microshift traitent quatre paires de canaux ; les actions d'une
case de clip disent ce qu'elles font dans l'aide au survol.

### 02/12/2026 : navigateur, volume des nouvelles pistes, multi-core

| Effet corrigé | Où |
|---|---|
| Pré-écoute « phasée » : en WARP (mode par défaut), tout son de 1,2 à 64 s passait pour une boucle (une longueur colle toujours à 1 à 16 mesures) et était étiré par le vocodeur de phase, one-shots, phrases et nappes compris. Sans tempo dans le nom, un son n'est une boucle que si le tempo détecté (ou sa moitié, son double) colle à sa longueur à 5 % près ; sinon il est joué brut, en pré-écoute comme à l'import | `warp.rs` (`analyse_loop_tempo_frames`) |

Ajouts demandés : Library > Plugins se replie par son chevron (son libellé
ouvre toujours la catégorie) ; Réglages > Project > New track volume (−48 à
+6 dB) règle le fader d'une piste ajoutée ou créée par un import, pas des
bounces, stems ni conversions ; une piste observée (spectre, analyseur d'effet,
capture, stem hors ligne) est calculée avec les autres sur plusieurs cœurs, ses
lectures refaites après coup sur le thread audio. Un test compare, échantillon
par échantillon, ce que lisent spectre, analyseurs, stem et sortie avec et sans
ce calcul à part.

### 02/12/2026 : calcul des pistes sur plusieurs cœurs

Ajout demandé : les pistes qui ne dépendent d'aucune autre (clips ou
instrument, effets, fader) sont calculées en même temps sur plusieurs cœurs ;
groupes, retours et master suivent. Réglages > Audio > Multi-core processing
(activé par défaut) ; les exports utilisent toujours tous les cœurs. Mesuré
sur 16 pistes avec synthé et trois effets : 3,1 s de calcul pour 10 s
d'audio sur un cœur, 1,6 s avec 3 threads de plus, 0,82 s avec 15 (×3,8).
Un test compare un projet rendu avec et sans threads, échantillon par
échantillon (identique sur 50 passages).

### 02/12/2026 : modèle ONNX exécuté par foniq-stem-worker

Ajout demandé : `foniq-stem-worker`, exécutable à part livré dans tous les
paquets, exécute le modèle choisi dans Réglages > Stems (ONNX Runtime) ;
Separate Stems l'utilise et revient à la séparation intégrée si le worker
manque ou échoue, en le disant. Détail dans `SEPARATEUR_STEMS.md`.

### 02/12/2026 : préparation d'un modèle ONNX pour les stems

| Effet corrigé | Où |
|---|---|
| Réglages > Updates disait que rien n'est téléchargé, ce qui n'est plus vrai depuis « Install » | `app/views_settings_updates.rs` |

Ajout demandé : Réglages > Stems pour choisir un modèle ONNX, lu et vérifié
sans être exécuté ; la séparation intégrée reste utilisée. Essais REPET-SIM
et filtre de Kalman écartés après mesure (`SEPARATEUR_STEMS.md`).

### 02/12/2026 : hauteur de la voix pour les stems

| Effet corrigé | Où |
|---|---|
| Banc d'essai des stems : la voix de la chanson d'essai n'en était pas une (vibrato sans phase intégrée) ; les chiffres de Vocals donnés avant étaient faussés. Corrigée, et un clavier au centre ajouté ; tout remesuré | `foniq-dsp/src/stems.rs` (tests) |
| Les harmoniques de la basse prenaient le fondamental de la voix : un harmonique chanté leur échappe désormais | `foniq-dsp/src/stems.rs` |
| Un test fixait +1 dB sur Other pour le filtre de Wiener : avec la chanson corrigée le gain se partage entre Other (+0,65) et Vocals (+0,86) ; le test demande maintenant une moyenne +0,3 dB, aucun stem moins bon et Other +0,4 | `foniq-dsp/src/stems.rs` |

Ajout demandé : suivi de hauteur de la voix. Moyenne de 3,53 à 4,37 dB,
Vocals de 4,2 à 7,6 dB, Bass -0,1 dB. Détail dans `SEPARATEUR_STEMS.md`.

### 02/12/2026 : filtre de Wiener multicanal pour les stems

Ajout demandé : les masques d'un clip stéréo sont affinés par un filtre de
Wiener multicanal (images stéréo apprises sur tout le clip). Moyenne de
2,84 à 3,44 dB, aucun stem moins bon, Other +2,1 dB. Détail dans
`SEPARATEUR_STEMS.md`.

### 02/12/2026 : attaques des stems

| Effet corrigé | Où |
|---|---|
| Séparation en stems : les attaques de batterie manquaient dans Drums (3,4 dB trop bas sur les 10 ms qui suivent un coup, jusqu'à 9 dB), parties dans les stems tonals. Dans les trames d'un coup, l'excès sur l'estimation tonale revient à Drums | `foniq-dsp/src/stems.rs` |

Mesures et essais écartés dans `SEPARATEUR_STEMS.md`, « Transients ».

### 02/12/2026 : Mallets, réglages des instruments, stems, vérifications

| Effet corrigé | Où |
|---|---|
| Browser > Library : les dossiers de Samples montraient leur flèche à gauche de l'icône de Samples, qui n'en avait pas ; l'arbre paraissait décalé. Samples a sa flèche dans la place que chaque rangée garde | `app/views_browser_places.rs` |
| Le menu du clic droit pouvait toucher le bord de la fenêtre : il en garde 4 px | `widgets/anchored.rs` |
| « Voices » du Plucked String s'affichait `8.00` (écart 8 de la charte) | `domains/param_entry.rs` |

Ajouts demandés : instrument **Mallets** (synthèse modale, sept corps, douze
presets) ; Plucked String : Position, Brightness, Fine ; Analog Drums : Kick
Pitch, Kick Click, Snare Tone, Hat Tone, potards rangés par élément ; points à
la souris sur les courbes des trois cartes ; séparation en stems améliorée
(masque doux, médianes sur 0,4 s, harmoniques de la note de basse).
Supprimés : trois tests des anciennes fonctions de placement des menus
(`context_menu_x`, `context_menu_y`, ouverture vers le haut), remplacées par
`widgets/anchored.rs` dont les tests couvrent les mêmes cas.

### 02/12/2026 : fichiers manquants, mises à jour, stems, déplacement du Visual Mix

| Effet corrigé | Où |
|---|---|
| Installer une mise à jour avec l'installateur Windows fermait FONIQ sans demander d'enregistrer : l'installation attend un projet enregistré | `app/update_services.rs` |
| Clic droit dans Arrange (ajout de piste) : le menu s'ouvrait loin du pointeur. Sa place venait d'une taille de fenêtre gardée dans l'état, que rien ne remet à jour quand l'échelle de l'interface change, et la moitié basse de la fenêtre ouvrait toujours vers le haut. Les menus contextuels et celui des appareils se placent désormais d'après leur vraie taille : sous le pointeur, au-dessus s'il manque la place, dans la fenêtre sinon. Cause probable, non reproduite à l'écran | `widgets/anchored.rs`, `app/views_overlays.rs` |
| Après File > New Project, la liste Missing Files du projet précédent restait dans le menu File et la fenêtre | `app/update_project.rs` |

Ajouts demandés : fenêtre Missing Files ; installation des mises à jour depuis
l'avis ; séparation d'un clip audio en Drums, Bass, Vocals et Other ;
déplacement du Visual Mix à l'appui de la molette, raccourci « Move the Visual
Mix view (mouse) » modifiable.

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

Ménage : les anciens dossiers de crates et les anciennes démos, icônes et
fichiers d'empaquetage, non suivis par git, sont supprimés (chacun existait dans
l'historique). Restaient alors la lecture des anciens projets, la reprise des
anciens réglages et le retrait d'une ancienne installation (retirés le
05/12/2026).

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
| Clavier d'ordinateur comme clavier MIDI | `domains/computer_keyboard.rs` |
| Choix entre remplacement et overdub ; la prise se dessine pendant l'enregistrement | `domains/midi_recording.rs`, `app/views_arrangement.rs` |
| Décalage d'enregistrement réglable ; piste MIDI armée enregistrée dans le projet | `ui_settings.rs`, `foniq-project` |

Restaient alors sous l'ancien nom : la lecture des anciens projets et de leur
dossier de réglages, le remplacement des anciennes installations, l'historique
et la mention de la vidéo (retirés le 05/12/2026).

La CI de `d5bbb836` a réussi les tests sous Linux, Windows et macOS (une tâche
de vérification macOS annulée faute d'exécuteur).

### 30/11/2026 : ouverture de projet, kits, intégration continue et distribution

| Effet corrigé | Où |
|---|---|
| Une modification faite pendant le chargement d'un projet était remplacée : la question est reposée ; un chargement quitté pour un nouveau projet est abandonné | `app/update_project.rs`, `may_take_loaded_project` |
| La carte de la batterie prenait le nom d'un kit avant son enregistrement, même refusé ou en échec | `app/drum_kits.rs`, `finish_drum_kit_save` |
| Un plantage sur l'exécuteur Windows ne laissait rien à lire : une trace et les programmes de test sont joints | `.github/workflows/ci.yml` |
| Le README annonçait un seul port MIDI et omettait des instruments et des effets | `README.md` |
| Le site nommait `assets/demo.foniq` et présentait la vidéo comme celle de FONIQ | `site/index.html` |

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
| Les projets s'enregistrent en `.fon` ; `.vzp`, les projets de l'ancien nom et `.json` s'ouvraient alors, et un `.vzp` ouvert se réenregistre sous son nom. Démos en `demo.fon` et `demo-dnb.fon` | `foniq-project/src/extension.rs`, `assets/` |
| Crates, dossiers, paquet racine, variables d'environnement, noms internes et documentation passent de l'ancien nom à `foniq` ; les réglages et thèmes sont copiés une fois vers le dossier `foniq` | `crates/foniq-*`, `app_folder.rs` |

Restaient alors sous l'ancien nom (retirés le 05/12/2026) : la lecture des
anciens projets, le remplacement de l'ancien paquet Debian, le retrait des
anciens fichiers par l'installateur Windows. Les extensions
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
| Sous Windows, un VST3 livré en un seul fichier `.vst3` n'était ni trouvé ni chargeable (test avec le plugin d'essai du dépôt) | `foniq-plugin-host/src/scanner.rs`, `vst3_host/scanner.rs` |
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
| Avertissements de compilation : champ `repository` inutilisé, import et `mut` inutiles sous Windows, dépendances Unix déclarées pour tous les systèmes, durée de vie dans la copie de `cpal` | `Cargo.toml`, `foniq-plugin-host`, `third_party/cpal-alsa` |
| Sous macOS, deux tests du zoom à la molette tenaient Ctrl alors que le raccourci y est Cmd : l'application était correcte, les tests tiennent maintenant le modificateur du système | `minimap_tests.rs`, `wheel_zoom_view_tests.rs` |

Testée sous Windows (3955 réussis, 4 ignorés) ; pas encore vue verte sur GitHub.

### 29/11/2026 : instruments, effets et captures du site

| Effet | Où |
|---|---|
| Le site ne présentait ni les instruments ni les effets intégrés : nouvelle section avec les sept instruments, six cartes d'effets et la liste des 28 | `site/index.html` |
| Les captures dataient d'une ancienne version : toutes refaites sur la 0.8.1 à partir de la démo Drum and Bass, image de partage comprise, avec leurs légendes | `site/images/` |
| Le texte « … is in alpha » (ancien nom) annonçait un seul port MIDI et aucun mapping | `site/index.html` |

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
| La sauvegarde automatique réécrivait les démos livrées : elles s'ouvrent comme de nouveaux projets | `foniq-project`, `project_io.rs` |
| Débit MP3 au choix, titre et artiste en MP3 et FLAC, accents compris ; FLAC ne propose plus le flottant | `export_encode.rs`, `export_tags.rs` |
| Crête vraie et plage de loudness (LRA) ; réglage « Restart loudness on play » | `loudness.rs`, `true_peak.rs` |
| Maximizer : Density écoute 5 ms à l'avance ; les canaux au-delà de deux sortaient sans retard ni limite | `maximizer.rs` |
| Repos VST3 : pas pour un générateur ni un éditeur ouvert ; instruments au repos à l'arrêt sans note tenue ; dithering coupé à l'arrêt | `vst3_host/`, `bitcrush.rs` |
| Pont : option d'un tampon de plus, compensé | `bridge/pipeline.rs` |

### 29/11/2026 : derniers repos, hauteur des appareils et intégration continue

| Effet | Où |
|---|---|
| Filter, Microshift, Pitch Shifter, Bitcrush et Duck calculaient le silence : ils se reposent, oscillateurs, grains et horloges restant à l'heure | `foniq-dsp`, `quiet.rs` |
| Les effets VST3 calculaient le silence : ils se reposent | `vst3_host/sleep.rs` |
| Le souffle de l'Echo gardait la chaîne du master éveillée à l'arrêt | `echo.rs` |
| La position des têtes de Microshift dérivait avec la durée (précision simple) | `microshift.rs` |
| À 320 px, les graphes de Wavetable étaient déformés : le panneau des appareils passe à 440 px, moins quand la fenêtre est basse | `shell_layout.rs` |
| Intégration continue : Clippy 1.100 refusait `chunks_exact` à taille constante | `foniq-dsp`, `foniq-engine`, interface, exports |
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
| Les deux compilations macOS échouaient : trois erreurs dans la fenêtre du pont (fonction AppKit non activée, trait non importé) | `bridge/helper.rs`, `foniq-plugin-host/Cargo.toml` |
| Un échec macOS empêchait la mise à jour du site : il se publie si les téléchargements Linux et Windows existent, vérifiés un à un, aussi depuis `dev` | `.github/workflows/pages.yml` |
| L'identifiant macOS change (aucune image publiée ne portait l'ancien ici ; aujourd'hui `io.github.ant25fr.foniq`) | `Info.plist` |
| La reprise ignorait les courbes d'une section ou d'un clip en file ou tout juste envoyé | `app/automation_takeover.rs` |
| Les coupures n'étaient comptées qu'avec une taille de tampon choisie, par une estimation : chaque coupure signalée par ALSA est comptée | `third_party/cpal-alsa`, `ALSA_OUTPUT_UNDERRUNS` |
| Une coupure signalée par `poll` pouvait être prise pour une panne de la sortie : le flux est relancé | `third_party/cpal-alsa` |
| La sortie retenait toujours deux tampons : « Output periods » (1 à 3) se règle dans les réglages audio | `stream_config.rs`, `views_settings_audio.rs` |
| Réverbération, delay, écho, Phaser, Chorus, Flanger et Auto Pan se reposent après un silence | `foniq-dsp`, `quiet.rs` |
| La démo Drum and Bass réenregistrée est revenue à sa version d'origine | `assets/demo-dnb.foniq` |

### 29/11/2026 : liens, molette, surveillance des dossiers et éditeurs

| Effet | Où |
|---|---|
| README, site, installateur Windows, `Cargo.toml` et hôte CLAP renvoyaient au dépôt d'origine : ils pointent vers `ant25fr/Foniq`, dont la v0.8.0 est publiée (liens vérifiés) | `README.md`, `site/index.html`, `foniq.iss`, `host_impl.rs` |
| Quand le système n'a plus d'instance inotify à donner, les dossiers du navigateur n'étaient plus surveillés et le test associé échouait : ils sont alors relus toutes les 10 s | `app/local_watcher.rs`, `open_watcher` |
| La molette vers le bas reculait dans le morceau (règle, aperçu, Maj sur les voies, éditeur de clip audio) : elle avance, comme dans Live | `widgets/timeline/`, `group_lane.rs`, `audio_clip_detail.rs` |
| L'éditeur isolé d'Odin2 restait en partie noir jusqu'au survol : les fenêtres de l'éditeur sont invitées à se redessiner 0,25 s, 1 s et 3 s après l'ouverture ou un redimensionnement | `foniq-plugin-host/src/repaint.rs` |
| Hors isolation, ouvrir un éditeur pouvait arrêter l'application ou le laisser vide : la fenêtre n'existait pas encore pour le plugin quand il s'y attachait (erreur X `BadWindow`) | `plugin_window/x11.rs` |
| Par précaution, les erreurs X venues ensuite d'un éditeur hébergé ne sont plus prises par la fenêtre de l'application pour les siennes | `plugin_window/x_errors.rs` |

Vérifié sur un affichage imbriqué (Xephyr et Metacity) avec Odin2 CLAP et VST3,
pas sur le bureau réel.

### 29/11/2026 : repos des effets à mémoire courte

| Effet | Où |
|---|---|
| Saturator calculait le silence : il se repose après une seconde sans rien entendre ni rendre | `foniq-dsp/src/saturator.rs`, `quiet.rs` |
| Limiteur et Maximizer de même, après 1 s plus seize fois leur relâchement (au moins 10,6 s) | `limiter.rs`, `maximizer.rs` |
| Compresseur de même, après 1 s plus seize fois son relâchement le plus lent (au moins 4 s), tant que sa chaîne latérale est muette elle aussi | `compressor.rs` |
| Spyglass de même, après 8 s et ses mesures au plancher | `spyglass.rs` |
| L'EQ ne se reposait que sur un silence parfait : tout niveau sous -180 dB compte comme silence, les filtres en amont n'atteignant pas toujours zéro | `eq.rs`, `Quiet::silence` |

### 29/11/2026 : calcul au repos

| Effet | Où |
|---|---|
| L'EQ calculait le silence : une fois l'entrée muette, les réglages posés et les filtres éteints (240 dB sous le niveau maximal), il ne calcule plus rien et reprend au premier son | `foniq-dsp/src/eq.rs`, `at_rest` |
| Les synthés soustractif, wavetable et FM calculaient chaque échantillon sans aucune voix : ils gardent seulement leur LFO à l'heure | `synth.rs`, `wavetable.rs`, `fm.rs`, `rest` |

### 29/11/2026 : coût de l'EQ

| Effet | Où |
|---|---|
| L'EQ de console calculait ses deux canaux l'un après l'autre : ils sont filtrés ensemble, pour environ 30 % de coût en moins (0,91 % à 0,63 % d'un cœur), avec une sortie identique au bit près | `foniq-dsp/src/eq.rs`, `eq_response.rs`, `process_frame` |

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
| Spyglass ne mesurait pas la bande de 20 kHz à 44,1 kHz | `foniq-dsp/src/spyglass.rs`, `HIGHEST_CENTRE` |
| La démo Drum and Bass réenregistrée avec une piste vide est régénérée | `assets/demo-dnb.foniq` |

### 28/11/2026 : témoins d'écrêtage

| Effet | Où |
|---|---|
| Seul le mixeur signalait un écrêtage, d'un trait de 2 px confondu avec sa dernière diode : le témoin a sa place au-dessus de l'échelle, et les en-têtes de piste et de groupe (entrée comprise), la sortie de la barre de contrôle et les vumètres des appareils en ont un aussi | `widgets/console.rs`, `vu_meter.rs`, `level_meter.rs`, `track_header.rs` |

### 28/11/2026 : export, Clippy et démo

| Effet | Où |
|---|---|
| L'export, les stems, le freeze et le bounce rejouaient une courbe reprise à la main : ils rendent le réglage manuel, comme la lecture, jusqu'à la réactivation de la courbe | `app/bounce.rs`, `offline_render_request` |
| La tâche Clippy de l'intégration continue échouait : les 36 avertissements distincts sont corrigés et ses deux commandes passent en local (clippy 0.1.93). Au passage, `wheel_action_for`, inutilisée, est retirée ; ses tests portent sur `WheelZoom` | `.github/workflows/ci.yml` (inchangé), tout le workspace |
| La piste Drums du projet de démonstration était muette : elle utilise Analog Drums, qui synthétise son kit sans fichier ; un test vérifie que chaque piste de la démo s'entend | `assets/demo.foniq`, `examples/make_demo.rs`, `app/demo_project_tests.rs` |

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
| Chaque plugin isolé en retard attendait un bloc entier, l'un après l'autre : ils se partagent le temps restant du rappel | `foniq-core/src/audio_deadline.rs`, `remote_instance.rs` |
| En version de développement, l'hébergement des plugins n'était pas optimisé | `Cargo.toml` |

### 27/11/2026 : limites levées

| Effet | Où |
|---|---|
| Les exports MIDI et DAWproject écrivent les répétitions de note | `foniq-core/src/midi.rs`, `dawproject.rs` |
| Les exports WAV et FLAC en 16 et 24 bits sont désormais ditherisés ; le silence reste muet | `export_encode.rs` |
| Un MP3 exporté porte son titre | `export_encode.rs` |
| La mesure LUFS repart à l'ouverture d'un projet ou à sa création | `app/project_io.rs` |
| La molette de hauteur agit sur le Drum Rack | `foniq-instruments/src/drum_rack.rs` |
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
leur demande : `realtime_allocations.rs` dans `foniq-dsp` et `foniq-instruments`.
Les plugins n'y sont pas.

| Effet | Où |
|---|---|
| Plucked String allouait la ligne à retard d'une corde à sa première note, et la libérait puis réallouait après chaque réinitialisation, sur le thread audio : les lignes sont allouées avec l'instrument et seulement effacées | `foniq-instruments/src/plucked.rs` |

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

Vérifié avec la galerie des cartes (`cargo run -p foniq-ui --example <appareil>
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
| Les messages d'erreur du pont étaient jetés : ils sont recopiés sur la sortie d'erreur de l'application, préfixés `foniq-plugin-bridge:` (non essayé sous Windows) | `bridge/child.rs` |

### 27/11/2026 : deuxième série de cinq points

| Effet | Où |
|---|---|
| Après le retrait d'une chaîne de rack, l'automation (Arrange, sections, lanceur), la modulation et le mapping MIDI des chaînes suivantes les suivent ; ceux de la chaîne retirée disparaissent | `app/rack_chains.rs` |
| Un potard de fondu laissé à sa valeur ne crée plus d'étape d'annulation vide | `domains/arrangement/messages.rs` |
| Un fondu saisi en secondes passe par la même édition que la poignée (fondus enchaînés compris) ; ressaisir la valeur affichée ne casse plus le lien | `domains/arrangement/audio_clip_inspector.rs` |
| Pendant un enregistrement en boucle, la forme d'onde d'Arrange montre la passe en cours, dans la boucle | `domains/audio_recording.rs` |
| La règle des minutes et secondes suit l'automation du tempo | `widgets/timeline/time_ruler.rs`, `foniq-core/src/tempo.rs` |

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
| Un paramètre mappé sur une macro à zéro affichait la valeur de la macro mais le moteur jouait l'ancienne | `foniq-dsp/src/rack.rs` |
| La carte du rack construisait un effet à chaque image pour lire ses paramètres | `domains/rack.rs`, `descriptors` |
| Un rack d'un fichier abîmé pouvait dépasser les limites de la carte | `app/project_io.rs`, `loaded_rack` |
| Ouvrir un menu, un dialogue ou glisser un échantillon changeait la racine de la vue : la chaîne d'appareils (et les autres zones défilantes) revenait à gauche | `app/views_shell.rs` |

### 26/11/2026 : plugins isolés sous Linux

Vérifiés en pilotant `foniq-plugin-bridge` avec Surge XT, Vital, ZL Splitter, Synth
MultiBand 3 et VIBE FM VST.

| Effet | Où |
|---|---|
| Éditeurs VST3 vides : le pont ne servait pas leur boucle d'événements | `bridge/helper.rs` |
| Fenêtre vide à la réouverture d'un éditeur | `bridge/helper.rs` |
| La taille provisoire de la fenêtre était renvoyée à l'éditeur, qui changeait de taille | `bridge/helper.rs` |
| Un désabonnement ou un redimensionnement demandé pendant un rappel VST3 était perdu | `vst3_host/runloop.rs` |
| Éditeurs GTK (XEmbed) noirs, avec ou sans isolation | `xembed.rs` |
| Redimensionnement demandé par un plugin CLAP ignoré dans le pont | `bridge/helper.rs` |
| Le pont n'était pas livré dans les paquets : les plugins s'y chargeaient sans isolation | `Cargo.toml` (deb), `release.yml`, `foniq.iss` |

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
| L'export DAWproject perdait l'imbrication des groupes | `foniq-project/src/dawproject.rs` |

Écarts avec Live corrigés ensuite : glisser-déposer des en-têtes dans les groupes,
repli dans Mix, attente de latence des pistes monitorées dans un groupe partagé, freeze
sur la piste elle-même, arpégiateur calé sur la grille, gamme enregistrée par clip et
appliquée au déplacement des notes, tranche d'un groupe placée avant ses pistes dans Mix.

### Export des scènes Perform en DAWproject (08/12/2026)

| Effet | Où |
|---|---|
| Le contenu du lanceur n'était pas exporté : chaque scène (nom, couleur, tempo, signature) et le clip de chaque emplacement sont écrits dans `<Scenes>` et relus à l'import | `foniq-project/src/dawproject.rs` |
| Trouvé par un test : les lignes vides étaient comprimées à la relecture, un clip de la ligne 3 revenait à la ligne 2 ; les lignes vides sont écrites | `dawproject.rs` |
| Export MIDI des scènes : chaque ligne du lanceur est écrite à la suite, arrondie à des mesures entières de sa signature, avec un repère au nom de la scène | `app/scene_midi.rs`, `midi_file::write_marked` |

### Enveloppe de gain de clip et Parametric EQ (08/12/2026)

| Effet | Où |
|---|---|
| Un clip audio porte une enveloppe de gain (points en fraction de sa longueur, courbe par segment) : jouée par le moteur avec les fondus, gardée dans le projet, envoyée avec le clip et par `SetClipGainEnvelope` ; l'ancienne est rendue au thread principal | `foniq-core/src/track/gain_envelope.rs`, `playback_source.rs`, `engine_drain_commands.rs` |
| L'enveloppe suit les coupes, les rognages et les changements de longueur du clip, et reste après un quantize audio | `fragment_geometry.rs`, `ui_types.rs`, `media_ops.rs` |
| L'enveloppe est exportée en DAWproject (commentaire du clip qui porte le fichier) et relue. Limite : un clip fusionné, gelé ou capturé en Perform repart sans enveloppe | `dawproject.rs`, `audio_join.rs`, `track_freeze.rs`, `perform/capture.rs` |
| L'enveloppe s'édite sur la forme d'onde de l'éditeur de clip audio (Alt+clic par défaut, réassignable dans Réglages → Raccourcis, « Add or remove a gain envelope point », ajoute ou retire un point ; glisser déplace ou courbe) ; le clip d'Arrange n'en montre que la ligne. Limite : pas d'édition ni de dessin pour un clip qui boucle ou qui vient d'une section ou du lanceur | `widgets/audio_clip_envelope.rs`, `widgets/timeline/envelope_edit.rs` |
| Carte du Parametric EQ refaite sur le modèle d'un EQ à courbe : grand tracé avec spectre rempli à l'accent, courbe de somme, une courbe pâle et un nœud numéroté par bande, tableau par bande (type, pente, fréquence, gain, Q), vumètres In/Out, Pre/Post et gel du spectre ; une seule couleur (l'accent). L'analyseur et les vumètres de l'EQ écoutent maintenant le Parametric EQ. Non regardé à l'écran, tests non relancés après ce changement | `app/eq_devices.rs`, `widgets/parametric_eq_device.rs` |
| Un EQ et un Parametric EQ sur la même piste se disputaient l'unique analyseur : le spectre n'apparaissait que sur l'un. L'écoute du moteur (`EffectSpectrumTap`) a maintenant deux auditeurs, chacun avec son anneau (`SetSecondEffectSpectrumTap`) ; l'interface a un `Analyser` pour les EQ et un pour les Parametric EQ. Chaque carte montre donc le spectre de son propre appareil : celui du second est celui du son déjà égalisé par le premier si on choisit Post/Pre en conséquence. Limite : deux EQ du même type sur une piste se partagent encore l'analyseur (le dernier touché). Tests : `two_listeners_on_one_track_each_get_their_own_effect`, `an_eq_and_a_parametric_eq_on_one_track_each_have_their_own_analyser` | `foniq-engine/src/effect_spectrum.rs`, `app/eq_devices.rs` |
| Multiband Dynamics : trois teintes d'EQ pour trois bandes, contraire à la charte ; une seule couleur (l'accent de l'appareil), plus pâle vers l'aigu | `widgets/multiband_dynamics_display.rs`, `widgets/multiband_spectrum_display.rs` |
| Parametric EQ de 24 bandes (cloche, plateaux, coupe-bas, coupe-haut, notch ; stéréo, gauche, droite, mid, side ; fixe ou dynamique) | `foniq-dsp/src/parametric_eq.rs`, `widgets/parametric_eq_device.rs` |
| Presets du Parametric EQ : 10 (Init, Vocal Clean, Kick Punch, Tight Bass, Wide Sides, Mud Tamer, De-Harsh, Hum Notch, Linear Air, Telephone), sélecteur dans la carte ; les tests généraux des presets les couvrent | `domains/device_presets.rs` |
| Bandes spectrales (phase linéaire) : chaque bande a un interrupteur Spectral ; elles passent dans un étage FFT de 2048 échantillons (latence 2048, soit 42,7 ms à 48 kHz) que l'effet annonce lui-même et que la compensation de latence aligne ; l'étage naît et meurt avec la première et la dernière bande Spectral (pause brève du moteur, comme un plugin qui change de latence). Tests : retard exact, ton réduit sans déphasage, côtés retirés, canaux supplémentaires alignés, demande puis annonce de la latence | `foniq-dsp/src/parametric_eq_spectral.rs`, `parametric_eq.rs` |
| Limite : une bande Spectral n'est pas dynamique ; la résolution est de 23 Hz par case à 48 kHz, donc un notch très fin sous 100 Hz est élargi ; passer une bande en Spectral coupe le son un instant (reconfiguration) ; pas essayé à l'oreille ni dans la vraie chaîne du moteur (le chemin de reconfiguration est celui des plugins, testé avec une sonde) | `parametric_eq_spectral.rs` |
| Limite : une bande dynamique suit le niveau de sa propre bande avec un genou fixe de 12 dB | `parametric_eq.rs` |
| Limite : les bandes changent de coefficients d'un coup, un réglage brusque d'une bande très marquée peut faire un petit claquement | `parametric_eq.rs` |
| Options de lancement des clips (quantification, mode, action suivante) écrites dans le commentaire du clip en DAWproject et relues | `dawproject.rs` |
| Le menu du clic droit d'Arrange (Add Audio Track, Add MIDI Track) s'ouvrait loin du pointeur : trop haut pour tenir sous lui, il s'ouvrait tout entier au-dessus, ses premières lignes à une hauteur de menu du clic. Il glisse maintenant vers le haut du seul dépassement (`anchored_sliding`) ; non regardé à l'écran | `widgets/anchored.rs`, `app/views_overlays.rs` ; skill `menus-contextuels` |
| Le même menu s'éloignait encore du pointeur quand on descendait avec la molette : les clics droits des pistes et de l'éditeur de clip audio utilisaient `bounds.y + pos.y`, position dans le contenu défilant, et non celle de la fenêtre. Ils demandent maintenant `AT_POINTER`. Test `a_right_click_in_a_scrolled_lane_asks_for_the_menu_at_the_pointer` ; non regardé à l'écran | `widgets/timeline/clips.rs`, `widgets/audio_clip_detail.rs` |

- 16/12/2026 : plus aucun `panic!`/`unreachable!`/`todo!`/`unimplemented!` hors tests (28 remplacés : insertion de clips du moteur, DSP, synthé, routage des messages de l'interface), verrouillés par clippy en `deny`. Les `assert!` d'exécution du moteur (insertion de clips, sources de lecture, file de retrait) sont devenus des `debug_assert!`.

- 16/12/2026 : les ~320 blocs `unsafe` hors tests (hôtes VST3/CLAP, fenêtres Win32, anneaux du moteur, `main.rs`) portent un commentaire `// SAFETY:` ; verrouillé par `clippy::undocumented_unsafe_blocks` en `deny`. Les commentaires des appels de vtable sont génériques par famille (objet COM vivant, fil propriétaire, slot de l'ABI) : un audit au cas par cas reste à faire pour les plus délicats.

- 16/12/2026, audit des `unsafe` à risque (aucun défaut de mémoire trouvé) :
  - Les 60 indices de vtable VST3 lus par `transmute(*vtbl.add(N))` sont vérifiés contre les liaisons `vst3` par `vst3_host/vtable_slots_tests.rs` (`offset_of!`), ainsi que les structures écrites à la main (`ProcessData`, `ProcessSetup`, `AudioBusBuffers`, `PClassInfo`, vtables hôte de `IParameterChanges`, `IParamValueQueue`, `IEventList`) : tous concordent.
  - `static mut BRIDGE_HWND` (helper Windows) remplacé par un `AtomicPtr` : plus de `static mut`.
  - Les anneaux SPSC de `audio_input.rs` ne tiennent leurs rôles (un producteur, un consommateur) que par convention : les rôles de chaque anneau sont maintenant listés dans le commentaire `SAFETY`, vérifiés contre les appelants (entrée, sortie, UI).
  - `host_data` / `clap_host` de CLAP sont perdus volontairement (`Box::leak`) et jamais libérés : toujours valides, au prix d'une petite fuite par plugin chargé. Les commentaires disaient « libéré avec l'instance » : corrigés.
  - Reste ouvert : `plugin_state_ptrs` et `plugin_gui_raw_ptrs` (interface) gardent des pointeurs bruts de plugins ; aucun chemin ne les laisse périmés (suppression à chaque retrait d'appareil, de piste, rechargement), mais rien ne le garantit par le type. Parade posée le 16/12/2026 : `PluginLife` (drapeau `Arc<AtomicBool>`, `foniq-plugin-host/src/life.rs`) est mis à faux en tête du `Drop` de `ClapPluginInstance` et `Vst3PluginInstance` ; `PluginStatePtr`, `PluginRawPtr` et `PluginGuiHandle` le portent et refusent d'appeler un plugin disparu (état `None`, GUI sans effet, pas de `release` dans le `Drop`). Exact tant que l'instance est libérée sur le fil UI (cas des instances retirées) ; ne couvre pas un `Drop` simultané sur un autre fil. `ChainBlock` : disjonction des canaux prouvée le 16/12/2026 par `PreparedRouting::check_chain_disjointness` (`routing_disjoint.rs`, appelée à la préparation du routage, qui refuse un routage fautif) : chaque nœud dans une seule chaîne, chaque arête dans un seul `incoming`, aucune arête bouclée, une piste par canal, tables aux bonnes tailles ; 7 tests dont 6 de routages corrompus. `render_pool` : remise des tâches prouvée le 16/12/2026 (quatre faits dans l'en-tête de `render_pool.rs` : tâche prise une fois par CAS sur le mot entier, visibilité Release/Acquire, aucune lecture après la fin du tour, l'appelant ne dépend jamais d'un worker) ; durcissement : au-delà de 2^32 tâches le tour s'exécute en séquence ; test ajouté (écritures non atomiques par emplacement, relues entre les tours). Un panic hors de la tâche (ex. charge utile dont le `drop` panique) ne bloque plus l'appelant : la tâche prise est comptée par une garde (`Counted`) même en déroulement, le worker survit (`catch_unwind`) et l'appelant attend sans abandonner, sans délai volontairement (étude du 16/12/2026 : rendre la tâche propriétaire par `Arc` ne suffirait pas, un worker bloqué écrit encore dans les tables du routage et les pistes ; l'abandon exigerait une mise en quarantaine des canaux, la fuite volontaire du routage et des pistes, un suivi par tâche et un pool amoindri, pour un gain partiel puisque l'appelant et le rendu séquentiel exécutent les mêmes plugins ; non retenu ; vérification du pont de plugins le 16/12/2026 : le fil audio attend au plus ce qui reste du bloc (≥ 300 µs, ≤ 1 bloc), un bloc sorti plus de 5 s fait abandonner le processus, et toute requête de contrôle a un délai (10 s, 30 s, 60 s ouverture d'éditeur) ; faille trouvée et corrigée : l'écriture du cadre dans le tube du processus figé n'avait pas de délai (un état > capacité du tube bloquait l'appelant sans fin, test `a_large_request_to_a_hung_child_still_times_out`), elle passe maintenant par un fil écrivain dédié ; corrigé aussi le 16/12/2026 : la sauvegarde (manuelle, automatique, « enregistrer sous ») lit d'abord les états des plugins sandboxés en tâche de fond, tous en parallèle (`capture_remote_states`), puis reprend ; `capture_device_state` ne demande plus rien au pont et lit `remote_plugin_states` ; annuler/rétablir et le rendu hors ligne lisent le dernier état connu, rafraîchi en tâche de fond toutes les 15 s (`refresh_remote_states_in_background`, à part de la lecture d'une sauvegarde) : des réglages faits dans les 15 dernières secondes peuvent manquer à un rétablissement après suppression de ce plugin) (un worker lent tient encore la tâche, qui vit sur la pile de l'appelant : abandonner serait un usage après libération).
