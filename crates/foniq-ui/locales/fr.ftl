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

## Réglages : Audio et MIDI
audio-system-default = Périphérique système
audio-running = En marche · { $backend } · { $device }
audio-applying = Application de la configuration…
audio-output-error = Erreur de sortie · { $cause }
audio-driver = Type de pilote
audio-driver-hint = Le système audio utilisé en entrée et en sortie.
audio-device = Périphérique audio
audio-asio-routing = Routage ASIO
audio-asio-routing-hint = Choisissez les enceintes et le casque dans le panneau du pilote. ASIO4ALL l'affiche depuis la zone de notification de Windows pendant qu'il tourne.
audio-output-device = Périphérique de sortie
audio-input-device = Périphérique d'entrée
audio-devices = Périphériques
audio-devices-hint = Relancez la recherche après avoir branché du matériel ; reconnectez pour redémarrer la sortie.
audio-rescan = Rechercher
audio-reconnect = Reconnecter
audio-sample-rate = Fréquence d'échantillonnage
audio-buffer-size = Taille du tampon
audio-buffer-hint = { $ms } ms. Plus petit : réponse plus rapide ; plus grand : plus de marge processeur.
audio-periods = Périodes de sortie
audio-periods-hint = La sortie garde { $ms } ms. 1 répond le plus vite, sans marge ; chaque période de plus ajoute un tampon aux deux.
audio-unbound = aucun
audio-multicore = Traitement multicœur
audio-multicore-hint = Les pistes qui ne dépendent d'aucune autre sont calculées côte à côte sur { $count ->
    [one] { $count } cœur de plus
   *[other] { $count } cœurs de plus
}, en plus du thread audio ; les groupes, les retours et le master suivent. Les exports utilisent toujours tous les cœurs.
audio-loudness = Remettre le loudness à zéro à la lecture
audio-loudness-hint = Relancer la lecture après un arrêt remet à zéro le loudness, la plage et la crête vraie du master. Désactivé, ils continuent jusqu'au clic.
audio-metronome = Volume du métronome
audio-metronome-hint = Marche / arrêt : { $toggle }. Plus fort : { $louder }. Moins fort : { $quieter }. À changer dans Raccourcis.
audio-scan-failed = La recherche de périphériques a échoué · { $error }
audio-missing = absent
audio-unavailable = { $name } est indisponible
audio-no-input = Aucune entrée audio disponible
audio-input-unknown = Capacités d'entrée inconnues
audio-input-channels = { $count ->
    [one] { $count } canal d'entrée disponible
   *[other] { $count } canaux d'entrée disponibles
}
midi-inputs = Entrées MIDI
midi-inputs-hint = Le MIDI externe joue la piste d'instrument armée, sinon la piste sélectionnée. Activez chaque port utilisé ; un appareil activé puis rebranché est repris tout seul.
midi-inputs-on = { $count ->
    [0] Aucune activée
    [one] { $count } entrée activée
   *[other] { $count } entrées activées
}
midi-rescan = Rechercher les ports
midi-disconnect = Tout déconnecter
midi-keyboard = Clavier de l'ordinateur
midi-keyboard-hint = Joue et enregistre les pistes d'instrument d'Arrange : de A à ; pour les notes, Z et X pour l'octave, C et V pour la vélocité. Ctrl+Alt+K l'active ou le coupe.
midi-link = Ableton Link
midi-link-hint = Partage le tempo et la lecture et l'arrêt avec les autres applications Link du réseau.
midi-link-on = { $count ->
    [0] Activé, aucune autre application pour l'instant
    [one] Activé, { $count } autre application
   *[other] Activé, { $count } autres applications
}
midi-mpe = Contrôleur MPE
midi-mpe-hint = Pour un contrôleur qui donne à chaque note son propre canal (Roli Seaboard, Linnstrument, Sensel Morph, Expressive E Osmose, Haken Continuum) : le canal 1 est le maître, les canaux 2 à 16 portent chacun une note, et le bend, la pression et le slide (CC 74) d'un canal n'agissent que sur cette note. La plage de bend doit être celle du contrôleur (48 ou 24). Le synthé intégré suit ; les plugins et l'enregistrement prennent les gestes du canal maître.
midi-overdub = Enregistrement sur des clips
midi-overdub-hint = Superposition : la prise rejoint les notes des clips qu'elle recouvre, leurs boucles étant écrites en entier.
midi-replace-hint = Remplacement : la prise prend la place de ce qu'elle recouvre.
midi-use-replace = Remplacer
midi-use-overdub = Superposer
midi-count-in-bars = { $count ->
    [0] Non
    [one] { $count } mesure
   *[other] { $count } mesures
}
midi-count-in = Décompte avant enregistrement
midi-count-in-hint = Mesures de métronome avant le début d'une prise audio ou MIDI dans Arrange, morceau à l'arrêt. Une prise lancée pendant la lecture commence aussitôt.
midi-offset = Décalage d'enregistrement
midi-offset-hint = { $ms } ms. Augmentez-le si les notes enregistrées arrivent en retard : il compense le délai de votre clavier et de son pilote.
midi-mappings = Assignations MIDI
midi-mappings-hint = Activez l'apprentissage (bouton Map), bougez un fader ou un potard, puis votre contrôleur. Les assignations sont enregistrées dans le projet.
midi-stop-learning = Arrêter l'apprentissage
midi-learn = Apprendre
midi-remove = Retirer
midiout-title = Sorties MIDI
midiout-title-hint = Huit sorties, chacune vers le port de votre choix : synthés matériels, boîte à rythmes, DAW synchronisée. Une piste joue sur l'une d'elles depuis sa ligne ci-dessous.
midiout-none = Aucune
midiout-output = Sortie { $number }
midiout-no-output = Aucune sortie
midiout-clock = Horloge MIDI
midiout-clock-hint = 24 impulsions par temps pendant la lecture, vers les sorties marquées Sync. Suit le tempo, automation comprise.
midiout-transport = Start, Stop et Song Position
midiout-transport-hint = Démarre et arrête le matériel qui suit, et le place quand vous déplacez la tête de lecture.
midiout-off = Non
midiout-mtc = Time code MIDI
midiout-mtc-hint = Time code en quarts d'image depuis le début du morceau, pour le matériel et la vidéo qui le suivent.
midiout-mtc-offset = Décalage { $seconds } s : le time code affiche cette avance sur le début.
midiout-delay = Retard de sortie
midiout-delay-hint = { $ms } ms. Le MIDI part avec le bloc qui le contient ; retardez-le pour l'aligner sur l'audio, qui met un tampon à atteindre les enceintes.
midi-removed-channel = (voie supprimée)

## Menu Édition et aide des zones de travail
area-help-beat-ruler = Règle des temps · cliquez pour déplacer la tête de lecture, glissez la boucle ou glissez pour zoomer, molette pour avancer
area-help-overview = Vue d'ensemble du morceau · glissez pour y déplacer la vue
area-help-time-ruler = Temps du morceau en minutes et secondes
area-help-clip-lane = Voie des Clips · glissez un Clip pour le déplacer, ses bords pour le rogner, son coin inférieur droit pour l'étirer ; clic droit pour son menu
area-help-group-lane = Voie de groupe · les Clips de ses pistes en miniature
area-help-take-lane = Voie de prise · glissez sur une prise pour utiliser ce passage dans le montage
area-help-new-track-lane = Déposez ici un échantillon ou un fichier MIDI pour créer sa piste
area-help-automation-lane = Automation · double-clic ajoute un point, glisser le déplace, Alt-glisser courbe un segment, Ctrl-glisser efface · Maj-glisser en haut crée un Clip : glissez sa barre (Ctrl copie), sa fin pour répéter, clic droit pour supprimer
area-help-waveform = Forme d'onde du Clip · glissez ses repères de départ et de boucle, ses marqueurs Warp et de transitoires ; clic droit pour le reste
area-help-piano-roll = Piano roll · double-clic ajoute une note (en mode Draw un clic ajoute ou retire) · glissez une note pour la déplacer, sa fin pour l'allonger, avec Ctrl pour copier
area-help-velocity-lane = Valeurs des notes · glissez une barre vers le haut ou le bas ; les notes sélectionnées bougent ensemble
area-help-clip-slot = Case de Clip · le triangle lance, le carré arrête la piste, enregistrer, boucle et supprimer apparaissent sous le pointeur · double-clic pour un nouveau Clip ou pour renommer, glisser pour déplacer (Ctrl copie)
area-help-browser-preview = Préécoute · cliquez ou glissez dans la forme d'onde pour écouter à partir de là
area-help-browser-midi = Notes du fichier MIDI sélectionné
area-help-browser-row = Cliquez pour sélectionner, double-cliquez pour charger, glissez sur une piste, un pad ou un appareil
edit-undo = Annuler
edit-redo = Rétablir
edit-copy = Copier
edit-cut = Couper
edit-paste = Coller
edit-duplicate = Dupliquer
edit-toggle-clip-loop = Boucle du Clip
edit-split-selection = Scinder la sélection
edit-join-clips = Joindre les Clips
edit-trim-track-mutes = Rogner selon les pistes muettes
menu-file = Fichier
menu-file-hint = Nouveau, ouvrir, enregistrer et exporter
menu-edit = Édition
menu-edit-hint = Annuler, rétablir, couper, copier et coller

draw-shape-free = Libre
draw-shape-line = Ligne
draw-shape-sine = Sinus
draw-shape-square = Carré
