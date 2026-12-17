# Format de projet : ce qui est garanti

Ce document fixe ce que FONIQ promet à propos des fichiers de projet, et ce que
les développeurs doivent faire pour que la promesse tienne. Le code est dans
`crates/foniq-project` (`project_format_v1.rs`, `format_policy.rs`).

## La promesse

1. **Un projet enregistré par une version de FONIQ s'ouvre dans toutes les
   suivantes.** Aucune donnée n'est abandonnée à l'ouverture. Si une partie ne
   peut pas être relue (un son manquant, un plugin absent), le projet s'ouvre
   quand même et la partie est gardée pour être reliée, avec un avertissement.
2. **Ouvrir ne modifie jamais le fichier.** La migration se fait en mémoire.
   Le fichier n'est réécrit qu'à l'enregistrement suivant, et l'enregistrement
   demandé par l'utilisateur garde d'abord la version précédente dans le dossier
   `Backup` à côté du projet (`backup.rs`, dix versions).
3. **Un projet plus récent que l'application est refusé, intact.** Le message
   dit qu'il vient d'un FONIQ plus récent et qu'il faut mettre à jour. Rien
   n'est lu à moitié puis réenregistré en perdant ce que l'application ignore.
4. **Un fichier plus ancien ou plus récent n'est jamais « réparé » en silence.**
   Une migration qui échoue laisse le document tel qu'il était et l'erreur
   le dit.

La promesse couvre les fichiers `.foniq` (conteneur SQLite). Les `.fon`, `.vzp`
et les projets JSON plus anciens s'ouvrent aussi, par le même chemin
(`detect_project_format`). Elle ne couvre pas les fichiers que FONIQ ne produit
pas (DAWproject, MIDI), dont le contenu dépend de l'autre format.

## Les trois numéros

| Numéro | Où | Rôle |
|---|---|---|
| `application_id` + `user_version` | en-tête SQLite du conteneur | Forme du conteneur (tables `project_document`, `project_media`). Actuellement `VZP1` / 1. |
| `format_version` | document JSON | 1 pour une disposition de Perform en Sections, 2 pour une disposition en Clips. Les anciennes versions de FONIQ refusent ce qu'elles ne connaissent pas : ce numéro sert à les empêcher d'abîmer un projet. |
| `schema_revision` | document JSON | Révision du **contenu**. Absent = 0 = le fichier date d'avant le gel. Actuellement 1. C'est elle que les migrations font avancer. |

## Règles pour changer le format

Toute modification de ce que `Project` (ou un type qu'il contient) écrit suit
l'une de ces deux voies.

### Ajout : pas de migration

Un nouveau champ est permis s'il a une valeur par défaut qui reproduit l'ancien
comportement (`#[serde(default)]`, et `skip_serializing_if` s'il est vide) :

- un fichier ancien se relit avec la valeur par défaut ;
- une application plus ancienne ignore le champ (elle peut le perdre si elle
  réenregistre le fichier : c'est la limite de la voie sans migration, et la
  raison pour laquelle un changement qui compte pour les anciennes versions
  passe par la voie suivante).

### Changement : une migration, une révision

Renommer ou déplacer un champ, changer son sens ou son unité, retirer ou
rendre obligatoire un champ :

1. Augmenter `SCHEMA_REVISION` dans `format_policy.rs`.
2. Ajouter à `MIGRATIONS` l'étape `from: <ancienne révision>` qui réécrit le
   JSON brut (avant qu'il devienne un `Project`). Une étape ne dépend pas des
   types courants : elle lit et écrit des `serde_json::Value`.
3. Si une application plus ancienne ne doit pas ouvrir le fichier, augmenter
   aussi `format_version` (voir `CLIP_PROTOTYPE_DOCUMENT_VERSION` pour l'exemple
   des Clips), car les anciennes versions ne connaissent pas `schema_revision`.
4. Ajouter dans `crates/foniq-project/tests/compat/` un fichier de la révision
   précédente et un test qui l'ouvre.
5. Ne jamais modifier `tests/compat/baseline.json` ni un fichier de
   `assets/*.foniq` pour faire passer un test : ce sont les fichiers du passé.

## Ce qui fait respecter la promesse

Tests de `crates/foniq-project` (lancés par la CI avec `cargo test --workspace`) :

- `format_policy` : la chaîne de migrations est continue, dans l'ordre, sans
  trou, et une étape qui échoue ne laisse aucune trace.
- `tests/format_freeze.rs` :
  - le document de référence (`tests/compat/baseline.json`, écrit le jour du
    gel) se relit, et tout ce qu'il contient se retrouve dans ce que l'application
    écrit ensuite : un champ retiré, renommé ou changé fait échouer le test ;
  - un conteneur de la révision 0 s'ouvre, migre en mémoire, n'est pas réécrit
    à l'ouverture, et s'enregistre à la révision courante ;
  - une révision plus récente et un conteneur plus récent sont refusés avec
    un message clair, le fichier restant identique octet pour octet ;
  - toutes les démos de `assets/` s'ouvrent et se réenregistrent.

## Ce que la promesse ne couvre pas

- **Une version plus ancienne qui ouvre un fichier plus récent.** Avant le gel,
  les versions publiées ignoraient les champs inconnus. Un fichier enregistré
  par une version plus récente, rouvert puis réenregistré par une plus ancienne,
  peut perdre ce que l'ancienne ne connaît pas. Seul `format_version` l'en
  empêche, et seulement pour les changements qui l'augmentent.
- **Le contenu audio décodé.** Le projet garde les sons dans le conteneur
  (`project_media`) avec leur empreinte SHA-256 ; il ne garde pas le rendu des
  effets. Un effet dont le son change d'une version à l'autre change le rendu
  d'un projet sans changer son fichier.
- **Les états de plugins tiers**, enregistrés tels que le plugin les donne
  (`state_b64`) : FONIQ les rend intacts, c'est au plugin de les relire.

## État au gel

- Conteneur : `VZP1`, `user_version` 1.
- Document : `format_version` 1 (Sections) ou 2 (Clips), `schema_revision` 1.
- Migrations : 0 → 1 (aucune réécriture : la révision 1 nomme ce que les fichiers
  d'avant le gel contenaient déjà).
