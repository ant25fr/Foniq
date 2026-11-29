---
name: recherche-de-bugs
description: Chercher des bugs et les corriger. À appliquer à chaque session de travail sur ce projet, avant de conclure, et quand l'utilisateur demande une recherche de bugs.
---

# Recherche de bugs de session

À faire à chaque session qui modifie le projet, avant la conclusion.

## 1. Où chercher, dans cet ordre

1. Ce que la session vient d'ajouter ou de modifier.
2. Les défauts repérés et non corrigés des sessions précédentes
   (voir `docs/BUGS.md`).
3. Une zone du projet pas encore relue : en choisir une et la noter dans
   `docs/BUGS.md`.

## 2. Points de contrôle

- Annuler/rétablir, enregistrement et réouverture du projet, nouveau projet.
- Suppression d'une piste, d'un retour ou d'un groupe : références restantes
  (sends, automation, mappings MIDI, sorties de groupe).
- Rendu hors ligne et exports : même résultat que la lecture.
- Thread audio : ni allocation, ni verrou, ni blocage.
- Plus de deux canaux, tampons vides, valeurs hors bornes, non finies.
- Anciens projets et anciens `ui.json` : champs manquants.

## 3. Prouver et corriger

- Un bug n'est « confirmé » qu'avec un test qui échoue ou une trace claire dans
  le code ; sinon le dire « probable ».
- Corriger avec un test de non-régression.
- Ne pas modifier un test existant pour le faire passer sans expliquer pourquoi
  le comportement attendu a changé.

## 4. Noter

Mettre à jour `docs/BUGS.md` : corrigés (date, effet), restants (effet, piste),
zones relues. Le résumer dans la conclusion.

## Limites

Respecter les consignes de la session (par exemple « ne pas compiler en fin de
session ») et dire ce qui n'a pas été vérifié.
