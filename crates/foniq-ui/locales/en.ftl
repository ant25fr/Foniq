# English, the reference. Every key here exists in every other language, with
# the same $variables (a test checks both).

## Settings
settings-language = Language
settings-language-hint = The language of the interface. System follows your computer.

## Welcome screen
welcome-title = Welcome to FONIQ
welcome-close-hint = Close and keep the empty project (Escape)
welcome-new-project = NEW PROJECT
welcome-my-templates = MY TEMPLATES
welcome-my-templates-empty = File, Save as Template keeps the open project here
welcome-recent-projects = RECENT PROJECTS
welcome-recent-empty = No recent projects
welcome-open-project = Open a project...
welcome-open-project-hint = Choose a project file on this computer
welcome-show-at-startup = Show at startup
welcome-esc-closes = Esc closes
welcome-set-default = Set default
welcome-default = Default
welcome-default-hint = The application starts with the default template
welcome-preview = PREVIEW
welcome-preview-idle = Point at a template or a project to see what it holds
welcome-preview-reading = Reading...

## Starting templates
template-empty = Empty
template-empty-description = No track: Perform, ready for Clips
template-beat = Beat
template-beat-description = Drums, bass and keys at 120 BPM, one reverb
template-drum-and-bass = Drum and Bass
template-drum-and-bass-description = Drums, sub, bass and lead at 174 BPM
template-recording = Recording
template-recording-description = Two audio tracks and a reverb
template-live-set = Live set
template-live-set-description = Four instruments and named scenes in Perform

## Project summary
summary-bpm = { $bpm } BPM
summary-arrange-clips = { $count ->
    [one] { $count } Arrange clip
   *[other] { $count } Arrange clips
}
summary-perform-clips = { $count ->
    [one] { $count } Perform clip
   *[other] { $count } Perform clips
}
summary-scenes = { $count ->
    [one] { $count } scene
   *[other] { $count } scenes
}
summary-sections = { $count ->
    [one] { $count } section
   *[other] { $count } sections
}
summary-groups = { $count ->
    [one] { $count } group
   *[other] { $count } groups
}
summary-tracks = { $count ->
    [one] { $count } track
   *[other] { $count } tracks
}
summary-returns = { $count ->
    [one] { $count } return
   *[other] { $count } returns
}

## Settings window
settings-title = Settings
settings-tab-audio = Audio
settings-tab-audio-hint = Audio hardware for this computer, never saved with a project.
settings-tab-midi = MIDI
settings-tab-midi-hint = Keyboards and controllers, and what they move.
settings-tab-project = Project
settings-tab-project-hint = How projects save and how monitored tracks are timed.
settings-tab-plugins = Plugins
settings-tab-plugins-hint = Where FONIQ looks for VST3 and CLAP plugins.
settings-tab-warping = Warping
settings-tab-warping-hint = How dropped samples follow the project tempo.
settings-tab-stems = Stems
settings-tab-stems-hint = How Separate Stems splits a clip, and the model it may use.
settings-tab-perform = Perform
settings-tab-perform-hint = The computer keys that play Perform pads, and how hard they play.
settings-tab-appearance = Appearance
settings-tab-appearance-hint = How FONIQ looks. Changes apply at once and are saved for you, not in the project.
settings-tab-shortcuts = Shortcuts
settings-tab-shortcuts-hint = Rebind the keyboard and mouse shortcuts.
settings-tab-updates = Updates
settings-tab-updates-hint = Whether FONIQ looks for a newer release, and what it found.

## Settings: Appearance
appearance-theme = Theme
appearance-theme-hint = Recolours the whole interface, track colours included.
appearance-no-user-themes = No .vzt themes yet. Save the current look below, or drop theme files in the folder.
appearance-your-themes = Your themes
appearance-rescan = Rescan
appearance-theme-name = Theme name
appearance-save-theme = Save current as theme
appearance-colour-strength = Colour strength
appearance-colour-strength-hint = How strongly track colours show on clips, headers, the mixer and Perform.
appearance-interface-scale = Interface scale
appearance-interface-scale-hint = Resizes every panel, control and font together. Timeline zoom keeps its own setting.

## File menu
menu-new-project = New Project...
menu-open = Open...
menu-open-backup = Open Backup...
menu-recent-projects = Recent Projects
menu-clear-recent = Clear Recent Projects
menu-save = Save
menu-save-dirty = Save*
menu-save-as = Save As...
menu-save-as-template = Save as Template...
menu-settings = Settings...
menu-about = About FONIQ
menu-missing-files = Missing Files...
menu-export-audio = Export Audio...
menu-export-stems = Export Stems...
menu-export-midi = Export MIDI...
menu-export-scenes-midi = Export Scenes as MIDI...
menu-export-dawproject = Export DAWproject...
menu-export-format = Format
menu-export-bits = Bits
menu-export-dither = Dither
