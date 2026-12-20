# Priorités (comparaisons avec Ableton Live, Bitwig et Sandyne)

À réaliser dans l'ordre. Les efforts sont des estimations.

> **Fait le 16/12/2026** : noyaux du filtre sinc précalculés par vitesse (pire cas
> mesuré 130 % → 46 % du budget, voir `docs/BUGS.md`).

| # | Priorité | Amélioration | Effort | État |
|---|---|---|---|---|
| 1 | 1 | Métronome activable, tap tempo, volume et raccourcis | Faible | Fait |
| 2 | 1 | MIDI mapping : MIDI learn des CC | Moyen | Fait (non testé avec un contrôleur) |
| 3 | 1 | MIDI : pitch bend et plusieurs ports d'entrée | Moyen | Fait pour les instruments intégrés, sauf Drum Rack ; les plugins reçoivent pitch bend, molette et aftertouch (CLAP en MIDI, VST3 par `IMidiMapping`) |
| 4 | 1 | Sends pré/post-fader | Faible | Fait |
| 5 | 1 | Send d'un retour vers un autre retour (protection contre les boucles) | Moyen | Fait |
| 6 | 1 | Export des stems | Faible à moyen | Fait |
| 7 | 1 | Export MIDI | Faible à moyen | Fait (notes de l'Arrangement, sans swing) |
| 8 | 2 | Pistes de groupe | Moyen à élevé | Fait : imbrication, repli, ajout et retrait de pistes, y compris par glisser-déposer |
| 9 | 2 | Freeze / bounce en place | Moyen | Fait : freeze et bounce en place |
| 10 | 2 | Gamme et accords dans le piano roll | Faible à moyen | Fait : gamme et accords au dessin |
| 11 | 2 | Effets MIDI : arpégiateur, accords, gamme | Moyen | Fait pour les instruments intégrés (pas les plugins) |
| 12 | 2 | Prises multiples et comping | Élevé | Fait pour l’audio : prises en boucle, voies de prises, montage par glisser, écoute d’une prise (pas de MIDI) |
| 13 | 2 | Automation du tempo et signatures rythmiques | Élevé | Fait pour Arrange, avec limites (voir BUGS.md) : l’audio change de hauteur avec le tempo, Perform reste en 4/4 au tempo du projet |
| 14 | 3 | Modulateurs (LFO, enveloppe, aléatoire) | Élevé | Fait pour le volume, le panoramique et les appareils intégrés (pas les plugins ni les sends) |
| 15 | 3 | Racks avec macros et chaînes parallèles | Élevé | Fait pour les effets intégrés : 4 chaînes, 8 macros (voir BUGS.md) |
| 16 | 3 | Follow actions des clips | Moyen | Fait (voir BUGS.md) |
| 17 | 3 | Ableton Link (licence à vérifier) | Moyen à élevé | En cours (17/12/2026) : licence vérifiée (GPL-2.0-or-later, compatible), tempo et départ/arrêt partagés ; reste le verrouillage de phase sur les mesures |
| 18 | 3 | MPE et expression par note | Moyen à élevé | En cours (17/12/2026) : entrée MPE, zone basse, synthé intégré par note ; reste l'enregistrement, le piano roll, les plugins, la sortie MPE |
| 19 | Ajout | Séparateur de stems (voix, batterie, basse, autres) | Élevé | Fait sans modèle appris (hauteur de la voix, filtre de Wiener) ; modèle ONNX au choix, exécuté par `foniq-stem-worker` (voir SEPARATEUR_STEMS.md) | https://github.com/stemdeckapp/stemdeck
| 20 | Ajout | Prise en charge d'ARA (ARA 2, type Melodyne) pour les plugins | Élevé | À faire |
| 21 | Bitwig | Probabilité et répétitions par note | Moyen | Fait : probabilité (0 à 100 %) et 1 à 8 répétitions par note (voir BUGS.md) |
| 22 | Bitwig | Repères d'arrangement | Faible à moyen | Fait : rangée de repères dans Arrange, Set/précédent/suivant, renommage |
| 23 | Bitwig | Export 24 bits et 32 bits flottant | Faible | Fait : Export Audio et Export Stems, dithering au choix |
| 24 | Bitwig | Tonalité du projet | Faible à moyen | Fait : champ KEY, suivi par le piano roll et l'effet Scale |
| 25 | Bitwig | Saisie des notes pas à pas | Faible à moyen | Fait : bouton Step du piano roll, au contrôleur MIDI ou aux touches du clavier affiché |
| 26 | Bitwig | Sauvegardes versionnées du projet | Faible | Fait : à chaque enregistrement demandé, la version écrasée est gardée dans le dossier `Backup` du projet (10 au plus, heure UTC) ; File → Open Backup ; une sauvegarde ouverte s'enregistre sous un autre nom. L'enregistrement automatique n'en crée pas |
| 27 | Bitwig | Mesure LUFS sur le master | Moyen | Fait : momentané, court terme, intégré, crête vraie et plage (LRA) sur la tranche du master |
| 28 | Bitwig | Clips liés | Moyen à élevé | À faire |
| 29 | Bitwig | Clips d'automation | Élevé | Fait dans Arrange : créer, déplacer, copier, répéter, supprimer (voir BUGS.md ; non essayé à la souris) |
| 30 | Bitwig | Sampler multi-échantillons | Élevé | En cours (17/12/2026) : zones par touche et vélocité, dossier lu d'après les noms, sauvegarde, export ; reste l'éditeur de zones à la souris |
| 31 | Bitwig | Environnement modulaire | Très élevé | Fait : c'est le point 59 (The Grid), complété le 13/12/2026 par l'enregistrement et le chargement de patchs (`.foniqgrid`). Écarts avec Bitwig dans BUGS.md |
| 32 | Sandyne | Accordeur (effet Tuner) | Faible | À faire |
| 33 | Sandyne | Export MP3 et FLAC | Faible à moyen | Fait : mixage et stems en FLAC 16/24 bits ou MP3 128 à 320 kbit/s, avec titre et artiste |
| 34 | Sandyne | Écran d’accueil : projets récents et modèles de projet | Faible à moyen | Fait : écran au démarrage (désactivable), cinq modèles et modèles personnels (nommés, renommés, par défaut), aperçu, projets récents (voir BUGS.md ; non essayé à la souris) |
| 35 | Sandyne | Appareils suivants : Vocoder, cabinet par réponse impulsionnelle, Vinyl, Humanizer et courbe de vélocité (MIDI) | Moyen | À faire |
| 36 | Sandyne | Écriture d’automation en jouant les contrôles (modes Touch, Latch, Write) | Moyen | À faire |
| 37 | Sandyne | Rendu en ligne de commande, sans interface | Faible à moyen | À faire |
| 38 | Sandyne | Génération de parties (batterie, basse, accords) suivant la tonalité du projet | Moyen à élevé | À faire |
| 39 | Sandyne | Conversion audio vers MIDI (rythme, mélodie) | Élevé | Fait : batterie (grosse caisse, caisse claire, charleston) et mélodie à une voix, essayée sur des sons de synthèse seulement |
| 40 | Sandyne | Mixeur visuel : pistes placées sur un plan panoramique et niveau | Moyen | À faire |
| 41 | Sandyne | Import de projets Reaper (.rpp) | Moyen à élevé | À faire |
| 42 | Sandyne | Télécommande du transport et du mixeur depuis un navigateur | Moyen à élevé | À faire |
| 43 | Ajout | Enregistrement MIDI en direct dans Arrange | Moyen | Fait : armement, bouton Record, pédale, boucle (notes seulement, voir BUGS.md ; non essayé avec un clavier) |
| 44 | Ajout | Quantization à l'enregistrement MIDI | Faible | Fait : bouton Q et grille 1/4 à 1/32, triolets compris |
| 45 | Ajout | Glisser un appareil du navigateur sur le rack | Faible | Fait |
| 46 | Ajout | Aide au survol en bas à gauche, section MIDI des réglages | Faible | Fait |
| 47 | Ajout | Enregistrer la molette, la pédale et les contrôleurs ; modulation et aftertouch vers les instruments | Moyen | Fait : molette de hauteur, molette de modulation et aftertouch enregistrés dans les clips, rejoués, exportés en MIDI, effaçables au menu du clip ; la pédale s'enregistre comme des notes allongées (voir BUGS.md ; non essayé avec un clavier) |
| 48 | Ajout | Clavier d'ordinateur comme clavier MIDI dans Arrange | Faible | Fait : Ctrl+Alt+K (non essayé sur un vrai AZERTY) |
| 49 | Ajout | Décompte à l'enregistrement et notes visibles pendant la prise | Faible à moyen | Fait : décompte de 1, 2 ou 4 mesures (Settings > MIDI) pour l'audio et le MIDI d'Arrange, notes dessinées pendant la prise (décompte non écouté) |
| 50 | Ajout | Possibilité de replier les cartes d'instrument et d'effet | Faible à moyen | Fait : double-clic sur le titre, état gardé avec le projet (non essayé à la souris) | Ok le 08/12/26
| 51 | Cubase | Reverb à convolution (REVerence) | Moyen à élevé | Fait : huit espaces calculés, sans latence (voir BUGS.md) ; import de RI par fichier à faire |
| 52 | Cubase | Tremolo, DeEsser, EnvelopeShaper (Transient Shaper) | Faible à moyen | Fait |
| 53 | Cubase | Effets encore absents : Shimmer, Octaver, Rotary, MultiTap Delay, GEQ, WahWah, Tube Compressor | Moyen | À faire |
| 54 | Cubase | Synthé granulaire (Padshop) | Élevé | Fait : « Granular Synth », nuage de grains découpés dans une source bouclée (Choir, Strings, Glass, Breath, Organ, générées, sans fichier) ; Position, Scan, Spray, Reverse, Size, Density, fenêtre du grain (Skew, Window), Jitter, Spread, filtre (Low, Band, High) avec enveloppe, enveloppe d'amplitude, 8 voix, 14 presets ; carte à quatre modules dont les points se glissent à la souris (source, fenêtre du grain, filtre, enveloppes). Pas de chargement d'un échantillon à soi ; non écouté ni essayé à la souris (voir BUGS.md) |
| 55 | Ajout | A gain envelope drawn on an audio clip, with curved segments | Moyen | Fait : l'enveloppe s'édite sur la forme d'onde de l'éditeur de clip audio (Alt+clic ajoute ou retire un point, glisser un point le déplace, glisser un segment le courbe) et le clip d'Arrange n'en montre que la ligne ; jouée en lecture et au rendu, gardée avec le projet et dans l'export DAWproject, elle suit les coupes, rognages et changements de longueur (non essayé à la souris ni à l'oreille) |
| 56 | Ajout | EQ dsp up to 24 bands, each stereo, left, right, mid or side. Dynamic and spectral bands. | Élevé | Fait : « Parametric EQ » de 24 bandes (cloche, plateaux, coupe-bas et coupe-haut, notch), chacune sur stéréo, gauche, droite, mid ou side, fixe ou dynamique (seuil, plage, attaque, relâchement) ; carte avec courbe de réponse, points glissables et bandes en rangée. 10 presets ; bandes spectrales (phase linéaire, FFT de 2048 échantillons, latence annoncée et compensée, une bande Spectral n'est pas dynamique), non essayées à l'oreille ni à la souris |
| 57 | Ajout | Interface traduite en plusieurs langues | Élevé | À faire (plan dans `TRADUCTION_ET_MANUEL.md`) |
| 58 | Ajout | Manuel utilisateur illustré | Élevé | À faire (plan dans `TRADUCTION_ET_MANUEL.md`) |
| 59 | Environnement modulaire (The Grid) | Créer ses propres instruments et effets | Très élevé | Fait, première version : instrument « Grid » (8 voix) et effet « Grid FX » dont le patch s'ouvre par-dessus Arrange ou Session (« Open Grid » sur la carte). Treize modules (notes, oscillateur, bruit, entrée audio, filtre, VCA, mélangeur, shaper, delay, enveloppe à points glissables, LFO, calcul, sortie), câbles tirés à la souris, exemples, sauvegarde et annulation. Ni automation ni modulation des réglages des modules, pas de boucle de câbles, pas de presets (voir BUGS.md) ; non écouté ni vu à l'écran |
| 60 | Cubase | Sortie MIDI vers du matériel : ports de sortie par piste MIDI, horloge MIDI, start/stop, MTC | Moyen à élevé | Fait, première version (16/12/2026, non essayée sur du matériel) : huit sorties vers des ports `midir` choisis dans Settings > MIDI, chaque piste MIDI joue sur une sortie et un canal, horloge 24 par temps (tempo automatisé compris), Start/Continue/Stop et Song Position, MTC en quarts de trame (24, 25, 29,97 drop, 30 i/s) avec décalage, retard de sortie réglable. Limites dans `docs/BUGS.md` |
| 61 | Cubase | Surfaces de contrôle : Mackie Control / HUI (faders motorisés, transport, boutons de piste), puis OSC | Élevé | À faire (relevé le 16/12/2026 : le MIDI learn des points 2 et 47 mappe des boutons, il ne parle à aucune surface) |
| 62 | Cubase | Mixage de retour (Control Room) : sorties casque et cue séparées du mixage principal, envois de retour par musicien, dim, talkback | Élevé | À faire (relevé le 16/12/2026 : seul existe le monitoring d'entrée par piste, `InputMonitoring`) |

## Notes

- **43 à 49** : issus des demandes du 29/11/2026.
- **51 à 54** : relevés le 05/12/2026 dans la référence des plug-ins de
  Cubase Pro 15 (steinberg.help). Reprendre les fonctions, jamais les textes,
  presets, réponses impulsionnelles ni visuels.
- **21 à 31** : issus de la comparaison avec Bitwig Studio 6, détaillée dans
  `COMPARAISON_BITWIG.md`. Les 21, 22, 24 et 25 sont faites.
- **19, séparateur de stems** : une séparation spectrale sans modèle est
  faite (02/12/2026). Un modèle reste faisable avec ONNX Runtime (étude dans
  `SEPARATEUR_STEMS.md`) ; à décider avant : le modèle, car les poids de
  Demucs sont réservés à un usage scientifique.
- **20, ARA** : non pris en charge aujourd'hui (aucune trace dans le code,
  vérifié le 26/11/2026). Demande le SDK ARA, son intégration à l'hébergement
  VST3 et CLAP, y compris dans le pont isolé, et l'accès aux clips audio. La
  licence du SDK est à vérifier.
- **32 à 42** : idées relevées le 27/11/2026 sur la page publique
  <https://sandyne.com/#features>, non essayées dans le logiciel. Reprendre les
  fonctions, jamais les textes, presets, sons ni visuels. L'encodeur MP3 est
  LAME, sous LGPL, compatible avec la GPL du projet. Les effets Tape, Exciter,
  Microshift et l'instrument Analog Drums, inspirés de la même liste, sont faits.
- **60 à 62** : manques face à Cubase 16 (sorti le 04/11/2026), relevés le
  16/12/2026 par recherche de mots-clés dans le code, sans lancer l'application :
  une fonction écrite sous un autre nom a pu échapper. À mesurer avant de
  commencer : la latence aller-retour de l'interface audio et la gigue de la
  sortie MIDI, car une horloge MIDI hors tempo est audible. Reprendre les
  fonctions, jamais les textes ni les visuels de Cubase. Le surround, la vidéo,
  la partition et les Expression Maps ne sont pas inscrits : ils demandent un
  moteur multicanal ou un éditeur entier, pour peu de gain en musique
  électronique.
