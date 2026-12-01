---
name: reference-ableton-bitwig
description: Se calquer sur Ableton Live, Bitwig Studio ou Cubase pour le design et les fonctions de l'application. À utiliser avant de concevoir ou modifier une interface (carte d'effet ou d'instrument, mixeur, transport, piano roll, réglages), un raccourci, ou le comportement d'une fonction musicale.
---

# Référence : Ableton Live et Bitwig Studio

Pour tout choix de design ou de comportement, partir de ce que font Ableton Live, Bitwig Studio ou Cubase. Ne pas inventer une convention quand l'une des deux en a une.

## Avant de coder

1. Dire comment Live, Bitwig et Cubase traitent la fonction : emplacement, nom, geste,
   comportement par défaut, cas limites.
2. S'ils diffèrent, choisir celui qui s'accorde le mieux avec l'existant et le
   dire en une phrase.
3. En cas de doute sur leur comportement, le vérifier dans la documentation
   officielle au lieu de le supposer, ou signaler le doute.

## Cohérence avec l'application

La référence guide le fonctionnement ; l'apparence reste celle de l'application.

- Réutiliser les composants existants : `widgets/device_controls.rs`,
  `widgets/device_layout.rs`, `widgets/control_style.rs`, le thème `theme.rs`.
- Une carte d'effet : plots en haut, potards en dessous, repli sur une ligne
  quand la hauteur manque (voir `phaser_device.rs`, `auto_pan_device.rs`).
- Un réglage d'application : fenêtre Réglages, avec `views_settings_rows.rs`.
- Un raccourci : `ShortcutAction` dans `shortcuts.rs`, donc paramétrable.
- Suivre `CODING_STANDARDS.md` et `docs/ARCHITECTURE.md`.

## Limites

- Reprendre des conventions, des comportements, jamais des ressources protégées : pas de logos,
  d'icônes, de presets, d'échantillons, de textes ni de marques copiés.
- Si la demande de l'utilisateur s'écarte de la référence, sa demande prime ;
  signaler l'écart en une phrase.

## Compte rendu

Indiquer en conclusion quelle référence a été suivie et ce qui s'en écarte.
