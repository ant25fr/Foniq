# foniq architecture

How foniq is put together and why. For build instructions and the feature
list, see the [README](../README.md).

## The big picture

foniq is two real-time worlds connected by lock-free queues. The UI thread
(iced) never blocks the audio thread, and the audio thread never allocates,
locks, or does I/O. Everything slow (file decode, plugin loading, network,
plugin scanning) happens on background threads or in subprocesses and reports
back through channels.

```mermaid
flowchart LR
    subgraph UI["UI thread (iced)"]
        APP["App: message router"]
        DOM["Domain modules<br/>transport / arrangement / perform / piano roll<br/>devices / browser / project / view"]
        APP --> DOM
    end

    subgraph AUDIO["Audio thread (cpal callback)"]
        ENG["Engine: mixer, transport,<br/>instruments, effects"]
    end

    subgraph BG["Background"]
        DEC["Decode + warp tasks<br/>(symphonia, Signalsmith)"]
        LOAD["Plugin loader thread<br/>(dlopen VST3/CLAP)"]
        SCAN["foniq-plugin-scan<br/>(sandbox subprocess)"]
    end

    DOM -- "EngineCommand<br/>(rtrb ring buffer)" --> ENG
    ENG -- "EngineEvent<br/>(rtrb ring buffer)" --> APP
    APP <--> DEC
    APP <--> LOAD
    LOAD -.-> SCAN
    ENG --> OUT(("audio out"))
```

The UI polls the engine event ring at 60 fps (an iced subscription tick) and
pumps background services in the same tick: finished plugin loads, plugin GUI
run loops, and the legacy MIDI input. Computer-key Perform input instead enters
through iced's keyboard event subscription and is timestamped and dispatched
without waiting for that tick.

## Crate map

| Crate | Purpose |
|-------|---------|
| `foniq-core` | Shared types: tracks, clips, MIDI, IDs |
| `foniq-engine` | Real-time audio engine (lock-free, allocation-free callback) |
| `foniq-audio-io` | Device I/O via cpal, realtime thread priority |
| `foniq-dsp` | Effects and time-stretching |
| `foniq-instruments` | Built-in synth, sampler, drum rack |
| `foniq-plugin-host` | VST3 and CLAP hosting, sandboxed scanning |
| `foniq-project` | Project file format (JSON) |
| `foniq-ui` | The app: iced GUI, domain modules, services |

The layers are checked by `scripts/check_layers.py` (CI job `layers`). The
real-time engine depends only on `foniq-core`, `foniq-dsp` and
`foniq-instruments`: never on the UI, the plugin host or the project format.
Session logic (undo history, commands from the UI) lives in `foniq-ui`; the
engine only receives `EngineCommand`s through the lock-free ring.

## The UI: domains and one router

The UI follows the Elm architecture (iced's native model) with one twist:
instead of a single giant `update`, state and logic are split into **domain
modules** under `crates/foniq-ui/src/domains/`. Each domain owns:

- a **state slice** (for example `ArrangementState` holds Arrange Timeline
  Content and editor selection), stored on the app state
- a **message enum** (`ArrangementMsg`, `TransportMsg`, ...) describing
  everything that can happen to it
- an **update function** that can only touch its own slice, plus three narrow
  interfaces described below

```mermaid
flowchart TD
    W["Widget / keyboard / engine event"] -- "Message" --> R["Router<br/>app/update.rs"]
    R -- "domain message" --> U["Domain update<br/>e.g. ArrangementState::update"]
    C["Ctx: read-only facts from<br/>other domains"] --> U
    U -- "EngineCommand" --> E["EngineHandle<br/>(injected interface)"]
    U -- "Action: cross-domain<br/>effects" --> A["apply_*_action<br/>in the router"]
    A -- "may dispatch<br/>further messages" --> R
```

The three interfaces that keep domains honest:

1. **`EngineHandle`** — the one way to talk to the audio engine. A trait, so
   tests inject a recorder and assert on the exact commands a message
   produced. Production wraps the real ring buffer.
2. **`Ctx` structs** — read-only facts a domain needs from outside (the
   playhead position, samples per beat). Computed by the router per message.
3. **`Action` structs** — effects a domain cannot perform itself (close a
   plugin window, set the status bar, mark the project dirty). Returned from
   `update`, executed by the router.

Because domains never touch iced, the GUI, or the real engine, they are unit
tested directly: construct a state, feed it messages, assert on the state,
the returned action, and the recorded engine commands.

Anything asynchronous (file dialogs, decoding, saving, bounce renders) stays
in the router layer as iced Tasks in topic modules under
`crates/foniq-ui/src/app/`; the results come back as messages and the state
math happens in the domains. Replaceable router work uses one `TrackedRequest`
lifecycle for monotonic tokens, stale-result rejection, cancellation, optional
iced task abortion, and abort-on-drop. Remote import, Remote materialization,
Browser import preparation, Remote catalog refresh, and Section residency keep
separate tracker instances but do not duplicate request IDs, generations, or
abort handles.

Application menus and the Arrange context menu also use explicit router
events. Their overlay backdrops emit dismissal, Escape targets the topmost
visible menu, and a menu-item event dispatches its command before closing its
origin overlay. Ordinary application messages never participate in menu
lifecycle, so engine ticks, metering, catalog work, and future message variants
cannot dismiss a menu accidentally. Buttons remain native iced controls for
focus and keyboard activation; device and plug-in menus retain their separate
domain-owned lifecycles.

Perform follows the same boundary. `PerformState` owns runtime-only mode, bank,
selection, and editor-focus state alongside an `Arc<SectionStore>` that enters
project persistence and undo. Each Section owns its properties and an
independent `ArrangementTimeline` keyed by the same shared Project `TrackId`s;
duplicating a Section remints every editable content identity while immutable
decoded audio remains shared. `PerformMsg` changes that slice through the
router and `EngineHandle`. A Section launch returns a semantic action; the
router prepares the complete playback source on a cancellable background task,
then sends only the resident owner and launch policy to the engine. A newer
launch cancels and invalidates stale residency work without coupling the
Perform interaction slice to engine storage. Perform is a sibling of Arrange
and Mix in the shared shell, and all three retain their
interaction state when producers switch between them. Track Mute pad slots
retain stable `TrackId` assignments across
track additions and deletions. A pad press resolves inside Perform to a narrow
mute request; the router applies that request to the one project-owned mute
field used by Arrange and Mix instead of storing a second Perform value.

Perform input adapters resolve physical controls before mode semantics. The
computer-key adapter maps physical key codes through the global
`PerformInputMapping`, suppresses auto-repeat, pairs releases with the original
press, and emits a timestamped `PadGesture` containing Pad Position, state,
optional velocity, and source identity. The domain consumes the gesture
synchronously to mirror pressed state in the Pad Surface. Instrument mode also
resolves the project-wide selected Track through the playable MIDI Project
Track filter and sends paired live note commands through `EngineHandle`,
without deriving input from rendered state or the 60 fps engine-event pump.
Each held key remembers its original Track and pitch so target changes, mode
changes, and Section transitions cannot redirect its note-off. The Shift target
overlay and on-screen selector update the same selection used by the Section
overview, while per-mode target banks remain runtime interaction state.
Window focus loss drains all held computer keys through matching note-offs and
clears the Shift overlay so OS-level focus changes cannot leave a note sounding.
Keys on the hardware MIDI input likewise remember the Track each press played,
so selecting another Track cannot redirect or drop the release.
Widget-captured presses are not forwarded, so text fields suppress pad input.
The mapping and fixed computer-key velocity (default 100) persist in the user's
`ui.json` settings and are absent from the project document and undo snapshots.

Instrument Pad Gestures resolve through one live note-transform boundary before
they become paired engine note commands. Full Level supplies the effective
velocity there for every input adapter. A 16 Levels Assignment combines one
remembered source pitch, one generic sixteen-step range, and a data descriptor
whose apply function owns either pitch or velocity; adding a future parameter
does not add branches to Pad Surface semantics. The held-note record retains the
resolved Track and pitch, so changing a range, assignment, or Instrument Target
cannot redirect its eventual note-off. These controls and their source memory
are runtime performance state rather than project content.

Instrument Note Repeat crosses the same input boundary without introducing a
UI clock. Holding `N` or a future mapped control, or enabling the on-screen
latch, starts fixed-capacity repeat voices in the audio engine after the source
note has sounded. The engine schedules straight and triplet subdivisions on its
sample clock, accepts rate changes without an immediate retrigger, and emits
`NoteRepeated` events with both the audible sample timestamp and its canonical
straight-clock timestamp. Pad release owns the matching stop and note-off even
when the latch remains enabled.

Section Record keeps its destination fixed when it is armed: the engine-owned
playing Section and the then-current Instrument Target. From stopped transport,
the router prepares the selected Section off the audio thread and transfers the
resident owner with an Off/one-bar/two-bar count-in. During playback the engine
arms at the next local Section bar without restarting it. `SectionRecordArmed`,
`SectionRecordStarted`, monitored note, repeated-note, and stop events all carry
engine sample timestamps; the 60 fps UI tick never supplies recorded timing.
The UI collects one runtime session, applies Overdub or the first crossed
Replace span on stop, and writes full-Section MIDI clips grouped by Groove Grid.
Free notes bake their selected input quantization while preserving performed
duration and keep Groove Grid Off. `1/8` and `1/16` Note Repeat stores the
canonical straight position with its matching Groove Grid, so playback applies
live Swing once and later Swing edits remain effective.

Capture into Arrange is a separate runtime log over the Perform clock. The
engine owns two explicit clock domains: the canonical Arrange cursor advances
only while Arrange renders, while a zero-based monotonic Perform clock advances
during Section playback and stopped-start count-in. Section queue, Record,
Note Repeat, monitored input, Track Mute, and Capture events use the latter.
While Clips play, instruments and effects also hear it as their song position,
delayed by their compensated input latency, so a Clip loop never restarts a
tempo-synced device; Clip content and Clip automation keep the Clip's own clock.
`PlaybackPosition` therefore always means Arrange cursor;
`PerformancePosition` is the independent value shown as Performance time.
`PerformanceCaptureStarted`, `SectionTransitioned`, and
`PerformanceCaptureStopped` report exact effective samples, including a
transition that splits an audio callback and a Capture begun partway through an
already-playing Section. The UI snapshots each canonical Section timeline at
the boundary where it becomes audible. On stop, it flattens those snapshots
across Section loop passes into newly identified Arrange audio and MIDI clips,
offset from the fixed Arrange cursor captured at session start. Elapsed Perform
time is mapped onto that destination, so rehearsal and Section loops cannot
move it. The copied clips
share only immutable decoded audio; they retain no Section identity or mutable
reference, so later Section edits and launches cannot rewrite Arrange.

Capture treats every Project Track controlled by Perform as punch-replace,
including tracks that produced silence. At the confirmed stop boundary it
removes the recorded interval, preserves and splits material on either side,
and pins existing automation values at both edges before inserting captured
content. The still-open transaction therefore covers the whole replacement as
one undo step. Track Mute events join the Capture log at their engine-effective
samples and materialize as `track_mute` step points with a closing point that
restores the pre-take manual state.

Live Instrument input and pointer automation join that same engine-timestamped
Capture log. Free notes retain their audible onset, velocity, and duration with
Groove Grid Off; Note Repeat retains the canonical straight-clock onset and
matching Groove Grid so Track Swing is applied exactly once. Notes already held
at the Capture boundary are excluded, open notes truncate at stop, and live
notes remain independent from coincident Section notes and Section Record's
quantized copy. A resident Section source refresh reports both its exact
Perform timestamp and local Section playhead so Capture can close the old span
and re-snapshot the newly audible source without rewriting earlier passes.

On Perform-controlled Project Tracks, the resident Section automation is the
baseline while a pointer gesture temporarily owns its target. The audio thread
stores active target ownership in fixed-capacity channel-strip state, so
automation evaluation cannot overwrite gain, pan, Track Swing, or device
parameters during the gesture. Gesture events carry effective values and
sample timestamps back to Capture; materialization thins each curve, pins the
copied baseline around the gesture, and writes an immediate yield-back step on
release. Transport Stop ends active ownership before closing Capture. Arrange
automation remains suspended for those resident tracks and stays active on
tracks outside Perform. Project Swing has no control in the interface, so it
cannot change during a Capture session.

The project document persists the immutable `mpc_2000xl_v1` Groove Profile,
Project Swing, and optional Project Track Swing offsets as canonical project
data and undo state. Swing uses the profile's native `50..75%` long/short pair
ratio and the Project Track offset adds percentage points before clamping to
that range. Generated `1/8` and `1/16` events resolve on the profile's 96 PPQN
clock; `1/4`, `1/32`, and triplet rates remain exact. MIDI clips opt into the
same live transform with a persisted `Off | 1/8 | 1/16` Groove Grid; `Off` is
the legacy and new-clip default. The render scheduler maps both endpoints
through a monotonic pair shape whose midpoint is the same 96 PPQN Swing tick,
so stored beat positions remain canonical and free human timing needs no
tolerance heuristic. Swing is latched at each clip-local pair boundary, applied
at the shared Arrange/Section event read, and never baked into prepared Section
content. Shortened sources drop mapped onsets beyond their boundary, and mapped
note-offs are clamped to the next same-pitch onset.
While transport plays, the first repeated hit comes from the active musical
grid and an Immediate Section transition establishes a new grid origin. FONIQ
deliberately extends MPC Note Repeat to stopped transport: the first pad sounds
immediately as step zero, later pads share that anchor, and the anchor clears
when the final repeated pad stops. Tempo and rate changes reschedule future hits
without changing the anchor. Swing and Project Track offset edits preserve the
scheduled in-flight pair and become audible when the next pair begins.

Swing UI uses two views of that same model rather than introducing a third
value: Project Swing is only loaded and saved (straight in a new project),
while contextual Target Swing shows the selected MIDI Project Track's effective ratio and its optional
Project-relative offset. `FOLLOW` removes the manual offset. A persisted
`track_swing_offset` automation lane stores that relative offset normalized
from `-25..+25` percentage points; while a lane has a value it takes precedence
over the manual offset and the Target control is read-only and marked `AUTO`.
Automation is evaluated at the existing render-block boundary, then the Groove
scheduler latches the effective result for each musical pair. Consequently a
change cannot retime an in-flight pair, and both Note Repeat and opted-in clips
adopt it at their next pair boundary.

Track Swing is not owned by the Perform workspace. The Instrument rail edits
the current Instrument Target, while the shared Arrange/Section Clip inspector
edits the selected MIDI clip's parent Project Track through the same explicit
Track identity. The inspector presents the relationship as one unit: Track
Swing supplies the effective amount, and `OFF | 1/8 | 1/16` decides whether and
on which grid that individual clip follows it. With no MIDI clip selected, the
Track control remains available but clip application is withheld.

Track Mute Pad Gestures use a global `Immediate | 1 Beat | 1 Bar` interaction
preference; `Immediate` is the compatibility default and stopped transport
always applies directly. During playback the UI sends the requested state and
quantization without mutating the Project Track. Each shared engine channel
holds at most one allocation-free pending change, resolves its musical boundary
from the active engine clock, and splits rendering at that exact sample. A
second pre-boundary gesture cancels it. Queue, cancellation, and effective
events mirror pending UI state, while only `EngineEvent::TrackMuteChanged`
updates the Project Track, opens the undo step, and enters an active Capture
log. The pending state survives Section transitions because Track Mute remains
live Perform state rather than Section content.

`track_mute` automation is stepped: it imposes nothing before its first point
and changes state at exact in-buffer sample boundaries. Both manual and
automated mute feed one post-effects, pre-send anti-click ramp, so playback
gates tails exactly like the performed mute.

Automation overrides live beside evaluation in the shared `EngineTrack`
channel strip. A manual mixer or Perform-pad mute on a track with a mute lane
sets the Track Mute override; the manual value remains authoritative until the
producer uses the visible `RE-ENABLE` affordance. The command/event protocol is
parameter-shaped rather than mute-specific so gain and pan can adopt the same
ownership later without introducing a second override model. Override state is
runtime UI/engine state and is not persisted.

## Project Tracks and timeline content

### Clip Project prototype

The prototype branch adds a project-owned `PerformLayout`: Sections or Clips.
New Project chooses it once; opening an existing project restores it. Missing
layout fields default to Sections. The Instrument and Track Mutes modes are
no longer reachable from the header or F1 to F3 (removed on request); their
code remains behind `PerformMode` and is not shown.

Clip Projects own a separate `ClipStore`, keyed by stable Clip identities with
Project Track and row coordinates. No Section is created to represent a Clip
slot. Each slot supplies local content to the existing Timeline Editor;
`PerformState` resolves the selected source at the application boundary.
Arrange, Section and Clip sources share editing operations while only Arrange
edits directly update Arrange playback. Background editor results retain their
`TimelineLocation`, including the independent `LauncherClip` location.

The Clip store participates in copy-on-write Undo snapshots and the Project
document's common timeline traversal for media collection, hydration and ID
discovery. Clip Project containers use document version 2 inside the unchanged
SQLite container schema. Section Projects keep document version 1. Earlier
builds reject version 2 instead of silently discarding unfamiliar Clip data.
Clip projects can only be saved as `.foniq`; legacy Clip JSON remains readable
for migration, but saving it requires Save As to a container.

Clip Projects support independent Audio/MIDI playback and Capture. Each engine
Track holds its own resident Clip source, local playhead and replaceable launch
queue. Row actions transfer one prepared batch, so every Track uses the same
engine-owned musical boundary. The renderer splits callbacks at launch, stop
and loop boundaries, then feeds each local source through the existing shared
channel strip. Empty and stopped Tracks still render live instruments and
effect tails without falling back to Arrange content. Prepared owners return
through events for disposal on the UI thread.

The 16 physical grid keys toggle addressed Clips. Pressing a playing or queued
Clip again stops its Track; an empty cell also stops the Track. Requested queue
state updates immediately so quick repeat presses toggle the latest intent. Alt plus any grid key launches its row across all Project Tracks,
including columns outside the keyboard window. Empty row slots stop their
Tracks. The prototype uses one-bar quantization; the first launch starts
immediately. Launches and toggle stops take effect at the next boundary.
F5 toggles Capture. Space starts a silent Perform clock or stops playback and
finishes the take. Clips follow a change of tempo while they play: the engine
rescales every Perform-clock position so that it keeps its musical time
(`engine_clip_tempo`). Sections, Clip takes and Capture hold their tempo.

Capture snapshots the exact source associated with each engine transition,
including independent local offsets when recording starts mid-loop. Per-Track
spans feed the existing timeline-window materializer, producing independent
Arrange clips and preserving silence, live notes, mutes and mixer automation.
A completed take remains one Undo transaction. This does not create or derive
Sections. Runtime Clip playheads, queues and editor selection are not persisted.
Committed Clip edits refresh matching active and queued sources at the next
engine callback, preserving local playheads and queued launch boundaries. The
application compares canonical Clip timelines after each message, so shared
editor gestures, background audio results and Clip-only undo use one update
path. Clip-only undo keeps the existing channel strips and devices resident.
Changed MIDI schedules release their old voices; unaffected pitches keep
sustaining. Each refresh acknowledges an immutable source version and local
offset for Capture. Direct recording retains its separate preview updates.
Cell Loop/One-shot changes use the same live edit path.
Track colours identify column names and musical thumbnails. MIDI thumbnails
use the editor's loop-aware note occurrences; audio thumbnails use the shared
waveform peak cache. The canvas retains its source timeline so copy-on-write
edits invalidate cached geometry, including asynchronous media hydration.
Keyboard labels identify the controller window.
The Clip grid uses black backgrounds and continuous dividers while retaining
track-coloured MIDI and waveform previews. Cell controls use the shared native
icon helper: play/stop, record, Loop/One-shot, and delete. Empty cell clicks stop
the Track; double-click creates a MIDI part or imports audio. The play control
and keyboard share one toggle policy, while delete remains Undo-aware.
Track and Clip names edit in place on double-click and commit on click-away.
Arrow keys remain grid navigation while the piano roll is open. This is an
intentional keyboard-first prototype choice: producers can edit notes with the
pointer without losing the movable 4-by-4 launch window. It retains the agreed
Clip bindings through dogfooding; note nudging by arrow keys remains available
in Section projects. Clicking in the Browser gives its
Results the arrow keys for selection and audition; clicking outside returns
navigation to the workspace. Playing Clips
show a progress line in the grid and their shared Audio/MIDI inspector.
The former Instrument and Track Mutes pad docks are no longer reachable.
Arrange's lower pane (`ViewState::arrange_lower`, kept in `ui.json`) is the
detail card, the mixing console or nothing, chosen by the two buttons beside
the help in the status bar.
Full screen (the bar's last button, or F11) is not kept: `ViewMsg::ToggleFullscreen`
asks the app to read the window's mode and set the other one, and
`ViewMsg::FullscreenChanged` stores the result in `ViewState::fullscreen`.
Duplicate creates a new slot on the same Track. Whole-clip clipboard, slicing,
and operations that create multitrack or multi-clip slot content are deferred;
the current router rejects those operations to preserve one part per slot.

### Direct Clip recording

Each cell has its own record control. A second press finishes at the next bar
and leaves playback running; transport Stop finishes immediately. There is no
F4 binding for Clip recording. New cells offer free length or a defined 1, 2, 4,
8 or 16 bar loop. Defined loops continue recording across passes until stopped.
Existing cells record across their current length. MIDI offers Replace and
Overdub; audio replaces each crossed portion of the loop, without layering.
Each completed take is one Undo transaction. Capture into Arrange and direct
Clip recording are separate takes and cannot run simultaneously.

`LoopRecordState<T>` shares note pairing, quantization, count-in settings and
held-note handling between the existing Section coordinator and Clip recording.
Clip passes use the same recorder with Clip identities. A MIDI cell remains one
editable part: its Pocket grid applies to overdubbed notes; an empty part adopts
the first recorded grid. Audio reuses the input bridge, source routing, live
peak preview, WAV finalizer and media staging. Its monotonic output-clock stamp
lets the finalizer remove count-in frames and callback tail samples precisely.
The Clip renderer passes live input and resampling buffers through its normal
channel strip at every boundary. Sections retain their recording controls and
layout.

Cells default to Loop. The cell's repeat/one-shot icon changes the same loop property
used by its shared editor and saved timeline. One-shot playback stops at the
clip end. Recording into an existing one-shot cycles for the take and preserves
its saved playback mode when recording finishes.

Recorded Clip audio is embedded in `.foniq` containers. Clip projects cannot be
saved as legacy JSON because older readers would silently discard their slots.
Legacy Section projects still preserve generated media in a sibling directory.

Clip settings and start/stop decisions use the Perform action pipeline. The
Clip take state owns pass advancement, typed note input, and preview revisions;
unchanged ticks do not prepare new engine sources. Held notes, crossed Replace
notes, loop passes and free-length growth still publish when content changes.
Engine events are consumed in order so a recording-start acknowledgement is
applied before note input from that same callback. Cancellation always clears
the engine take and stops its Track, including cancellation during count-in.
Audio arming waits for the bridge's first captured output-clock block before
sending the engine command. The bridge stamps that block where it captures
samples, preventing count-in-off starts from losing one buffer to an arm race.

### Shared content ownership

Project Tracks exist once per project. `ProjectTracksState` owns their stable
`TrackId`, channel name/type, instruments, effects, routing, sends, and mixer
state. Arrange does not own or duplicate those channels.

`TimelineContent` is the separate musical-content store keyed by shared
`TrackId`. Each `TrackTimelineContent` contains only the audio clips, note
clips, and automation associated with that Project Track in one timeline.
Track order is therefore independent from timeline storage, and a timeline
edit cannot clone instruments, effects, routing, or mixer state. Arrange owns
one `TimelineContent`, while every Perform Section owns another store with the
same shape and shared Project `TrackId`s.

`TimelineEditorState` is the shared editing boundary around that content. It
owns clip/note selection, time selection, and other timeline-local interaction
state; clip operations, piano-roll editing, automation editing, and timeline
view behavior receive this already-resolved target. `AppState` owns one runtime
Clip clipboard shared by Arrange and every Section editor. The application
resolves clipboard shortcuts and the paste playhead from the focused editor,
then supplies both at the editor boundary. The earliest clipboard Clip anchors
at that playhead and all other musical and Track offsets remain relative.
Arrange uses its transport edit cursor; the runtime Section editor remembers
an independent edit cursor per Section across selection changes and canonical
reloads, so selected and playing Sections cannot redirect one another.
`ArrangementState` is a thin adapter that retains Arrange's Project
Track/channel controls and implements `TimelineEditorAdapter` to resolve its
editor. The editor never asks which workspace is active and contains no
`Arrange | Section` branch.

The selected Perform Section provides the editor adapter through a
runtime-only `SectionTimelineEditor`. Selecting a Section resolves its
persisted Timeline Content into the adapter while preserving the project-wide
Project Track selection; clip and piano-roll selection remain local to the
resolved Section editor. The adapter also retains an independent runtime-only
`TimelineViewport` and edit cursor for every Section. Section ruler, minimap,
clip lanes, automation, recording preview, edit cursor, and engine-owned
playback playhead all resolve through that viewport; edit and playback markers
remain distinct. The ruler and minimap sit outside the vertically scrolling
Track body. Every edit commits the adapter's copy-on-write
Timeline Content back into the selected Section store for undo and project
persistence. Section authoring still uses a discarding engine handle so edits
to a selected, non-playing Section cannot mutate either resident audio source;
a launch prepares a fresh resident adapter from canonical Section content.

Every horizontal editor surface uses `TimelineGeometry` for beat-to-pixel,
pixel-to-beat, fitted viewport, visible-range, and beat-width conversions.
Ruler, clip lanes, automation, piano roll, minimap, drag/drop, and auto-scroll
therefore share one geometry implementation even when they use different
resolved scales. Clip gestures compensate for viewport motion, while one
tick-driven edge-zone policy scrolls only the active Arrange or Section
viewport at a bounded musical rate. A generic conformance harness currently
runs against the Arrange adapter and is reusable unchanged by the Section
adapter.

`SnapTargets` (`timeline_snap.rs`) is the one snap layer above that geometry.
Each timeline builds its targets once per view (`for_arrangement`,
`for_section`): the grid, every Clip edge, the time selection, and that
timeline's markers. Clicks, Clip moves and edge drags, fades and loop brace
drags all ask it where they land, so a magnet within its radius beats the
grid everywhere, Alt bypasses every target, and an edge drag never leaves a
span shorter than `SHORTEST_LENGTH_BEATS`.

```mermaid
flowchart LR
    PT["ProjectTracksState<br/>TrackId + channel/devices/mixer"]
    AA["ArrangementState<br/>thin adapter + channel controls"]
    TE["TimelineEditorState<br/>selection + resolved TimelineContent"]
    SS["SectionStore<br/>Section → TimelineContent"]
    SE["SectionTimelineEditor<br/>second editor adapter"]
    TG["TimelineGeometry<br/>one beat/pixel layer"]
    PT -- "shared TrackId" --> TE
    PT -- "shared TrackId" --> SS
    SS -- "selected content" --> SE
    AA -- "resolves once" --> TE
    TG --> TE
```

Undo snapshots retain the Project Track store, Arrange Timeline Content, and
Section store as separate `Arc` values. Copy-on-write happens only in the store
being edited. Meters, decoded device media, waveform/runtime caches, and UI
selection are UI runtime state; they are not fields of persisted timeline
content.

`UndoHistory` also owns the single open `ProjectTransaction`. Beginning a
transaction retains those same `Arc`-shared canonical stores, edits continue
through their existing domain boundaries, and commit adds the pre-edit state as
exactly one undo step. Abandon returns that state for rollback without changing
history. Transactions do not nest: a multi-store operation encountered inside
an existing recording transaction participates in the outer transaction.
Project Track deletion removes the shared identity from Project Tracks,
Arrange, and every Section before committing one step. Section Record is the
long-lived consumer: it opens before residency/arming and commits the complete
Overdub or Replace session on the engine-confirmed stop as one undo step.
Editor selections, meters, decoded/runtime caches, and live plugin pointers are
outside the transaction snapshot and are neither cloned nor restored.
Capture opens the same transaction before requesting its engine start boundary,
then marks one edit and commits only after the engine-confirmed stop has
materialized independent Arrange content and replaced the controlled interval.
A session that has neither captured content nor anything to replace abandons
the transaction, while undo/redo replays the complete captured Arrangement as
one project step.

## The audio engine

The engine lives on the cpal audio callback. Its rules:

- **No allocation, no locks, no I/O** in the callback, ever.
- All mutations arrive as `EngineCommand` values through the ring buffer and
  are drained at the start of each callback.
- Transport commands (Play, Stop, Seek, loop changes) travel on their own
  transport ring. A content edit waiting for storage pauses the main ring, but
  a transport command overtakes it and the content and channel edits queued
  behind it (`EngineCommand::transport_may_overtake`). Each one is stamped
  with the number of other commands sent before it, such as tempo, Section or
  Capture commands, and waits for those.
- A note clip is sent as one prepared insertion that carries all its notes;
  `AddNote` is for single edits.
- A clip drag is heard as it moves, so each drag step is an in-place edit of
  the resident clip (`MoveClip`, `SetClipBounds`, `MoveNoteClip`,
  `SetNoteClipBounds`) and never re-adds it. A cross-lane drop re-inserts the
  clip with storage for the target lane's clips, so it lands in the next
  callback. While the main ring is full, a waiting edit of the same kind and
  clip is overwritten instead of queued, so only the latest position waits.
  `MoveNoteClip` and `SetNoteClipBounds` release only the notes that clip
  started and no longer holds under the playhead; the track remembers which
  clip started each sounding pitch. A held live key owns its pitch over Clip
  notes, so a Clip being recorded neither restarts nor cuts the note it plays
  back, and the pitch returns to the Clip at its next note-on. Transport stop
  and Clip edits leave a held key sounding, since its voice is no longer the
  Clip's to release.
- Arrange playback stops on its own only when the playhead reaches the song
  end; a playhead already past it keeps going. Undo and Capture wrap the
  content they re-add in `BeginContentRebuild`/`EndContentRebuild`, and the
  song end does not stop playback in between, so a song that is briefly
  shorter while it is rebuilt never stops or moves the playhead.
- The UI's `PlaybackPhase` follows the engine's `PlaybackStarted` and
  `PlaybackStopped` events; an unconfirmed Play or Stop is `Starting` or
  `Stopping`. Every stop reports `PlaybackStopped`, including the one at the
  song end.
- Arrange keeps a play-start marker, placed by clicking the timeline or ruler
  and drawn on the ruler. Stop returns the playhead to it, Stop while stopped
  (or Home) moves it to the song start, and a stop at the song end returns
  there too. Shift+Space plays from where playback last stopped. Perform's
  Stop leaves the Arrange cursor alone.
- Everything the engine needs (decoded audio, plugin instances, note data) is
  handed to it fully constructed; `Arc<DecodedAudio>` shares immutable sample
  data with the UI without copying.
- Resources that must be destroyed RT-safely (plugin instances) are handed
  *back* to the UI thread as `EngineEvent::Dispose*` events rather than
  dropped in the callback.

Signal flow per callback:

```mermaid
flowchart LR
    subgraph TRACKS["per track"]
        AC["audio clips render<br/>(position, loop, warp geometry)"] --> FX["effect chain"]
        SY["instrument renders<br/>note events"] --> FX
        FX --> GP["gain / pan"]
    end
    GP --> MIX["master sum"] --> MET["metering"] --> OUT(("device output"))
    MET -- "peaks, position" --> EV["EngineEvent ring"]
```

Hardware input is opened on demand when an Audio Track is armed or its input
monitor is On. The cpal input callback writes routed mono or stereo frames to a
bounded single-producer/single-consumer ring. The output callback is the only
consumer, so the output device remains the clock for both monitoring and
recording. It injects those frames into exactly one target `EngineTrack` before
that track's effects, mute, gain/pan, sends, and master mix. Browser audition
uses a separate path and cannot enter a recording.

```mermaid
flowchart LR
    IN(("device input")) --> IC["cpal input callback"]
    IC -->|"bounded stereo ring"| OC["output callback"]
    OC -->|"live input"| TR["armed EngineTrack<br/>effects + mixer"]
    OC -->|"recorded-frame ring"| UI["UI recording session"]
    UI -->|"background WAV encode"| ST["staged Project Media"]
    ST --> CL["Arrange audio clip<br/>one undo step"]
```

The first output callback after Record latches the exact Arrange sample
position. The UI never estimates the take boundary from its 60 fps tick. It
drains recorded frames off the real-time thread, encodes the completed take on
a background thread, stages it in Project Media, and only then inserts the
canonical clip. Device loss abandons the open project transaction, leaving no
partial clip; bounded-buffer overflow stops capture and offers the valid prefix
as a visibly warned take. Input route and monitoring mode are project state;
audio backend, soundcard selection, sample rate, and buffer size remain global
application settings. The same selected backend opens input and output:
CoreAudio on macOS, ALSA on Linux, and selectable WASAPI or ASIO on Windows.
On ALSA the chosen buffer size is one period of a two-period ring
(`output_ring_frames`): cpal takes the whole ring's size, and a sound server
pulling its own period out of a single one left the callback too little time.
WASAPI and ASIO keep separate remembered device targets, so trying another
driver type does not overwrite a producer's established routing.
ASIO presents one driver choice for both directions rather than allowing an
invalid pair of independent ASIO drivers. Because ASIO permits only one loaded
driver, a driver-to-driver switch releases the live stream, tries the requested
configuration and its driver defaults, then reopens the exact previous
configuration if both attempts fail. Settings always report the stream which
is actually running. Windows CI and release builds set `CPAL_ASIO_DIR` to a
checksum-verified SDK cache before Cargo runs, so `asio-sys` never performs its
own mutable build-time download in distributed builds. Local Windows builds
must run `scripts/setup_asio_sdk.ps1` in the same PowerShell session before
Cargo, as documented in the README.

That exact position is the output-clock boundary, not calibrated acoustic
alignment. V1 does not measure input/output round-trip latency or continuously
resample independently clocked devices, so recorded audio may land late by the
hardware latency. Input underruns are counted and surfaced as silence-substituted
frames; overflow stops capture and salvages the valid prefix with a warning.
Measured round-trip compensation and cross-device drift correction remain a
later recording-depth slice.

Completed takes are accumulated in RAM and encoded directly to WAV bytes on a
background thread before staging. This avoids real-time file I/O and the former
temporary-file/read-back copy, but very long takes still scale linearly in
memory. Streaming long-form capture into a recoverable project-owned staging
file is a future durability optimisation.

Live **Resample** reuses that recording lifecycle without opening hardware
Audio Input. An Audio Track may persistently choose one playable MIDI/
instrument Project Track as its input. The output callback gives the engine a
preallocated scratch slice, and the ordinary channel renderer copies only the
selected source Track's direct output into it after the instrument, insert
effects, mute envelope, automated/manual gain, and pan have run. The callback
then feeds those stereo frames into the same bounded recording bridge used by
hardware capture.

```mermaid
flowchart LR
    MIDI["MIDI/instrument Track source"] --> DEV["instrument + inserts"]
    DEV --> CH["mute + gain/pan"]
    CH --> TAP["bounded Resample tap"]
    TAP --> REC["shared recording finalizer<br/>+ Project Media"]
    CH --> MIX["project mix"]
    CH --> SEND["post-fader sends"]
    SEND --> RET["returns"]
    MIX --> MASTER["master"]
    RET --> MASTER
    AUD["Browser Audition"] -->|"post-master, excluded"| OUT["device output"]
    MASTER --> OUT
```

The Track-output tap is deliberately pre-send and pre-master: it records the
source Project Track's audible direct output, but not return buses, master
processing, other Tracks, or the dedicated Browser Audition Bus. Source mute
and solo audibility therefore become silence in the take. The source remains
audible through the normal project mix while recording; Resample never injects
it into the target Audio Track and cannot create a feedback edge. This is live
Resample, distinct from the existing offline Bounce renderer.

**MIDI From** lets a MIDI Track play the notes another Track's instrument
outputs (a phrase or arpeggiator plugin), as Ableton's MIDI From does. The
routing graph orders the source's Source stage before the receiver's in every
block, and rejects a MIDI From loop as a feedback loop, but adds no audio edge,
so compensation, solo and gain never see it. After rendering, each Track keeps
the notes its instrument output that block. The receiver admits its source's
notes through `RoutedNotes`, which plays them at their frames, in the source's
order within a frame, on either render path and gives every note-on exactly
one note-off. A note-on for a held pitch releases it first, a stray note-off
is dropped, and a note-off on its note-on's frame moves a frame later, because
a receiving plugin plays note-offs first within a frame. Each block the
receiver names its source by track and instrument; when that changes (a new
or removed MIDI From, a replaced or removed instrument, a source that did not
render), and when the receiver skips a block or the transport stops for any
reason, held routed notes end at the next block start. Clip notes and routed
notes play one instrument, so a note-off from either ends a pitch both hold.
Each admitted
note is also reported as the receiver's `SourceNoteInput` and
`InstrumentNoteInput` at its exact sample, so Section Record, Clip Record and
Capture record it like played input. A Project Track saves its MIDI From as
an optional `midi_from` value (absent from older projects); choosing one is a
single undo step, only plugin-instrument MIDI Tracks that would not form a
loop are offered, removing the source Track clears it, and a Bounce of the
receiver renders the source's instrument first. The source keeps sounding its own
instrument, its mute silences only its audio, and the receiver plays routed
notes whether or not it is the record target.

The Browser's **MIDI audition** plays a MIDI file through a Track's
instrument the same way, but never as input. `MidiAuditionPattern` places one
pass of the file's notes on the samples of each block, played once or looped,
with notes held past its length ending there. Before any Track renders, the
Audition Bus works out the block's notes and their player: the target Track
when it has an instrument, otherwise a preview voice the UI supplies and the
bus mixes after master at the Audition gain. Each Track admits them through a
second `RoutedNotes` keyed by an audition generation, so a new audition, a
Stop, an audio audition or a change of player ends held notes at the next
block start, and nothing reports them as `SourceNoteInput`, so no recording
takes them. A synchronized (Warp) audition starts on the next bar while the
transport plays, and moves to the bar Play starts on, like a warped audio
audition. The preview voice renders only while it plays an audition or still
rings, and a replaced voice is disposed off the audio thread. A MIDI file has
no audio tempo to keep, so both treatments play at project tempo; Raw plays it
once from now. Because a target Track plays the audition through its own
chain, a Resample of that Track hears it, and a phrase plugin on it passes
what it plays on to MIDI From receivers, as a played keyboard would.

In the Browser, selecting a MIDI file reads it off the UI thread and previews
the Clip a drop would land, so the producer sees and hears what landing gives.
The Audition footer draws it as a piano-roll strip with bar lines, placing
notes on the same note rows as Clip thumbnails. With Audition On it plays
through the selected Track's instrument when that Track can play MIDI, and
otherwise through the preview voice, which the UI builds for each hardware
sample rate. Raw plays the file once at once; Warp loops it from the next bar.

The welcome screen previews a template or project by rendering the first 20
seconds of its Arrange offline, without plugins, in a background task
(`app/project_preview.rs`), and plays it on the same audition bus.

`EngineTrack` is the shared project channel strip: it owns the instrument,
effects, sends, gain/pan, mute/solo, meters, and preallocated render scratch.
Time-based content is a separate `PreparedPlaybackSource` behind an owned
pointer. `ArrangementPlaybackSource` and the active Section adapter feed the
same channel renderer, so there is no second clip, note, automation,
instrument, effect, or send implementation. A complete
`PreparedSectionPlaybackSource` contains one resident source for every Project
Track, including empty sources that mean intentional silence. It holds decoded
clip `Arc`s and exposes no loader or I/O API.

`EngineCommand::LaunchSection` retains the immediate Card 10 path.
`EngineCommand::QueueSection` transfers a prepared owner plus its Immediate,
beat, bar, or end-of-Section policy. The engine computes and owns the pending
absolute Perform-sample boundary, returns displaced queued owners to the UI
thread, and
splits rendering when that boundary falls partway through a callback. Only then
does it swap the resident pointers, reset the local Section playhead, and emit a
sample-timestamped `SectionTransitioned` event. `SectionQueued` is likewise the
only source of queued-pad and pending-boundary UI state. The callback never
loads, locks, performs I/O, or drops a resident source. Section loop wraps split
inside a callback at the playable boundary, flush sounding notes, and continue
from local sample zero. Empty sources still run the shared device chain,
allowing existing effect tails to decay naturally. Live Project Track mutes
remain channel state across transitions, and the engine plus Transport domain
hold one Project BPM until Perform playback stops.

`EngineCommand::ArmSectionRecord` adds a separate engine-clock state machine.
An already-playing Section computes the next bar from its local playhead. A
stopped-start count-in advances the monotonic Perform clock without touching
the Arrange cursor and, if its boundary falls inside a callback, renders the
prefix before activating the resident Section at local sample zero for the
suffix. Recording does not route notes through a
second renderer: monitored input stays on the existing instrument path while
`InstrumentNoteInput` and enriched `NoteRepeated` events report the exact
effective/local positions. `StopSectionRecord` returns a cancelled resident
owner to the UI or closes the active session without allocating or dropping it
in the callback. Section launches and BPM changes are held while this fixed
recording target is armed.

```mermaid
flowchart LR
    A["Arrange adapter"] --> P["PreparedPlaybackSource<br/>audio + note clips + automation"]
    S["Section adapter<br/>one source per Project Track"] --> P
    P -- "resident pointer swap" --> C["EngineTrack channel strip<br/>instrument + effects + sends + mixer"]
    C --> M["metering + master"]
    C -- "timestamped transition + retired owners" --> U["UI mirror + off-thread drop"]
```

## Plugins (VST3 and CLAP)

Third-party plugins are the least trustworthy code in the process, so they
are handled in three stages:

1. **Scanning** runs in a separate `foniq-plugin-scan` subprocess. A plugin
   that crashes during a scan kills the subprocess, not foniq. VST3 scanning
   reads `IPluginFactory2::getClassInfo2` subcategories so `Instrument`
   components enter the Track instrument slot while `Fx` components remain
   inserts.
2. **Loading** is two-phase: a background thread does the `dlopen` and
   factory lookup, then the UI thread finishes initialization. The UI-thread
   phase is mandatory because JUCE-based plugins bind their message loop to
   the initializing thread.
3. **Running**: the audio thread processes the plugin like any built-in
   effect; the UI thread pumps plugin GUI run loops on the 60 fps tick and
   captures plugin state for saving. VST3 instruments receive the engine's
   timed note queue through a callback-lifetime `IEventList`; events are sorted
   by sample offset and preserve within-block note-on/note-off timing before
   `IAudioProcessor::process` runs. Notes a plugin outputs (CLAP `try_push`,
   or a callback-lifetime output `IEventList` for VST3) land in a
   fixed-capacity `NoteOutput` that each process call clears. Note-ons stop
   short of capacity so note-offs always fit, and a dropped note is counted
   and refused to the plugin. A hosted instrument exposes the last
   render's notes, with frame offsets, through `Instrument::note_output`.

A sandboxed plugin runs in its own `foniq-plugin-bridge` process. Control
requests (loading, state, editor, lifecycle) cross its pipes from the
interface's threads. Everything the audio thread sends crosses memory both
processes map:

- notes, parameter changes, resets and stops go through a single-producer
  ring, applied by the bridge in order, ahead of the block they precede;
- a block (audio, external inputs, song clock) is written in place, numbered,
  and answered with the processed audio, the latency and the notes played.

The audio thread takes no lock and allocates nothing, adds no latency, and
waits at most for the duration of the block (never under 2 ms). A block
answered late is silent, and nothing more is sent until it comes back. After
five seconds without an answer, with no control request under way, the bridge
is given up and a watch thread kills it. A render instead waits for the plugin
(`BridgeChild::set_offline`). Linux waits on a futex; Windows on a named event,
with a high-resolution timer for the limit; macOS polls with short naps. In the live callback the wait is what remains of the block's
deadline (`foniq-core/src/audio_deadline.rs`), so late plugins share it.

A reply also says whether the plugin asked to be restarted (a new latency, for
instance). `RemotePluginInstance` then asks for the same handoff as a plugin in
process, and its restart is one `Reconfigure` request. A bridge told to quit
destroys the editor then the plugin on its main thread; its parent gives it two
seconds before killing it. On Linux the bridge replaces Xlib's fatal error
handler, so an editor's protocol error is reported instead of ending the sound,
and a fixed-size CLAP editor is never asked to resize.

Hosts activate a plugin when loading it. A further activation restarts it:
CLAP forbids activating twice.

Plugin editor windows use a platform backend: AppKit on macOS and the existing
X11 backend elsewhere. The macOS backend owns an `NSWindow` and its content
`NSView`, negotiates `cocoa` for CLAP or `NSView` for VST3, and uses logical
point sizes. Close requests defer native window destruction until the UI thread
has detached the plugin. AppKit events run through the application's existing
main event loop. `App::drop` closes all editors before any fields can destroy
plugin instances or unload their libraries, including plugins owned by the
stream or pending engine events. Both window backends share GUI construction,
resize-request selection, and track ownership lookup. Host-driven resizes pass
through the plugin's CLAP `adjust_size` or VST3 `checkSizeConstraint` callback
before committing the size.

macOS plugin bundles are resolved through `CFBundleExecutable` for both formats.
VST3 module initialization calls `bundleEntry` with a retained `CFBundle` before
factory access and pairs it with `bundleExit` before unloading. CLAP scanning
recognizes `.clap` directories as bundles and passes the bundle path to entry
initialization, while loading the declared executable.

### Mixer changes

A fader, pan or send changed by hand glides to its setting over 5 ms
(`mixer/glide.rs`), and the edges into a sum fade the same way when solo takes
or gives them back. A lane's value is taken as it is, a render's first block
starts on its settings, and a changed routing plan settles every glide since the
output already blends it. Moving an automated mixer control suspends its lane
(`app/automation_takeover.rs`).

### Tempo automation, signatures and modulators

Timeline positions stay counted at the project tempo, so one beat is always the
same number of positions and editing code needs no tempo map. A `Tempo` lane on
the Master changes how fast Arrange playback and Bounce move through them: the
callback is rendered in slices of about 64 output frames, each covering more or
fewer positions. Notes are scheduled over the positions and placed back on
output frames, and audio is resampled, so it re-pitches with the tempo. Perform
ignores the lane. Audio recording, Freeze and track bounce are refused while it
draws anything, since their audio could not be placed back on the timeline.

Latency stays counted in output frames. Each channel clock records the position
every output frame played, so a delayed device, its compensated automation and
the tempo it is given are those of the audio reaching it. Each recorded slice,
start, seek and loop wrap is marked in that history: devices split their block
there, and take the tempo of each slice they hear. A delayed frozen clip is read
run by run from the same history, and is silent where nothing was playing.

A `MeterMap` of time signatures groups quarter-note beats into bars. It is
fixed-size and `Copy`, so it reaches the metronome without allocating; Arrange
rulers and grids read it, while Perform counts 4/4.

Modulators belong to a Project Track and offset gain, pan and built-in device
parameters around their set values. The engine keeps them in fixed storage, and
a value written by anyone else becomes the new centre, so manual edits and
automation need no separate path. Any active modulator also splits Arrange
rendering into slices.

### Loudness and export

`foniq-dsp/src/loudness.rs` measures momentary, short-term and gated integrated
loudness after ITU-R BS.1770-4 in fixed storage; the integrated figure keeps a
histogram, so its cost does not grow. The engine feeds it the master before the
audition bus and the metronome, counts towards the whole only while the
transport plays, starts again at Play from stopped, and reports each 100 ms.

Exports render once, to floating point, then `foniq-audio-io/src/export_encode.rs`
writes WAV, FLAC (16 or 24 bits) or MP3 (320 kbit/s). Integer WAV and FLAC
are dithered; exact digital silence is left alone. Bounce and Freeze stay in
32-bit float WAV, since their audio plays again inside the project.

### Effect Rack and follow actions

An Effect Rack is one built-in effect holding parallel chains of built-in
effects (`foniq-core/src/rack.rs`, `foniq-dsp/src/rack.rs`). Its own parameters
are the macros and the chain volumes and switches, so automation, modulation and
MIDI mapping reach them like any other device. Inner knobs are sent as encoded
parameter indices; any change of chains, devices or mappings builds a new rack
on the UI thread and swaps it into the same chain position, then republishes the
routing plan.

Follow actions are saved with each clip's launch options. The Perform domain
decides when one is due from the transport position and queues an ordinary
quantized launch, so the engine needs nothing new and Capture records it.

## Projects, undo, and warping

- Projects are JSON (`foniq-project`): Project Tracks remain in the existing
  `tracks`/`master`/`buses` fields. The canonical document contains Arrange
  Timeline Content plus an ordered Section store, with each Section carrying
  its properties and Timeline Content. Arrange audio and note clips stay
  flattened into the existing `clips`/`note_clips` keys for compatibility;
  legacy track automation is migrated into Arrange Timeline Content on load.
  Project Groove data persists as the versioned `groove_profile`, native
  `swing` ratio, optional Project Track `swing_offset` fields, and each MIDI
  clip's opt-in `groove_grid`.
  Existing project bytes therefore load with an empty Section store and no
  format migration.
- Save, load, media collection and hydration, unresolved-media preservation,
  ID discovery, and runtime projection consume the document's single timeline
  traversal. A media source referenced by Arrange and Sections is embedded once
  in the `.foniq` container. Only Arrange content is replayed to the engine until
  Section launch/playback is implemented.
- An Audio Clip's `stretch` (`ClipStretch`) holds a length ratio and a
  `StretchMode`; every mode but Re-Pitch leaves the pitch alone
  (`foniq-dsp/src/stretch_modes.rs`). The stretch handle and marker preview a
  drag in widget state and send one edit on release. The buffer is rendered off the UI thread from the original audio,
  over Warp and Transpose, and rendered again on load; the Clip's geometry is in
  frames of that buffer.
- Projects are saved as `.foniq` containers (`foniq_project::is_container_path`);
  `.fon` and `.vzp` containers and older JSON files still open.
- An Arrange take started from stopped may be counted in
  (`PlayWithCountIn`): the engine plays while holding the transport, clicks the
  bars, and moves on at the sample the count ends. The input bridge records
  nothing until the callback tells it that frame (`end_count_in`).
- A scene is a launcher row with settings (`ClipStore::scenes`, saved as
  `launcher_scenes`). A scene changing tempo or signature reaches the engine
  as one `QueueScene`; the change applies at the boundary its Clips start
  on, and the interface adopts what `ClipTrackState` reports. A signature
  counts Perform's bars from that boundary (`PerformMeter`).
- A template is a project marked `demonstration`, so opening it starts an
  untitled one; the user's own live in the settings folder (`templates`).
- While a dialog covers the project (`App::keys_are_covered`), only Escape
  among key presses acts; releases still pass. Canvases hear keys through
  overlays, so one that edits on a key must be told as well.
- A project asked for drops the one still loading (`drop_pending_load`).
- A change of Perform tempo rescales the positions still to be heard
  (presentation history and channel clocks) with the rest of the clock.
- Velocity and Humanize run after the Arpeggiator inside `MidiProcessor`;
  notes held back sit in a fixed queue, and an instrument renders up to each
  (`MidiProcessor::timed`).
- A project keeps the view it was saved in (`Project::view`); one without it
  opens in Arrange unless only Perform's launcher holds clips.
- Rack presets are JSON files (`.foniqrack`) in the settings folder's `racks`;
  adding one goes through `DevicesMsg::AddRackPreset`, so it is one step of
  Undo.
- The samples that come with FONIQ are one more browser root,
  `BrowserState::samples_root`, never saved with the user's roots.
- Extra factory presets live in `domains/device_presets_extra.rs`, appended
  to each device's own by `with_extras`.
- `third_party/iced_tiny_skia` is a patched copy of the software renderer
  (see its VENDORED.md).
- Perform offers Clips only: a Sections project is turned into them as it
  opens (`perform_clips_adoption`), keeping its Sections in the file.
- An automation Clip (`AutomationLane::clips`) marks a stretch of the
  lane's points and its repeats; the points stay what plays.
- A folded device card is project state kept outside Undo
  (`Project::folded_devices`).
- Settings and themes live in the `foniq` folder of the system's configuration
  directory (`app_folder`).
- Settings, themes, drum kits and JSON projects are written with
  `foniq_core::saved_file::replace_file` (a sibling file renamed over the old
  one). A settings file that cannot be read is first copied to `*.rejected`.
- Taking another project goes through `request_replacement`, which asks about
  unsaved edits.
- The computer keyboard plays instrument tracks as one more MIDI input
  (`COMPUTER_PORT`), through the same held-key tracking as hardware ports.
- Every Audio Clip on a timeline has saved media. Audio FONIQ renders
  itself (recorded takes, joined and quantized Clips) is encoded and staged
  as Project Media off the UI thread before its Clip is inserted, because
  save, reopen and sample-rate conversion all rebuild Clips from their media.
- Undo/redo keeps independently shared snapshots of Project Tracks, Arrange
  Timeline Content, and Sections (audio is also shared via `Arc`). When the
  snapshot's Project Tracks hold the same channels and devices as the current
  ones (`same_channel_layout`), restoring it sends the mixer values, send
  levels and built-in device and drum pad values that differ as control
  commands and swaps only the clips and automation lanes that differ, so
  tracks, devices and plugins keep running. Adding, removing or reordering a
  track, bus or device, changing an instrument, sample, a drum pad's sample
  or choke group, a plugin, plugin parameter, sidechain or input route still
  tears down the engine side and replays the
  currently playable Arrange store.
  Live plugin state is captured before teardown so undo does not reset
  plugin parameters.
- Long-lived recording edits use one explicit Project Transaction from start
  through stop. Commit creates one undo step regardless of the number of
  canonical stores edited; abandonment rolls every canonical edit back and
  creates no history entry.
- Warping detects a clip's BPM, then time-stretches it to the project tempo
  with Signalsmith Stretch (near-unity ratios use a resampler instead).
  Changing the project tempo re-warps every warped clip so the arrangement
  stays in sync. Until a clip's new stretch arrives, the engine reads the old
  one faster or slower (`EngineClip::tempo_rate`, sent by `SetClipTempoRate`
  for Arrange; set by the engine itself for warped launcher Clips flagged
  `follows_tempo`), so it stays on its beats; `ReplaceClipAudio` sets the
  rate back to 1.
- The Browser's Warp audition reads an ambiguous loop length (1 bar at 87 or
  2 at 174) at the octave nearest the project tempo
  (`LoopGridFit::nearest_reading`), unless the file name gives the tempo.

## Missing files, in-app updates and stems

- **Missing files.** A project's clips whose file is gone stay in
  `project.unresolved_clips`. `domains/missing_files.rs` lists their files
  (with the length their clips need), searches folders on a blocking thread
  until done or stopped through a shared `SearchControl`, keeps every file of
  each name, chooses one long enough (`file_io::probe_seconds`) whose folders
  end as the original's, and points the clips at it; `app/missing_files.rs` then rebuilds the project through
  `project_for_save` and `hydrate_project_async`, as an open would.
- **In-app updates.** `update_install.rs` reads how FONIQ was installed
  (Windows installer or portable folder, AppImage, tarball, macOS bundle),
  downloads the matching release package, checks it against
  `SHA256SUMS.txt` (required after 1.0.0), which must itself carry the
  release key's Ed25519 signature `SHA256SUMS.txt.sig` (required after 1.1.1;
  public key in `SIGNING_KEY`, private key in the `FONIQ_SIGNING_KEY` secret,
  made by `scripts/make_signing_key.sh`), and replaces the files. With
  unsaved changes, Install saves first (`App::install_after_save`) and
  installs once that save is done. A
  running file cannot be overwritten on Windows: it is renamed to `.old`
  and removed at the next start (`remove_leftovers`).
- **Stems.** `foniq-dsp/src/stems.rs` splits audio with STFT masks that sum
  to one, so the stems add up to the source; a multichannel Wiener filter
  needs a first pass over the clip to learn each stem's stereo image, per
  stretch of 8 s with the whole clip's as a light prior; past two channels
  each pair is separated alone. `separate_until` stops when its progress
  callback says so. An
  ONNX model can be chosen in Settings > Stems: `foniq-dsp/src/onnx_model.rs`
  reads its inputs and outputs by seeking through the protobuf, without a
  runtime, and `foniq-stem-worker`, a process of its own, runs it with ONNX
  Runtime: a model that crashes or runs out of memory takes only that
  process down, and FONIQ falls back on its own separation. `app/stems.rs` runs it on what
  the clip is heard as, writes WAV files, and makes one audio track per stem
  in one undo step. A `StemJob` shared with that thread carries the progress
  the status bar shows and its Cancel; the worker's `progress` lines feed it
  and a cancel kills the worker. Bounces and stems of a project never saved go
  to Documents/FONIQ/Unsaved Renders (`unsaved_renders_folder`).

## The Grid

- A patch (`foniq-core/src/grid.rs`) is modules and cables without loops;
  `grid_voice.rs` compiles it into a `GridProgram` that a `GridVoice` runs
  sample by sample, without allocating. The instrument (`GridSynth`, eight
  voices) and the effect (`GridEffect`) share both.
- A module's parameter is a device parameter numbered from 1000
  (`module_param`), so knob turns reach the running device through the usual
  `SetEffectParam` / `SetInstrumentParam`. A change of wiring builds a new
  device on the interface thread and swaps it in (`domains/grid.rs`); module
  places change nothing in the engine.
- The patch lives in `EffectInfo::grid` and `InstrumentStateInfo::Grid`, and
  is `sanitized` when read. The editor (`app/views_grid.rs`,
  `widgets/grid_editor.rs`) is a layer over the workspace.

## Instruments drawn and edited by their curves

- **Curves edited at the mouse.** A card's plot that a knob shapes also
  takes the mouse at its points (see the design skill). Each drag carries an
  `UndoGestureId`, so it is one undo step, and freezes the plot's axis while
  it lasts. `widgets/envelope_editor.rs` is the shared ADSR; Plucked String,
  Analog Drums and Mallets have their own plots beside it.
- **Mallets** (`foniq-instruments/src/mallets.rs`) is modal: `modes()`
  computes each partial's ratio, level and decay from the parameters, and the
  card's plots draw that same function, so the picture is the sound. Its
  Pedal parameter lifts the dampers: a key let go while it is down is
  `held` and released when the pedal comes up.
- **Hybrid Synth** (`foniq-instruments/src/hybrid.rs`, voice in
  `hybrid_voice.rs`) chooses one oscillator module and one filter module
  per instrument, in the manner of Bitwig's Polymer. Pitch and filter
  coefficients are refreshed every 8 samples by a counter inside each voice,
  so rendering in any cut sounds the same. `oscillator_preview()` and
  `filter_response()` are what the card's pads draw.
- **New parameters go last.** A project stores an instrument's parameters
  as a list by index; parameters added to an instrument are appended with a
  default that keeps the old sound, so older projects open unchanged.
- **Popups** are placed by `widgets/anchored.rs` from the layout's own size,
  never from a window size kept in the state.
- **`Message::Batch`** carries several messages from one input (a press that
  moves the mallet and plays the note), handled in order.

## Multi-core rendering

- **What runs in parallel.** A track whose chain (clips or instrument,
  effects, fader) takes nothing from another channel is rendered before the
  graph walk, all such tracks at once (`engine_chains.rs`); the walk then
  skips their nodes and renders groups, returns and the master, which read
  their outputs as before. A track tied to another channel or to a single
  reader of the engine stays in the walk: sidechain input, MIDI From either
  way, a device being recovered, a frozen render, Note Repeat.
- **Watched tracks render apart too.** The track spectrum, an effect's
  analysers, a capture and an offline stem read what a chain left in its
  nodes once the jobs are done (`tap_chain`): an effect's input from its one
  incoming edge, its output from its node. A watched effect with several
  inputs keeps its track in the walk.
- **One way to render a chain.** Without threads (tests, the setting off) the
  same chains run one after another, so the whole test suite exercises the
  code the threads run; a test renders a project with and without threads
  and compares every sample.
- **What a chain may touch.** Its own track, its own nodes, the edges into
  them and their delay lines, through pointers taken once per block; the
  rest is read only. Note and meter events and the presentation of routed
  notes are done on the audio thread before and after, in channel order.
- **The pool** (`render_pool.rs`): workers at the audio priority, parked
  between blocks. The audio thread publishes a run, wakes them, takes jobs
  itself and waits for the last; jobs are taken from one atomic counter that
  carries the run's number, so nothing locks or allocates and a late worker
  cannot take a job of the next run. A job that panics still counts as done.
- **Effects at rest.** While the transport is stopped, an effect node that
  has heard and made only silence for as long as its tail asks
  (`AudioEffect::rest_after_seconds`: 4 s by default, 20 s for the Delay, 10 s
  for the Echo, kept between 4 and 600 s) is skipped while its input
  stays silent (`effect_sleep.rs`, on both the chain and the walk paths).
  Any drained command or playback wakes every node. Instruments always
  render, and plugins (`AudioEffect::may_sleep` false) and effects with a
  sidechain input never rest.
- **A quantised jump during a Capture** waits for its bar like any other and
  closes the Capture when it fires, reserving its retirement slot from the
  atomic counter (`engine_tempo.rs`).
- **Where the threads come from.** The app gives the live engine one thread
  per core beside the audio thread (at most 15) before it starts; Settings >
  Audio > Multi-core processing turns their use off and on. An export always
  uses every core.

## Points on device plots

`widgets/plot_points.rs` gives any device plot points the mouse moves, as its
knobs do. A plot implements `PlotPoints`: where its points sit (`points`) and
the parameters a drag of one sets (`dragged`); `edit` names the effect, or
`slot` an instrument's parameter. The module handles the press, one undo step
per gesture (`UndoGestureId`), the hand cursor and drawing the points, and
drops values that are not finite. A plot shown without a device (`edit` of
`None`) offers no point.
