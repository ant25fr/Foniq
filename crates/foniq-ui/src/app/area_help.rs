//! What the bottom left says over the working areas: what each is and the
//! gestures it takes. Single controls say their own through `with_hint`.

pub(super) const BEAT_RULER: &str =
    "Beat ruler · click to move the playhead, drag the loop brace or drag to zoom, wheel to move along";
pub(super) const OVERVIEW: &str = "Overview of the song · drag to move the view along it";
pub(super) const TIME_RULER: &str = "Time of the song in minutes and seconds";
pub(super) const CLIP_LANE: &str =
    "Clip lane · drag a Clip to move it, its edges to trim, its lower right corner to stretch; right-click for its menu";
pub(super) const GROUP_LANE: &str = "Group lane · its tracks' Clips in miniature";
pub(super) const TAKE_LANE: &str = "Take lane · drag across a take to use that part in the comp";
pub(super) const NEW_TRACK_LANE: &str = "Drop a sample or a MIDI file here to add a track for it";
pub(super) const AUTOMATION_LANE: &str =
    "Automation · double-click adds a point, drag moves it, Alt-drag bends a segment, Ctrl-drag erases · Shift-drag along the top makes a Clip: drag its bar (Ctrl copies), its end to repeat, right-click to delete";
pub(super) const WAVEFORM: &str =
    "Clip waveform · drag its start and loop markers, its Warp and transient markers; right-click for more";
pub(super) const PIANO_ROLL: &str =
    "Piano roll · double-click adds a note (in Draw mode a click adds or removes one) · drag a note to move it, its end to resize, with Ctrl to copy";
pub(super) const VELOCITY_LANE: &str =
    "Note values · drag a bar up or down to set it; the selected notes move together";
pub(super) const CLIP_SLOT: &str =
    "Clip slot · the triangle launches, the square stops the track, record, loop and delete show under the pointer · double-click for a new clip or to rename, drag to move (Ctrl copies)";
pub(super) const BROWSER_PREVIEW: &str =
    "Preview · click or drag in the waveform to listen from there";
pub(super) const BROWSER_MIDI: &str = "Notes of the selected MIDI file";
pub(super) const SAMPLE_MAP: &str = "Sample map · click a point to select and hear its sample";
pub(super) const BROWSER_ROW: &str =
    "Click to select, double-click to load, drag onto a track, a pad or a device";
