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

## Settings: Audio and MIDI
audio-system-default = System Default
audio-running = Running · { $backend } · { $device }
audio-applying = Applying configuration…
audio-output-error = Output error · { $cause }
audio-driver = Driver type
audio-driver-hint = The audio system used for input and output.
audio-device = Audio device
audio-asio-routing = ASIO routing
audio-asio-routing-hint = Choose speakers and headphones in the driver's control panel. ASIO4ALL exposes it from the Windows tray while running.
audio-output-device = Output device
audio-input-device = Input device
audio-devices = Devices
audio-devices-hint = Rescan after plugging hardware in; reconnect to restart the output.
audio-rescan = Rescan
audio-reconnect = Reconnect
audio-sample-rate = Sample rate
audio-buffer-size = Buffer size
audio-buffer-hint = { $ms } ms. Lower feels faster; higher leaves more CPU headroom.
audio-periods = Output periods
audio-periods-hint = The output holds { $ms } ms. 1 answers soonest with no margin; each more adds a buffer of both.
audio-unbound = unbound
audio-multicore = Multi-core processing
audio-multicore-hint = Tracks that depend on no other render side by side on { $count ->
    [one] { $count } more core
   *[other] { $count } more cores
} beside the audio thread; groups, returns and the master follow. Exports always use every core.
audio-loudness = Restart loudness on play
audio-loudness-hint = Playing from a stop starts the master's loudness, range and true peak again. Off, they run until clicked.
audio-metronome = Metronome volume
audio-metronome-hint = On / off: { $toggle }. Louder: { $louder }. Quieter: { $quieter }. Change them in Shortcuts.
audio-scan-failed = Device scan failed · { $error }
audio-missing = missing
audio-unavailable = { $name } is unavailable
audio-no-input = No Audio Input available
audio-input-unknown = Input capabilities unavailable
audio-input-channels = { $count ->
    [one] { $count } available input channel
   *[other] { $count } available input channels
}
midi-inputs = MIDI inputs
midi-inputs-hint = External MIDI plays the armed instrument track, or else the selected one. Turn on each port you use; one plugged in later is picked up by itself once enabled.
midi-inputs-on = { $count ->
    [0] None on
    [one] { $count } input on
   *[other] { $count } inputs on
}
midi-rescan = Rescan ports
midi-disconnect = Disconnect all
midi-keyboard = Computer keyboard
midi-keyboard-hint = Plays and records Arrange instrument tracks: A to ; are the keys, Z and X the octave, C and V the velocity. Ctrl+Alt+K switches it.
midi-link = Ableton Link
midi-link-hint = Share the tempo and start and stop with other Link apps on the network.
midi-link-on = { $count ->
    [0] On, no other app yet
    [one] On, { $count } other app
   *[other] On, { $count } other apps
}
midi-mpe = MPE controller
midi-mpe-hint = For a controller that gives each note its own channel (Roli Seaboard, Linnstrument, Sensel Morph, Expressive E Osmose, Haken Continuum): channel 1 is the master, channels 2 to 16 carry one note each, and the bend, pressure and slide (CC 74) of a channel move that note alone. The bend range must match the controller's (48 or 24). The built-in synth follows; plugins and the recording take the master gestures.
midi-overdub = Recording over clips
midi-overdub-hint = Overdub: a take joins the notes of the clips it lands on, their loops written out.
midi-replace-hint = Replace: a take takes the place of what it covers.
midi-use-replace = Use replace
midi-use-overdub = Use overdub
midi-count-in-bars = { $count ->
    [0] Off
    [one] { $count } bar
   *[other] { $count } bars
}
midi-count-in = Recording count-in
midi-count-in-hint = Bars clicked before an audio or MIDI take starts in Arrange, with the song held. A take started while playing begins at once.
midi-offset = Recording offset
midi-offset-hint = { $ms } ms. Raise it if recorded notes land late: it makes up for the delay of your keyboard and its driver.
midi-mappings = MIDI mappings
midi-mappings-hint = Turn on learn (the Map button), move a fader or knob, then move your controller. Mappings are saved in the project.
midi-stop-learning = Stop learning
midi-learn = Learn
midi-remove = Remove
midiout-title = MIDI outputs
midiout-title-hint = Eight outputs, each sent to a port of your choice: hardware synths, a drum machine, a DAW in sync. A track plays on one of them from its row below.
midiout-none = None
midiout-output = Output { $number }
midiout-no-output = No output
midiout-clock = MIDI clock
midiout-clock-hint = 24 pulses per beat while the song plays, to the outputs marked Sync. Follows the tempo, tempo automation included.
midiout-transport = Start, Stop and Song Position
midiout-transport-hint = Starts and stops the gear that follows, and places it when you move the playhead.
midiout-off = Off
midiout-mtc = MIDI time code
midiout-mtc-hint = Quarter-frame time code from the start of the song, for gear and video that chase it.
midiout-mtc-offset = Offset { $seconds } s: the time code reads this much past the start.
midiout-delay = Output delay
midiout-delay-hint = { $ms } ms. MIDI leaves with the block that holds it; delay it to match audio that takes a buffer to reach the speakers.
midi-removed-channel = (removed channel)

## Edit menu and help over the working areas
area-help-beat-ruler = Beat ruler · click to move the playhead, drag the loop brace or drag to zoom, wheel to move along
area-help-overview = Overview of the song · drag to move the view along it
area-help-time-ruler = Time of the song in minutes and seconds
area-help-clip-lane = Clip lane · drag a Clip to move it, its edges to trim, its lower right corner to stretch; right-click for its menu
area-help-group-lane = Group lane · its tracks' Clips in miniature
area-help-take-lane = Take lane · drag across a take to use that part in the comp
area-help-new-track-lane = Drop a sample or a MIDI file here to add a track for it
area-help-automation-lane = Automation · double-click adds a point, drag moves it, Alt-drag bends a segment, Ctrl-drag erases · Shift-drag along the top makes a Clip: drag its bar (Ctrl copies), its end to repeat, right-click to delete
area-help-waveform = Clip waveform · drag its start and loop markers, its Warp and transient markers; right-click for more
area-help-piano-roll = Piano roll · double-click adds a note (in Draw mode a click adds or removes one) · drag a note to move it, its end to resize, with Ctrl to copy
area-help-velocity-lane = Note values · drag a bar up or down to set it; the selected notes move together
area-help-clip-slot = Clip slot · the triangle launches, the square stops the track, record, loop and delete show under the pointer · double-click for a new clip or to rename, drag to move (Ctrl copies)
area-help-browser-preview = Preview · click or drag in the waveform to listen from there
area-help-browser-midi = Notes of the selected MIDI file
area-help-browser-row = Click to select, double-click to load, drag onto a track, a pad or a device
edit-undo = Undo
edit-redo = Redo
edit-copy = Copy
edit-cut = Cut
edit-paste = Paste
edit-duplicate = Duplicate
edit-toggle-clip-loop = Toggle Clip Loop
edit-split-selection = Split Selection
edit-join-clips = Join Clips
edit-trim-track-mutes = Trim Track Mutes
menu-file = File
menu-file-hint = New, open, save and export
menu-edit = Edit
menu-edit-hint = Undo, redo, cut, copy and paste

draw-shape-free = Free
draw-shape-line = Line
draw-shape-sine = Sine
draw-shape-square = Square
