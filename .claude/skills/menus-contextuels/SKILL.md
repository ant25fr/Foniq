---
name: menus-contextuels
description: Vérifier la position des menus contextuels et des popups (clic droit, menus déroulants) à chaque modification de l'interface, du placement ou des menus. Bug récurrent : le menu s'ouvre loin du pointeur.
---

# Menus contextuels : ouverts au pointeur

À appliquer dès qu'une session touche un menu contextuel, un popup, `widgets/anchored.rs`,
`ViewMsg::ShowContextMenu`, `ContextMenuTarget`, `menu_at_the_pointer` ou le contenu d'un menu
(une ligne ajoutée change sa hauteur, donc son placement).

Bug récurrent : le menu s'ouvre loin du clic (par exemple « Add Audio Track / Add MIDI Track »
du clic droit dans Arrange).

## Règles

- Un menu ouvert au clic prend `x: AT_POINTER, y: AT_POINTER` : la position est résolue au
  traitement du message (`App::menu_at_the_pointer`, `app/update.rs`), jamais à la construction
  de la vue, où le pointeur a déjà bougé. Ne jamais copier un `cursor_x/y` de la vue.
- Le placement se fait avec `widgets/anchored.rs`, dans l'espace réel de la mise en page, pas avec
  une taille de fenêtre gardée dans l'état.
- Un menu **haut** qui n'a pas la place en dessous s'ouvre **au-dessus** du pointeur
  (`anchored`) : ses premières lignes sont alors loin du clic. Un menu dont les premières lignes
  sont celles qu'on veut (Arrange : ajout de piste) utilise `anchored_sliding`, qui remonte
  seulement du dépassement, son haut restant au plus près du pointeur.
- Les lignes qu'on veut sous la main vont en tête du menu ; ajouter des lignes sous elles ne doit
  pas les éloigner du pointeur.

- Dans une liste qui défile (pistes d'Arrange, éditeur de clip, mixeur), `bounds` d'un canvas est
  dans le **contenu défilant**, pas dans la fenêtre : `bounds.y + pos.y` éloigne le menu du pointeur
  d'autant que la molette a descendu (bug du 08/12/2026). Un canvas ne calcule jamais la position
  d'un menu : il demande `AT_POINTER`.

## À vérifier à chaque modification

1. Chaque `ShowContextMenu` ajouté ou modifié passe `AT_POINTER` (sauf un point voulu, comme un
   bouton qui ouvre un menu sous lui). Chercher aussi `bounds.x +` / `bounds.y +` dans les canvas.
   Tester avec des `bounds` décalés vers le bas (voir `a_right_click_in_a_scrolled_lane_asks_for_the_menu_at_the_pointer`).
2. Le test de placement correspondant existe ou est mis à jour : `widgets/anchored.rs` (tests
   `origin` et `origin_sliding`) et `domains/view.rs` (`arrangement_empty_context_menu_uses_the_click_position`).
3. Un menu plus grand qu'avant (ligne ajoutée, sous-menu, grille) : recalculer à la main où tombe
   sa première ligne par rapport au pointeur, pointeur en haut, au milieu et en bas de la fenêtre.
4. Le dire dans la conclusion si le placement n'a pas été regardé à l'écran (l'application n'est pas
   lancée par défaut).
