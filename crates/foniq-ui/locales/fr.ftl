# Français. Mêmes clés et mêmes $variables que l'anglais, la référence.
# Les termes de métier suivent l'usage des autres stations audio en français :
# Clip, Warp, Send, Sidechain, Perform et Arrange gardent leur nom anglais.

## Réglages
settings-language = Langue
settings-language-hint = La langue de l'interface. « Système » suit votre ordinateur.

## Écran d'accueil
welcome-title = Bienvenue dans FONIQ
welcome-close-hint = Fermer et garder le projet vide (Échap)
welcome-new-project = NOUVEAU PROJET
welcome-my-templates = MES MODÈLES
welcome-my-templates-empty = Fichier, Enregistrer comme modèle garde ici le projet ouvert
welcome-recent-projects = PROJETS RÉCENTS
welcome-recent-empty = Aucun projet récent
welcome-open-project = Ouvrir un projet...
welcome-open-project-hint = Choisir un fichier de projet sur cet ordinateur
welcome-show-at-startup = Afficher au démarrage
welcome-esc-closes = Échap ferme
welcome-set-default = Définir par défaut
welcome-default = Par défaut
welcome-default-hint = L'application démarre avec le modèle par défaut
welcome-preview = APERÇU
welcome-preview-idle = Pointez un modèle ou un projet pour voir ce qu'il contient
welcome-preview-reading = Lecture...

## Modèles de départ
template-empty = Vide
template-empty-description = Aucune piste : Perform, prêt pour des Clips
template-beat = Beat
template-beat-description = Batterie, basse et claviers à 120 BPM, une reverb
template-drum-and-bass = Drum and Bass
template-drum-and-bass-description = Batterie, sub, basse et lead à 174 BPM
template-recording = Enregistrement
template-recording-description = Deux pistes audio et une reverb
template-live-set = Set live
template-live-set-description = Quatre instruments et des scènes nommées dans Perform

## Résumé d'un projet
summary-bpm = { $bpm } BPM
summary-arrange-clips = { $count ->
    [one] { $count } clip Arrange
   *[other] { $count } clips Arrange
}
summary-perform-clips = { $count ->
    [one] { $count } clip Perform
   *[other] { $count } clips Perform
}
summary-scenes = { $count ->
    [one] { $count } scène
   *[other] { $count } scènes
}
summary-sections = { $count ->
    [one] { $count } section
   *[other] { $count } sections
}
summary-groups = { $count ->
    [one] { $count } groupe
   *[other] { $count } groupes
}
summary-tracks = { $count ->
    [one] { $count } piste
   *[other] { $count } pistes
}
summary-returns = { $count ->
    [one] { $count } retour
   *[other] { $count } retours
}

## Fenêtre des réglages
settings-title = Réglages
settings-tab-audio = Audio
settings-tab-audio-hint = Le matériel audio de cet ordinateur, jamais enregistré avec un projet.
settings-tab-midi = MIDI
settings-tab-midi-hint = Claviers et contrôleurs, et ce qu'ils pilotent.
settings-tab-project = Projet
settings-tab-project-hint = Comment les projets s'enregistrent et comment les pistes écoutées sont calées.
settings-tab-plugins = Plugins
settings-tab-plugins-hint = Où FONIQ cherche les plugins VST3 et CLAP.
settings-tab-warping = Warping
settings-tab-warping-hint = Comment les sons déposés suivent le tempo du projet.
settings-tab-stems = Stems
settings-tab-stems-hint = Comment Separate Stems découpe un clip, et le modèle qu'il peut utiliser.
settings-tab-perform = Perform
settings-tab-perform-hint = Les touches de l'ordinateur qui jouent les pads de Perform, et leur force.
settings-tab-appearance = Apparence
settings-tab-appearance-hint = L'aspect de FONIQ. Les changements s'appliquent aussitôt et sont gardés pour vous, pas dans le projet.
settings-tab-shortcuts = Raccourcis
settings-tab-shortcuts-hint = Changer les raccourcis du clavier et de la souris.
settings-tab-updates = Mises à jour
settings-tab-updates-hint = Si FONIQ cherche une version plus récente, et ce qu'il a trouvé.

## Réglages : Apparence
appearance-theme = Thème
appearance-theme-hint = Recolore toute l'interface, couleurs des pistes comprises.
appearance-no-user-themes = Aucun thème .vzt pour l'instant. Enregistrez l'aspect actuel ci-dessous, ou déposez des fichiers de thème dans le dossier.
appearance-your-themes = Vos thèmes
appearance-rescan = Rechercher
appearance-theme-name = Nom du thème
appearance-save-theme = Enregistrer l'aspect actuel comme thème
appearance-colour-strength = Intensité des couleurs
appearance-colour-strength-hint = À quel point les couleurs des pistes se voient sur les clips, les en-têtes, le mixeur et Perform.
appearance-interface-scale = Taille de l'interface
appearance-interface-scale-hint = Redimensionne ensemble tous les panneaux, contrôles et polices. Le zoom de la timeline garde son propre réglage.

## Menu Fichier
menu-new-project = Nouveau projet...
menu-open = Ouvrir...
menu-open-backup = Ouvrir une sauvegarde...
menu-recent-projects = Projets récents
menu-clear-recent = Effacer les projets récents
menu-save = Enregistrer
menu-save-dirty = Enregistrer*
menu-save-as = Enregistrer sous...
menu-save-as-template = Enregistrer comme modèle...
menu-settings = Réglages...
menu-about = À propos de FONIQ
menu-missing-files = Fichiers manquants...
menu-export-audio = Exporter l'audio...
menu-export-stems = Exporter les stems...
menu-export-midi = Exporter en MIDI...
menu-export-scenes-midi = Exporter les scènes en MIDI...
menu-export-dawproject = Exporter en DAWproject...
menu-export-format = Format
menu-export-bits = Bits
menu-export-dither = Dither
