# Revue des `unwrap()` et découpe des gros fichiers

Fichier de suivi ouvert le 15/12/2026. Il se met à jour à chaque session qui
avance l'un des deux chantiers ; rien ici n'est écrit à la main sans mesure.

## 1. Les chiffres, mesurés

Les 1 292 `unwrap()` et les 56 fichiers annoncés au départ ne se retrouvent
qu'en partie.

| Mesure | Valeur du 15/12/2026 |
|---|---|
| `unwrap()` dans tout le dépôt, tests compris | 5 127 (presque tous dans des tests) |
| `unwrap()` dans le code de production (hors `#[cfg(test)]`, hors fichiers de tests, d'exemples et de bancs d'essai) | **57 au départ, 0 à la fin de la session** |
| `expect(` dans le code de production | **84 au départ, 49 après la revue du moteur, du chargement de projet, des plugins et de l'interface (15/12/2026) ; les 49 restants sont gardés avec leur raison (§ 4.5)** |
| Fichiers de plus de 1 000 lignes, tests compris | 56 au départ, 58 après le découpage (deux fichiers de plus de 1 000 lignes au lieu d'un) |
| Dont code de production (hors tests) | 45 au départ |

Le chiffre de 1 292 vient donc d'un autre comptage (sans doute des tests de
modules, ou d'un autre motif) : **le vrai reste à faire est de 84 `expect(`**,
pas de 1 292 `unwrap()`.

Mesurer à nouveau :

```powershell
python scripts/compter_unwrap.py             # unwrap() de production
$env:MOTIF = "expect"; python scripts/compter_unwrap.py   # expect( de production
```

Le script ignore les blocs `#[cfg(test)]`, les fichiers `*_tests.rs`, `tests/`,
`*_test_support.rs`, `examples/`, `benches/`, `bin/` et les modules déclarés
uniquement sous `#[cfg(test)]`.

## 2. Règle de revue

Un `unwrap()` ou un `expect(` de production se remplace par :
- `let ... else { return / continue }` quand l'absence est possible ;
- `?` avec un message quand la fonction renvoie un `Result` ;
- un pointeur de fonction de plugin (CLAP) lu avec `if let Some(f) = ...` : une
  extension incomplète ne doit jamais faire tomber l'hôte (voir `CLAUDE.md`,
  « Never crash, never freeze ») ;
- à défaut seulement, un `expect("raison")` dont le message dit l'invariant,
  et une ligne ici qui explique pourquoi il tient.

## 3. `unwrap()` : revue terminée le 15/12/2026

57 occurrences, toutes remplacées :

| Fichiers | Nombre | Traitement |
|---|---|---|
| `foniq-plugin-host/src/clap_host/instance.rs` | 15 | pointeurs de fonction d'un plugin CLAP : une fonction absente fait échouer le chargement ou rend le plugin muet, sans panique |
| `foniq-plugin-host/src/clap_host/scanner.rs`, `audio_ports.rs`, `latency.rs`, `host_impl.rs`, `gui.rs` | 21 | idem ; le verrou `MAIN_CALLBACK_HOSTS` ne plante plus s'il est empoisonné |
| `foniq-engine/src/mixer.rs` | 6 | instrument absent : le rendu rend `false` au lieu de paniquer sur le fil audio |
| `foniq-core/src/routing.rs` | 2 | nœud absent du graphe : on passe au canal suivant |
| `foniq-core/src/warp_marker.rs` | 2 | carte vide : retour anticipé |
| `foniq-engine/src/routing.rs` | 1 | canal introuvable : erreur « Routing node without its channel » |
| `foniq-engine/src/engine_reconfiguration.rs` | 1 | instrument absent : la piste est sautée |
| `foniq-plugin-host/src/bridge/protocol.rs` | 1 | lecture du numéro de séquence sans conversion fallible |
| `foniq-ui` : `app/media.rs` (2), `app/update_media.rs`, `app/views_overlays.rs` (2), `app/compensation.rs`, `domains/perform/clip_record_session.rs`, `widgets/timeline/mod.rs` | 8 | cas « impossible » devenus un retour vide (`Task::none()`, élément vide, `None`) |

Pas d'essai avec un vrai plugin CLAP incomplet : aucun n'est disponible ici.
La compilation de tout le dépôt (`--all-targets`) passe.

## 4. `expect(` : revue par zone (reste en § 4.5)

### 4.1 Moteur (`foniq-engine`) : revu le 15/12/2026

36 `expect(` au départ ; 7 remplacés, 29 gardés parce qu'ils énoncent un
invariant d'un protocole temps réel, dont la violation ne se rattrape pas sans
perdre un propriétaire (voir plus bas). Le moteur compte donc 29 `expect(`.

Remplacés (7) :

| Site | Traitement |
|---|---|
| `clip_insertion.rs` (3 `checked_add(1).expect`), `playback_source.rs` (1) | `saturating_add(1)` : même valeur pour toute longueur réelle, sans panique |
| `engine_audition.rs` « outgoing slots are non-empty » | `if let Some(slot)` : tableau fixe non vide ; à défaut, la voix est lâchée |
| `engine_clip_batch.rs` « batch queue » et « batch slot » | `if let` / `let ... else { continue }` : la file est déjà testée juste avant |

Gardés (29), avec la raison :

| Fichier | Nombre | Pourquoi |
|---|---|---|
| `clip_insertion.rs`, `engine_clip_insertion.rs` | 10 | la commande porte toujours sa cible et son delta ; les `expect` valident le protocole d'insertion (le propriétaire revient au fil de l'interface par la file de retraite). Une sortie silencieuse laisserait l'insertion en attente pour toujours ou ferait libérer le propriétaire sur le fil audio |
| `retirement.rs` | 4 | la capacité de retraite est réservée avant le drainage des commandes ; sans permis, aucun événement ne peut rendre un propriétaire |
| `engine_clip_batch.rs` (3), `engine_clip_launcher.rs` (2), `engine_clip_record.rs` (5) | 10 | un `pop` ou un `take` juste après un test de présence, dont l'admission de présentation est déjà prise : sortir après l'admission la laisserait réservée. À reprendre quand l'admission saura se rendre |
| `engine_reconfiguration.rs` | 2 | la piste émettrice reste en place pendant une reconfiguration d'appareil ; sans elle, l'appareil à restituer n'a plus d'hôte |
| `engine_device_handoff.rs` | 1 | l'état est validé avant la restitution |
| `engine.rs` | 1 | graphe maître constant, construit à chaque démarrage : une erreur se verrait au premier lancement |
| `render.rs` | 1 | `render_offline` n'est appelé que par les tests ; la version de production, `render_offline_inner`, renvoie un `Result` |

À reprendre : les 10 sites d'admission (clips lanceur et enregistrement) en
rendant l'admission, puis les 10 de l'insertion en ajoutant une issue
« Rejected » que l'interface sait afficher.

### 4.2 Chargement de projet, import et flux audio : revu le 15/12/2026

8 `expect(` remplacés :

| Site | Traitement |
|---|---|
| `foniq-project/src/dawproject.rs` (lecture XML) | `ok_or(Xml("unbalanced tags"))` : un fichier DAWproject mal formé donne une erreur, jamais une panique |
| `foniq-ui/src/app/project_io.rs` (2, effets restaurés d'une piste et d'un canal) | l'effet est construit, copié, puis poussé : plus de relecture du « dernier » |
| `foniq-ui/src/app/project_export.rs` | demande d'export déjà consommée : message d'état, pas de panique |
| `foniq-audio-io/src/audio_stream.rs` (`assert!` + `expect`) | `reconfigure_candidates` sans demande renvoie une erreur |
| `foniq-audio-io/src/stream_config.rs` | pas de fréquence demandée ni par défaut : `StreamOpenError::Unsupported` |

Gardés, avec la raison :

| Fichier | Nombre | Pourquoi |
|---|---|---|
| `foniq-project/src/project_format_v1.rs` (`abort_mid_save`) | 5 | fonction de preuve qui tue volontairement le processus à mi-sauvegarde ; jamais appelée par l'application |
| `foniq-ui/src/app/convert_to_midi.rs`, `midi_file_drop.rs`, `stems.rs`, `domains/arrangement/project_tracks.rs`, `slice_to_drum_rack.rs` | 9 | « capacité vérifiée » juste avant (`add_numbered_track`) puis `find_mut` sur la piste créée ; à reprendre avec un retour anticipé par site |
| `foniq-ui/src/app/mod.rs` | 1 | démarrage : un moteur neuf a toujours son émetteur de transport |

### 4.3 Plugins (`foniq-plugin-host`) : revu le 15/12/2026

4 `expect(` remplacés :

| Site | Traitement |
|---|---|
| `scanner.rs` (tuyaux stdout et stderr du scan, 2) | tuyau absent : le processus de scan est arrêté et le scan renvoie une erreur |
| `bridge/child.rs` (tuyaux du pont, 2) | idem : `BridgeError::Spawn` |
| `bridge/protocol.rs` | `unwrap_or_default()` : une trame refusée par la sérialisation part vide et le pair l'ignore, comme toute trame illisible |

(La branche non Windows de `child.rs` n'a pas été compilée ici.)

Gardés (3) : `bridge/helper.rs` (2 démarrages de threads) et
`vst3_host/component_handler.rs` (1). Le premier est dans le processus d'aide
du pont, qui est la frontière d'isolation : s'il ne peut pas démarrer ses
threads, il doit mourir et l'hôte voit le plugin tomber, sans emporter
l'application. Le second déclare l'interface du gestionnaire COM juste
avant, sur un type qu'on vient de construire.

### 4.4 Interface (`foniq-ui`) : revu le 15/12/2026

15 `expect(` remplacés :

| Site | Traitement |
|---|---|
| `state/browser_state.rs` (2, glisser un média ou une étiquette) | `let ... else { return false }` |
| `domains/perform/loop_record.rs` (3) | session absente : retour sans effet ; le début d'enregistrement est lu une seule fois avec `filter(started)` |
| `app/audio_recording.rs`, `app/clip_record.rs`, `app/update.rs` | `let ... else` avec retour anticipé (`Ok(())`, rien, `Task::none()`) |
| `app/views_overlays.rs` (2), `app/views_transient_analysis.rs` | fenêtre sans demande en cours : élément vide au lieu d'une panique à l'affichage |
| `domains/arrangement/slice_to_drum_rack.rs` (hauteur d'un pad) | échec annoncé : « A slice does not fit the Drum Rack » |
| `domains/arrangement/project_tracks.rs`, `app/stems.rs`, `app/convert_to_midi.rs`, `app/midi_file_drop.rs` (piste qu'on vient de créer) | `if let Some(track) = find_mut(...)` |

`scripts/compter_unwrap.py` ne compte plus la méthode `MidiRecording::expect`,
qui n'est pas un `Option::expect`.

### 4.5 Ce qui reste : 49 `expect(`, tous gardés ou à traiter avec une décision

| Fichier | Nombre | Pourquoi |
|---|---|---|
| `foniq-engine` | 29 | invariants du protocole temps réel (§ 4.1) |
| `foniq-project/src/project_format_v1.rs` | 5 | fonction de preuve qui tue le processus à dessein |
| `foniq-plugin-host` (`bridge/helper.rs`, `component_handler.rs`) | 3 | frontière d'isolation du pont ; interface COM juste déclarée |
| `foniq-ui/src/app/convert_to_midi.rs`, `midi_file_drop.rs`, `stems.rs` | 3 | `add_numbered_track` après un contrôle de capacité (la piste doit exister) |
| `foniq-ui/src/app/mod.rs` | 1 | démarrage : un moteur neuf a son émetteur de transport |
| `foniq-ui/src/domains/arrangement/slice_to_drum_rack.rs` | 1 | piste créée à l'instant : y renoncer laisserait une piste vide |
| `foniq-ui/src/domains/device_presets*.rs`, `drum_kits.rs` | 3 | presets d'usine : une valeur invalide se voit au premier test, jamais en production |
| `foniq-ui/src/domains/drop_ghost.rs` | 1 | un plan « un seul clip » en contient un |
| `foniq-ui/src/dev_gallery.rs` | 1 | galerie de développement |
| `foniq-dsp/src/stems.rs` | 2 | `separate_until` avec une progression qui répond toujours oui ; quatre stems par construction |

## 5. Découpe des fichiers de plus de 1 000 lignes

Règle : un fichier se découpe par thème (données, messages, vue), jamais en
cassant une fonction ; chaque découpe se vérifie par `cargo check --all-targets`
puis par les tests de la crate. Les fichiers de presets sont des données.

| Lignes | Fichier | Nature | Statut |
|---|---|---|---|
| 289 | `crates/foniq-ui/src/dev_gallery.rs` | code | Découpé le 15/12/2026 (était 3 462 lignes) |
| 171 | `crates/foniq-engine/src/engine_tests.rs` | tests | Découpé le 15/12/2026 (était 2 881 lignes) |
| 627 | `crates/foniq-project/src/dawproject.rs` | code | Découpé le 15/12/2026 (était 2 859 lignes) |
| 18 | `crates/foniq-ui/src/app/views_overlays.rs` | code | Découpé le 15/12/2026 (était 2 366 lignes) |
| 2227 | `crates/foniq-ui/src/domains/device_presets_factory.rs` | code | Issu du découpage du 15/12/2026 ; données de presets, peu de logique |
| 2185 | `crates/foniq-ui/src/domains/device_presets.rs` | code | Découpé le 15/12/2026 (était 5 504 lignes) ; reste à scinder encore |
| 502 | `crates/foniq-ui/src/widgets/timeline/clips_tests.rs` | tests | Découpé le 15/12/2026 (était 2 084 lignes) |
| 331 | `crates/foniq-ui/src/domains/automation.rs` | code | Découpé le 15/12/2026 (était 2 046 lignes) |
| 1774 | `crates/foniq-ui/src/app/update.rs` | code | à faire |
| 973 | `crates/foniq-ui/src/app/views_devices.rs` | code | Découpé le 15/12/2026 (était 1 746 lignes) |
| 175 | `crates/foniq-engine/src/engine_clip_batch_tests.rs` | tests | Découpé le 15/12/2026 (était 1 628 lignes) |
| 996 | `crates/foniq-ui/src/state/ui_types.rs` | code | Découpé le 15/12/2026 (était 1 611 lignes) |
| 1593 | `crates/foniq-ui/src/app/views_detail.rs` | code | à faire |
| 1503 | `crates/foniq-ui/src/state/mod.rs` | code | à faire |
| 1459 | `crates/foniq-ui/src/domains/devices.rs` | code | à faire |
| 1457 | `crates/foniq-ui/src/state/browser_state.rs` | code | à faire |
| 1410 | `crates/foniq-ui/src/domains/browser_tests.rs` | test | à faire |
| 1410 | `crates/foniq-ui/src/app/views_arrangement.rs` | code | à faire |
| 1399 | `crates/foniq-ui/src/app/project_io.rs` | code | à faire |
| 1395 | `crates/foniq-engine/src/engine_command_allocation_tests.rs` | test | à faire |
| 1389 | `crates/foniq-engine/src/engine_clip_launcher_tests.rs` | test | à faire |
| 1383 | `crates/foniq-engine/src/playback_source.rs` | code | à faire |
| 1354 | `crates/foniq-ui/src/app/capture.rs` | code | à faire |
| 1336 | `crates/foniq-ui/src/domains/param_entry.rs` | code | à faire |
| 1322 | `crates/foniq-ui/src/app/mod.rs` | code | à faire |
| 1300 | `crates/foniq-ui/src/domains/piano_roll.rs` | code | à faire |
| 1300 | `crates/foniq-engine/src/render_tests.rs` | test | à faire |
| 1292 | `crates/foniq-ui/src/widgets/piano_roll/mod.rs` | code | à faire |
| 1282 | `crates/foniq-ui/src/widgets/grid_editor.rs` | code | à faire |
| 1279 | `crates/foniq-engine/src/mixer.rs` | code | à faire |
| 1265 | `crates/foniq-ui/src/domains/view.rs` | code | à faire |
| 1265 | `crates/foniq-ui/src/app/update_media.rs` | code | à faire |
| 1256 | `crates/foniq-dsp/src/stems.rs` | code | à faire |
| 1236 | `crates/foniq-ui/src/widgets/audio_clip_detail.rs` | code | à faire |
| 1228 | `crates/foniq-engine/src/playback_source_note_insertion_tests.rs` | test | à faire |
| 1207 | `crates/foniq-plugin-host/src/bridge/helper.rs` | code | à faire |
| 1203 | `crates/foniq-ui/src/widgets/audio_clip_detail_tests.rs` | test | à faire |
| 1198 | `crates/foniq-engine/src/engine_graph.rs` | code | à faire |
| 1195 | `crates/foniq-ui/src/domains/arrangement/tests/audio_markers.rs` | test | à faire |
| 1189 | `crates/foniq-ui/src/domains/browser.rs` | code | à faire |
| 1186 | `crates/foniq-core/src/track.rs` | code | à faire |
| 1179 | `crates/foniq-engine/src/engine.rs` | code | fait : 1 186 → 877 (+ `engine_process_block.rs` 210, `engine_new.rs` 115) |
| 1178 | `crates/foniq-ui/src/shortcuts.rs` | code | à faire |
| 1178 | `crates/foniq-project/src/lib.rs` | code | à faire |
| 1172 | `crates/foniq-ui/src/app/keyboard.rs` | code | à faire |
| 1164 | `crates/foniq-ui/src/widgets/timeline/clips.rs` | code | à faire |
| 1152 | `crates/foniq-engine/src/engine_drain_commands.rs` | code | à faire |
| 1148 | `crates/foniq-ui/src/widgets/clip_slot.rs` | code | à faire |
| 1136 | `crates/foniq-engine/src/engine_instrument_media_retirement_tests.rs` | test | à faire |
| 1131 | `crates/foniq-ui/src/theme.rs` | code | à faire |
| 1110 | `crates/foniq-ui/src/domains/device_presets_instruments.rs` | code | Issu du découpage du 15/12/2026 ; données de presets, peu de logique |
| 1071 | `crates/foniq-ui/src/widgets/drum_rack_device.rs` | code | à faire |
| 1056 | `crates/foniq-plugin-host/src/vst3_host/instance.rs` | code | à faire |
| 1042 | `crates/foniq-audio-io/src/file_io.rs` | code | à faire |
| 1041 | `crates/foniq-ui/src/widgets/effect_knob.rs` | code | à faire |
| 1029 | `crates/foniq-ui/src/domains/transport.rs` | code | à faire |
| 1022 | `crates/foniq-ui/src/widgets/picture_fx_device.rs` | code | à faire |
| 1014 | `crates/foniq-ui/src/domains/device_presets_extra.rs` | code | à faire |

Trié par taille au 15/12/2026, après le découpage de `device_presets.rs`.

### Journal des découpes

- 15/12/2026 : les six plus gros fichiers restants, chacun testé après son
  découpage (2 623 tests de `foniq-ui` à chaque fois) :
  `app/views_detail.rs` 1 593 → 689 (+ `views_detail/{piano_roll_panel (590),
  tests (332)}`) ; `state/mod.rs` 1 503 → 536 (+ `view_types.rs` 702,
  `app_state_impl.rs` 275) ; `state/browser_state.rs` 1 461 → 570 (+
  `browser_state_selection.rs` 328, `browser_state_audition.rs` 576) ;
  `domains/devices.rs` 1 459 → 378 (+ `devices/{update_msg (594), tests (498)}`) ;
  `domains/browser_tests.rs` 1 410 → 27 (+ `browser_tests_layout_and_audition`
  705, `browser_tests_catalog_and_drops` 690) ; `app/views_arrangement.rs`
  1 410 → 878 (+ `views_arrangement/track_rows.rs` 563).
- 15/12/2026 : `foniq-engine/src/engine_clip_batch_tests.rs` (1 628 lignes)
  en quatre : le parent (175 ; aides) et `engine_clip_batch_tests_{launch_timing
  (506), packet_retirement (400), publication_and_capture (565)}.rs`. Les 775
  tests du moteur passent.
- 15/12/2026 : `widgets/timeline/clips_tests.rs` (2 084 lignes) en quatre :
  le parent (502 ; imports et aides partagées) et
  `clips_tests_{selection_and_menus (611), dragging (429),
  trimming_and_fades (560)}.rs`. Les aides ont été remontées dans le parent
  par un script ; les tests sont déplacés tels quels.
- 15/12/2026 : `foniq-engine/src/engine_tests.rs` (2 881 lignes) en six :
  le parent (171 ; aides partagées `rms`, `constant_clip_track`,
  `engine_with_send`) et `engine_tests_{transport_and_tracks (552),
  channel_strip (545), audition_and_notes (668), capture_and_automation (388),
  mixing_and_sends (586)}.rs`. Les 775 tests du moteur passent, même nombre.
- 15/12/2026 : `state/ui_types.rs` (1 611 lignes) en trois : `ui_types.rs`
  (996 ; clips, pads, effets), `ui_types_track.rs` (173 ; `ProjectTrack`) et
  `ui_types_grid.rs` (457 ; grille d'accrochage, avec ses tests). Les trois
  sont ré-exportés (`pub use`) : les chemins `state::…` ne changent pas.
- 15/12/2026 : `app/views_devices.rs` (1 746 lignes) en trois :
  `views_devices.rs` (973 ; chaîne d'appareils, largeurs, types),
  `views_devices/bodies.rs` (654 ; le corps de chaque carte d'appareil natif,
  méthodes en `pub(in crate::app)`) et `views_devices/tests.rs` (139).
- 15/12/2026 : `app/update.rs` (1 771 lignes) : la fonction `update` ne garde
  que les gardes d'avant le `match` (492 lignes) ; le `match` est réparti en
  quatre méthodes `update_part_1..4` (597, 287, 304 et 187 lignes), chacune
  passant à la suivante les messages qu'elle ne traite pas.
  Exhaustivité rétablie : la dernière partie n'a plus de bras `_`, elle liste
  les 244 messages traités par les parties précédentes. Un nouveau `Message`
  sans bras ne compile plus ; en ajouter un demande un bras dans une partie,
  ou, s'il est traité plus haut, son nom dans cette liste. Deux tests de
  `app/update_coverage_tests.rs` lisent les sources : chaque `Message` a un
  bras qui le prend entier (sans garde ni sous-motif ; `Ok` et `Err` comptent
  ensemble) et la liste ne nomme que des messages qui ont un bras plus haut.
  Vérifié en retirant un bras : le test échoue.
- 15/12/2026 (suite) : `device_presets.rs` (2 184) et
  `device_presets_factory.rs` (2 226) à leur tour : `device_presets.rs` (355 ;
  sélection et validation), `device_presets_keys.rs` (clés de chaque appareil ;
  811), `device_presets_presentation_tests.rs` (1 032, tests),
  `device_presets_factory.rs` (877), `device_presets_factory_dynamics.rs` (EQ,
  compresseur, filtre, gate, drive, bitcrush ; 774) et
  `device_presets_factory_time.rs` (echo à phaser ; 581). Restent au-dessus de
  1 000 lignes dans cette famille : `device_presets_instruments.rs` (1 109),
  `device_presets_extra.rs` (1 013) et le fichier de tests.
- 15/12/2026 : `domains/automation.rs` (2 046 lignes) en quatre :
  `automation.rs` (messages, état, petites méthodes ; 331),
  `automation/targets.rs` (cibles, valeurs, descripteurs, libellés ; 288),
  `automation/update_msg.rs` (`AutomationState::update` ; 593) et
  `automation/tests.rs` (846). Les cibles sont ré-exportées (`pub use`), les
  appelants ne changent pas ; les 2 621 tests de `foniq-ui` passent.
- 15/12/2026 : `app/views_overlays.rs` (2 366 lignes) en huit : le parent
  (18 lignes) et `views_overlays/` : `menu_parts.rs` (éléments communs, 454),
  `dialogs.rs` (Drum Rack, bounce, suppression d'une piste ; 281), `menus.rs`
  (Edit, appareil, renommer, ajouter une piste ; 476), `context_menu.rs`
  (menu contextuel d'Arrange ; 897), `tag_menus.rs` (214), `tests.rs` (66) et
  `group_menu_tests.rs` (33). Les méthodes déplacées sont en
  `pub(in crate::app)`. Chaque sous-module recopie les imports `iced` du
  parent : sans eux, `column!` est ambigu entre deux globs.
- 15/12/2026 : `foniq-project/src/dawproject.rs` (2 859 lignes) en quatre :
  `dawproject.rs` (types, commentaires de FONIQ, lecture XML ; 627),
  `dawproject/export.rs` (558), `dawproject/import.rs` (593) et
  `dawproject/tests.rs` (1 095, fichier de tests : il reste au-dessus de
  1 000 lignes). Les `pub fn` sont ré-exportées par le parent (`pub use`) :
  les appelants ne changent pas ; les 69 tests de la crate passent.
- 15/12/2026 : `dev_gallery.rs` (3 462 lignes) en cinq : `dev_gallery.rs`
  (cartes communes, 289 lignes) et quatre sous-modules dans `dev_gallery/` :
  `effects.rs` (gain, EQ, dynamique, filtre, drive ; 1 000), `effects_time.rs`
  (delay à phaser ; 979), `instruments.rs` (synthés, sampler, Drum Rack, FM ;
  937), `racks.rs` (Rack et Convolution ; 278). Le parent ré-exporte les
  `run_*` (`pub use`) : les appelants ne changent pas. Code déplacé tel quel.
- 15/12/2026 : `domains/device_presets.rs` (5 504 lignes) en quatre :
  `device_presets.rs` (sélection, validation, clés ; 2 184 lignes),
  `device_presets_factory.rs` (presets d'usine des effets ; 2 226),
  `device_presets_instruments.rs` (presets d'usine des instruments ; 1 109),
  `device_presets_extra.rs` (existant, inchangé). Aucune ligne de logique
  modifiée : les fonctions déplacées sont seulement passées en `pub(super)`.
  Reste : scinder encore `device_presets_factory.rs` (une fonction par effet) et
  `device_presets.rs` (les tables de clés).

- **16/12/2026, six fichiers de tests** (aucun fichier de code touché ; 775 tests
  du moteur et ceux de l'interface inchangés) :
  - `engine_command_allocation_tests.rs` 1 394 → 906 + `_populated_and_add_clip` 422, `_missing_track_and_contracts` 79.
  - `engine_clip_launcher_tests.rs` 1 388 → 131 + `_launch_boundaries` 394, `_recording_and_edits` 501, `_legato_and_at_end` 386.
  - `render_tests.rs` 1 303 → 158 + `_bounce_and_warp` 475, `_clips_and_instruments` 426, `_stems_and_delay` 268 (les modules `plugin_tests`… restent déclarés dans le fichier principal).
  - `playback_source_note_insertion_tests.rs` 1 227 → 317 + `_capacity_and_growth` 722, `_constructor_and_home` 205 (les types et fonctions d'aide partagés, dont `verify_prepared_note_storage_growth`, restent dans le fichier principal).
  - `widgets/audio_clip_detail_tests.rs` 1 202 → 175 + `_loops_and_wheel` 336, `_markers_and_warp` 416, `_pitch_and_envelope` 297.
  - `domains/arrangement/tests/audio_markers.rs` 1 194 → 8 + dossier `audio_markers/{slice_to_drum_rack 328, markers_and_splits 504, slicing 370}.rs` (un module sans `#[path]` cherche ses enfants dans le dossier du même nom).

- **16/12/2026, six fichiers de code** (méthodes déplacées dans des enfants qui
  voient les champs privés du parent ; fonctions jamais coupées) :
  - `foniq-engine/src/playback_source.rs` 1 422 → 931 + `_notes` 309 (clips de notes, stockage d'insertion), `_render` 127 (rendu audio), `_edit` 78 (ajout, retrait, échange de clips).
  - `app/project_io.rs` 1 401 → 786 + `_reset` 324 (remise à zéro, EQ, effets, modulateurs), `_save` 307 (réglages, projet sauvé, sources). `rebuild_from_loaded_project` reste entière (600 lignes) : une fonction à scinder en étapes plus tard.
  - `app/capture.rs` 1 353 → 609 + `capture_tests.rs` 746.
  - `domains/param_entry.rs` 1 335 → 878 + `param_entry_tests.rs` 459.
  - `app/mod.rs` 1 327 → 879 + `mod_new.rs` 456 (`App::new`).
  - `domains/piano_roll.rs` 1 299 → 855 + `_msg` 306 (messages), `_helpers` 152 (recherche et réécriture des notes). `PianoRollState::update` reste d'un bloc (700 lignes).

- **16/12/2026, trois grandes fonctions scindées en étapes** :
  - `rebuild_from_loaded_project` (600 lignes) → un orchestrateur de 40 lignes dans `project_io.rs` et `project_io_rebuild.rs` (661 lignes) : `restore_document`, `restore_track` (avec `restore_native_instrument`, `restore_track_effects`, `backfill_channel_eq`), `restore_master`, `restore_bus`, `install_loaded_clips`, `restore_note_clips`, `restore_samples`, `finish_load`. Les plugins à charger se collectent dans `PluginRequests`. La plus longue étape fait 110 lignes.
  - `PianoRollState::update` (700 lignes) → `update` garde le premier groupe de messages et passe le reste à `update_part_2..4` (`piano_roll_update.rs`), comme `update` de l'application : la dernière partie nomme sans joker les messages déjà traités, donc le compilateur garde le `match` exhaustif.
  - `App::new` (450 lignes) → `new` 151 lignes (surtout la liste des champs de `App`) + `open_startup_audio`, `initial_state`, `restore_theme`, `configure_engine`, `startup_background_work`, `open_startup_project`.

- **16/12/2026, six fichiers de plus** (aucun comportement changé) :
  - `foniq-project/src/lib.rs` 1 178 → 466 + `lib_tests.rs` 714 (modules de tests déplacés avec leur `use super::*;`).
  - `foniq-core/src/track.rs` 1 185 → 698 + `track_tests.rs` 489.
  - `app/keyboard.rs` 1 171 → 754 + `keyboard_tests.rs` 419 (les petits modules `clip_browser_focus_tests` et `clip_editor_note_key_tests` restent en place).
  - `engine_instrument_media_retirement_tests.rs` 1 135 → 26 + `_sampler_and_drum_replacement` 437, `_pad_state_and_media_guard` 567, `_rejection_and_survival` 124.
  - `dawproject/tests.rs` 1 094 → 92 + `tests_round_trips` 370, `tests_launcher_and_markers` 452, `tests_foreign_files` 202.
  - `device_presets_presentation_tests.rs` 1 032 → 248 + `_effect_presets` 312, `_more_effect_presets` 379, `_instrument_presets` 123.
  Il reste 25 fichiers de plus de 1 000 lignes.

- **16/12/2026, six fichiers de plus** (aucun comportement changé) :
  - `engine/mixer.rs` 1 278 → 660 + `mixer_tests.rs` 620 ; `domains/view.rs` 1 264 → 511 + `view_tests.rs` 755 ; `dsp/stems.rs` 1 255 → 795 + `stems_tests.rs` 462.
  - `app/update_media.rs` 1 264 → 701 + `update_media_samples.rs` 266 + `update_media_browser.rs` 316.
  - `widgets/grid_editor.rs` 1 281 → 778 + `grid_editor_geometry.rs` 236 + `grid_editor_draw.rs` 287.
  - `widgets/piano_roll/mod.rs` 1 291 → 915 + `geometry.rs` 174, `framing.rs` 62, `gestures.rs` 157.
  Il reste 19 fichiers de plus de 1 000 lignes.

- **16/12/2026, quatre fichiers de plus** : `shortcuts.rs` 1 177 → 971 (+ `shortcuts_tests.rs`) ; `bridge/helper.rs` 1 206 → 602 (+ un fichier par plateforme `helper_platform_*.rs`) ; `domains/browser.rs` 1 188 → 494 (+ `browser_update.rs` 703) ; `audio_clip_detail.rs` 1 235 → 822 (+ `audio_clip_detail_events.rs` 431, le `update` du canvas appelle `handle_event`). Non découpés : `engine.rs` (surtout des déclarations de modules de tests) et `engine_graph.rs` (une seule fonction de 1 150 lignes : à scinder en étapes d'abord).

- **16/12/2026, `render_routing_graph` scindée** (callback audio, aucun changement de comportement ni d'allocation) : la fonction de 1 150 lignes tient en 294 ; le parcours des nœuds passe par `NodePass` (copie des valeurs du bloc) et par `gather_incoming_edges`, `render_source_node`, `render_sum_node`, `render_effect_node`, `render_after_effects_node` dans `engine_graph_nodes.rs`. `engine_graph.rs` : 1 197 → ~300 lignes. Restent longues : `render_effect_node` (329), `render_routing_graph` (294), `render_source_node` (214).

- **16/12/2026, suite de `render_routing_graph`** : la fonction passe de 294 à 126 lignes (`render_in_slices`, `advance_modulation`, `record_channel_spans`, `render_chain_jobs`, `record_presentation`) ; `render_source_node` 214 → 183 (`render_frozen_source`) ; `render_effect_node` 329 → 326 (`sum_main_inputs`). Limite : le cœur de `render_effect_node` partage des emprunts (`prepared`, `destination`, `blocks`, `track`) sur 250 lignes ; le scinder demande de passer des champs séparés plutôt que `&mut self`.

- **16/12/2026, treize fichiers de plus : il ne reste qu'`engine.rs` au-dessus de 1 000 lignes.**
  - Tests déplacés dans un fichier voisin : `theme`, `drum_rack_device`, `clip_slot` (+ ses helpers dans `clip_slot_layout.rs`), `file_io`, `effect_knob`, `transport`, `picture_fx_device`.
  - Code réparti : `device_presets_instruments` (+ `_more`), `device_presets_extra` (+ `_instruments`), `timeline/clips.rs` (+ `clips/reading.rs`), `project_format_v1` (+ `_media`), `vst3_host/instance` (+ `instance_plugin.rs`, l'impl du trait `PluginInstance`).
  - `engine_drain_commands.rs` : `dispatch_command` (900 lignes de `match`) est chaînée en trois parties (`dispatch_command_part_2/3` dans `engine_drain_commands_more.rs`), la dernière nomme sans joker les commandes déjà traitées : le `match` reste exhaustif.
  - `engine.rs` (1 182 lignes) n'est qu'un registre de `mod` ; le déplacer changerait le chemin `super::` de tous les tests du moteur, donc laissé tel quel.

- **16/12/2026, longues fonctions du moteur scindées** (aucun changement de comportement) :
  - `render_effect_node` 326 → 255 : `run_effect_slice` (une tranche de bloc d'un effet, champs passés séparément pour garder les emprunts disjoints), macro `observe_effect_output!` (les quatre observations de sortie, répétées deux fois) ; `render_after_effects_node` 154 → 123 (`apply_fader_and_pan`) ; `gather_incoming_edges` 108 → 30 (`shape_send_edge`).
  - `dispatch_command` : chaînée en `dispatch_command`, `_1b`, `_part_2`, `_2b`, `_2c`, `_part_3`, `_3b` (137 à 220 lignes chacune, avant 900) ; la dernière partie nomme sans joker les commandes déjà traitées, le `match` reste exhaustif.
  - Restent au-dessus de 100 lignes : `render_effect_node` (255), `render_source_node` (183), `render_routing_graph` (126), `render_after_effects_node` (123), `dispatch_command_part_3b` (220, dont la liste des variantes déjà traitées).

- **16/12/2026, fonctions de message de `foniq-ui` chaînées** (le compilateur garde l'exhaustivité : la dernière partie nomme les variantes déjà traitées, ou garde son `_ => unreachable!`) :
  - `update_services` (712 lignes) → 4 parties ; `update_part_1` (583) → 4 parties ; `BrowserState::update` (697) → 5 parties ; `AutomationState::update` (586) → 3 parties ; `DevicesState::update` (580) → 4 parties ; `TimelineEditorState::update` (638) → 4 parties.
  - Dans les parties déplacées, `return action;` devient `return;` et un `return self.autre(...)` devient `*action = self.autre(...); return;` (même résultat : l'action était vide à l'entrée de la branche). Une variable locale nommée `action` (Découper à la tête de lecture, sélection de région) a été renommée `region_action` pour ne pas être confondue avec l'action de l'appelant : à relire en cas de régression de « Split selected at playhead ».
  - `update_part_4` essayé puis laissé en un bloc : sa liste finale de variantes traverse les points de coupe.
  - Restent au-dessus de 400 lignes : `view_context_menu_overlay` 872, `view_arrangement` 788, `PianoRollWidget::update` 710, `clips.rs update` 667, `effect_extras` 658 (données), `draw_impl` 545, `device_chain_row` 447, `update_channels` 427, `handle_event` 425, `poll_engine_events` 423, `view_file_menu_overlay` 405.

## 6. Prochaines étapes

1. Sites d'admission et d'insertion du moteur (§ 4.1), seuls `expect(` encore remplaçables : demande une issue « refusée » dans le protocole.
2. Les fichiers de plus de 1 000 lignes qui restent : voir le tableau du § 5 (55 fichiers au 15/12/2026 ; le plus gros fichier de code est `app/update.rs`, 1 771 lignes, et le plus gros fichier de tests `engine_tests.rs`, 2 881).
3. Compléter les tests de chaque fichier découpé avant le suivant.

- **16/12/2026, dernier fichier : `engine.rs` 1 186 → 877 lignes** (`process_block` et `AudioEngine::new` dans des fichiers enfants, `impl AudioEngine` répartie ; les chemins `super::` des tests ne bougent pas). Plus aucun fichier du dépôt (hors `third_party/`, code tiers) ne dépasse 1 000 lignes.
