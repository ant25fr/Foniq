# Comparaison avec Bitwig Studio 6

Relevé du 27/11/2026, état de FONIQ revu le 29/11/2026 : les fonctions de Bitwig Studio 6 viennent des notes de
version officielles et de la presse (sources en bas), celles de FONIQ d'une
recherche dans le code. Une absence signalée ici veut dire qu'aucune trace n'a
été trouvée dans le code.

## Ce que FONIQ a déjà

| Domaine | Bitwig | FONIQ |
|---|---|---|
| Clip launcher | Clips, scènes, next actions | Clips, lancement de ligne, modes Play, Legato, At End, follow actions |
| Performance | Clip launcher | Sections, pads, Capture vers l'arrangement |
| Modulation | Plus de 40 modulateurs, assignables partout | LFO, enveloppe, aléatoire sur volume, pan et appareils intégrés |
| Racks | Conteneurs imbriqués (couches, instruments, effets) | Effect Rack : 4 chaînes parallèles, 8 macros, effets intégrés seulement |
| Édition audio | Fades, gain, glissement dans le clip | Fades, gain, warp, découpe aux transitoires |
| Comping | Prises audio et notes | Prises audio |
| Plugins | VST, CLAP, bac à sable | VST3, CLAP, bac à sable |
| MIDI | Effets de notes, expressions MPE | Arpégiateur, accords, gamme ; MPE en entrée (zone basse, synthé intégré), pas encore enregistré ni en sortie |
| Enregistrement MIDI | Notes et expressions, quantization à l'enregistrement, overdub | Notes et pédale, quantization à l'enregistrement (1/4 à 1/32, triolets) ; la prise remplace ce qu'elle couvre ; ni molette ni contrôleurs enregistrés |
| Ajout d'appareils | Glisser depuis le navigateur sur la chaîne | Glisser sur le rack, ou clic sur la piste sélectionnée |
| Aide au survol | Description des contrôles | Description en bas à gauche pour les contrôles principaux |
| Loudness | Appareils de mesure | LUFS, crête vraie et LRA sur le master ; effet Spyglass |
| Export | WAV, FLAC, MP3 et autres, dithering | WAV, FLAC, MP3, dithering, titre et artiste |

## Ce qui manque

Classé par rapport entre l'utilité attendue et l'effort. Les numéros renvoient à
`PRIORITES.md`.

| # | Fonction (nom chez Bitwig) | Ce que cela apporterait | Effort |
|---|---|---|---|
| 26 | Sauvegardes versionnées (Backups) | Revenir à un état plus ancien du projet | Faible |
| 28 | Clips liés (Clip Aliases) | Modifier un motif répété en une fois | Moyen à élevé |
| 29 | Clips d'automation (Automation Clips) | Déplacer et répéter une automation comme un clip | Élevé |
| 30 | Sampler multi-échantillons (zones de notes et de vélocité) | Instruments échantillonnés réalistes | Élevé |
| 31 | Environnement modulaire (The Grid) | Créer ses propres instruments et effets | Très élevé |

Déjà inscrits dans `PRIORITES.md` : Ableton Link (17), MPE et expression par
note (18).

Limites des fonctions existantes qui rapprocheraient aussi de Bitwig : racks
avec plugins, racks imbriqués et racks d'instruments ; modulation des plugins et
des sends ; comping des notes MIDI ; enregistrement des contrôleurs, overdub et
décompte à l'enregistrement MIDI.

## Ordre conseillé

Les 21 (probabilité et répétitions), 22 (repères), 23 (export 24 et 32 bits
flottant), 24 (tonalité), 25 (saisie pas à pas) et 27 (LUFS) sont faites. La 31 est un
projet à part entière et n'est pas conseillée pour l'instant.

## Sources

- [Notes de version Bitwig Studio 6.0](https://downloads.bitwig.com/6.0/Release-Notes-6.0.html)
- [MusicTech : Bitwig Studio 6](https://musictech.com/news/gear/bitwig-studio-6/)
- [Synth Anatomy : Bitwig Studio 6.1](https://synthanatomy.com/2026/08/bitwig-studio-6.html)
- [Guide utilisateur Bitwig : The Grid](https://bitwig.com/userguide/latest/the_grid_devices)
