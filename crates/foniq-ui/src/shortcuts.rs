//! Customizable keyboard shortcuts.
//!
//! Every bindable action has one or more default key combos (matching the
//! historically hardcoded bindings). Users can rebind any action in
//! Settings → Shortcuts; the overrides persist in ui.json and the global
//! key handler routes through [`Shortcuts::action_for`] first, so a rebind
//! takes effect immediately.

use crate::domains::cue_markers::CueMarkerMsg;
use std::collections::HashMap;

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::mouse;
use serde::{Deserialize, Serialize};

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::piano_roll::PianoRollMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::transport::TransportMsg;
use crate::domains::view::ViewMsg;
use crate::message::Message;

/// The command modifier: Cmd on macOS, Ctrl everywhere else.
pub fn command_held(modifiers: Modifiers, on_macos: bool) -> bool {
    if on_macos {
        modifiers.logo()
    } else {
        modifiers.control()
    }
}

/// Key names for mouse-wheel bindings. Keyboard events never produce
/// these; they are built by [`KeyCombo::wheel`] and matched by
/// [`KeyCombo::matches_wheel`].
pub const WHEEL_UP: &str = "WheelUp";
pub const WHEEL_DOWN: &str = "WheelDown";

/// Key names for mouse-button gestures, built by [`KeyCombo::pointer`] and
/// matched by [`CopyGestures::matching`].
pub const MOUSE_LEFT: &str = "MouseLeft";
pub const MOUSE_RIGHT: &str = "MouseRight";
/// The wheel pressed as a button.
pub const MOUSE_MIDDLE: &str = "MouseMiddle";

fn mouse_key(button: mouse::Button) -> Option<&'static str> {
    match button {
        mouse::Button::Left => Some(MOUSE_LEFT),
        mouse::Button::Right => Some(MOUSE_RIGHT),
        mouse::Button::Middle => Some(MOUSE_MIDDLE),
        _ => None,
    }
}

/// Whether a press of `button` with `modifiers` held is one of `combos`.
pub fn pointer_bound(
    combos: &[KeyCombo],
    button: mouse::Button,
    modifiers: Modifiers,
    on_macos: bool,
) -> bool {
    mouse_key(button).is_some_and(|key| {
        combos
            .iter()
            .any(|combo| combo.matches_mouse(key, modifiers, on_macos))
    })
}

/// One key plus modifiers. `key` is a lowercase character or the `Debug`
/// name of a [`Named`] key ("Space", "Delete", "ArrowUp", ...). `ctrl`
/// means the platform command modifier (Cmd on macOS).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    pub key: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

impl KeyCombo {
    pub fn new(key: &str, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self {
            key: key.to_string(),
            ctrl,
            shift,
            alt,
        }
    }

    /// Build a combo from a key event, or `None` for pure modifier presses
    /// (they change modifiers, they are not shortcuts).
    pub fn from_event(key: &Key, modifiers: Modifiers, on_macos: bool) -> Option<KeyCombo> {
        let key = match key {
            Key::Character(character) => character.to_lowercase(),
            Key::Named(named) => match named {
                Named::Control | Named::Shift | Named::Alt | Named::Super => return None,
                other => format!("{other:?}"),
            },
            _ => return None,
        };
        Some(KeyCombo {
            key,
            ctrl: command_held(modifiers, on_macos),
            shift: modifiers.shift(),
            alt: modifiers.alt(),
        })
    }

    /// Build a combo from a mouse-wheel turn: `direction_up` is wheel-up
    /// (zoom in) vs wheel-down, plus the modifiers held at the time.
    pub fn wheel(direction_up: bool, modifiers: Modifiers, on_macos: bool) -> KeyCombo {
        KeyCombo {
            key: if direction_up { WHEEL_UP } else { WHEEL_DOWN }.to_string(),
            ctrl: command_held(modifiers, on_macos),
            shift: modifiers.shift(),
            alt: modifiers.alt(),
        }
    }

    /// A press of a button with the modifiers then held, or `None` for
    /// another button. A plain left or right click is no gesture: it
    /// selects; the wheel pressed alone is one.
    pub fn pointer(button: mouse::Button, modifiers: Modifiers, on_macos: bool) -> Option<Self> {
        let combo = KeyCombo {
            key: mouse_key(button)?.to_string(),
            ctrl: command_held(modifiers, on_macos),
            shift: modifiers.shift(),
            alt: modifiers.alt(),
        };
        (combo.ctrl || combo.alt || combo.key == MOUSE_MIDDLE).then_some(combo)
    }

    /// Whether this combo is exactly what the wheel turn carries, with the
    /// same command-modifier rules as [`Self::matches_event`].
    pub fn matches_wheel(&self, direction_up: bool, modifiers: Modifiers, on_macos: bool) -> bool {
        let expected = if direction_up { WHEEL_UP } else { WHEEL_DOWN };
        self.matches_mouse(expected, modifiers, on_macos)
    }

    fn matches_mouse(&self, expected: &str, modifiers: Modifiers, on_macos: bool) -> bool {
        if self.key != expected
            || self.ctrl != command_held(modifiers, on_macos)
            || self.shift != modifiers.shift()
            || self.alt != modifiers.alt()
        {
            return false;
        }
        let other_command = if on_macos {
            modifiers.control()
        } else {
            modifiers.logo()
        };
        !other_command
    }

    /// Whether this combo is exactly what the event carries. The command
    /// modifier must match, and the *other* command modifier (Ctrl on a
    /// Mac, the Super key elsewhere) must not be held, so e.g. Ctrl+Z on a
    /// Mac does not also trigger the plain-Z binding.
    pub fn matches_event(&self, key: &Key, modifiers: Modifiers, on_macos: bool) -> bool {
        self.matches_event_with(key, modifiers, on_macos, false)
    }

    /// As [`Self::matches_event`], but a command-modified single-character
    /// combo without Shift also answers to the event's Shift (so
    /// Ctrl+Shift+S still saves). Bare (no-command) combos never do — Shift+Z
    /// stays unbound — and shift-sensitive combos (Ctrl+Shift+T, …) are
    /// matched exactly first, so this fallback never shadows them.
    fn matches_event_with(
        &self,
        key: &Key,
        modifiers: Modifiers,
        on_macos: bool,
        shift_loose: bool,
    ) -> bool {
        let Some(combo) = KeyCombo::from_event(key, modifiers, on_macos) else {
            return false;
        };
        let shift_matches = combo.shift == self.shift
            || (shift_loose && self.ctrl && !self.shift && self.key.chars().count() == 1);
        if combo.key != self.key
            || combo.ctrl != self.ctrl
            || combo.alt != self.alt
            || !shift_matches
        {
            return false;
        }
        let other_command = if on_macos {
            modifiers.control()
        } else {
            modifiers.logo()
        };
        !other_command
    }

    pub fn label(&self, on_macos: bool) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push(if on_macos { "Cmd" } else { "Ctrl" }.to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        parts.push(pretty_key(&self.key));
        parts.join("+")
    }
}

fn pretty_key(key: &str) -> String {
    match key {
        "Space" => "Space".to_string(),
        "Delete" => "Del".to_string(),
        "Backspace" => "Bksp".to_string(),
        "ArrowUp" => "↑".to_string(),
        "ArrowDown" => "↓".to_string(),
        "ArrowLeft" => "←".to_string(),
        "ArrowRight" => "→".to_string(),
        "Enter" => "Enter".to_string(),
        "Escape" => "Esc".to_string(),
        WHEEL_UP => "Wheel ↑".to_string(),
        WHEEL_DOWN => "Wheel ↓".to_string(),
        MOUSE_LEFT => "Left button".to_string(),
        MOUSE_RIGHT => "Right button".to_string(),
        MOUSE_MIDDLE => "Wheel button".to_string(),
        other => other.to_string(),
    }
}

/// A bindable action. Serialized kebab-case, so ui.json keys stay stable
/// and readable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShortcutAction {
    Undo,
    Redo,
    Save,
    Copy,
    Cut,
    Paste,
    Duplicate,
    SelectAll,
    Delete,
    AddTrack,
    AddInstrumentTrack,
    MoveTrackUp,
    MoveTrackDown,
    SplitAtPlayhead,
    JoinClips,
    ToggleArrangementLoop,
    ToggleClipLoop,
    ToggleClipMute,
    CreateClipFromSelection,
    CopyClipDrag,
    CopyClipDuplicate,
    EnvelopePoint,
    ZoomToFit,
    ZoomToSelection,
    ZoomBack,
    TogglePlayback,
    TogglePianoRollEditMode,
    QuickAdd,
    OverviewZoomIn,
    OverviewZoomOut,
    ToggleMetronome,
    MetronomeLouder,
    MetronomeQuieter,
    MidiLearn,
    ComputerKeyboard,
    Panic,
    GroupTracks,
    UngroupTracks,
    FreezeTrack,
    BounceInPlace,
    RenameTrack,
    ShowTakeLanes,
    NextTake,
    PreviousTake,
    AddToGroup,
    RemoveFromGroup,
    ToggleCueMarker,
    PreviousCueMarker,
    NextCueMarker,
    ToggleFullscreen,
    /// Drag the Visual Mix's view with a mouse button held.
    VisualMixPan,
    /// Zoom the Grid's patching surface with the wheel.
    GridZoomIn,
    GridZoomOut,
    /// Drag the Grid's patching surface with a mouse button held.
    GridPan,
}

impl ShortcutAction {
    pub const ALL: &'static [ShortcutAction] = &[
        ShortcutAction::Undo,
        ShortcutAction::Redo,
        ShortcutAction::Save,
        ShortcutAction::Copy,
        ShortcutAction::Cut,
        ShortcutAction::Paste,
        ShortcutAction::Duplicate,
        ShortcutAction::SelectAll,
        ShortcutAction::Delete,
        ShortcutAction::AddTrack,
        ShortcutAction::AddInstrumentTrack,
        ShortcutAction::MoveTrackUp,
        ShortcutAction::MoveTrackDown,
        ShortcutAction::SplitAtPlayhead,
        ShortcutAction::JoinClips,
        ShortcutAction::ToggleArrangementLoop,
        ShortcutAction::ToggleClipLoop,
        ShortcutAction::ToggleClipMute,
        ShortcutAction::CreateClipFromSelection,
        ShortcutAction::CopyClipDrag,
        ShortcutAction::CopyClipDuplicate,
        ShortcutAction::EnvelopePoint,
        ShortcutAction::ZoomToFit,
        ShortcutAction::ZoomToSelection,
        ShortcutAction::ZoomBack,
        ShortcutAction::TogglePlayback,
        ShortcutAction::TogglePianoRollEditMode,
        ShortcutAction::QuickAdd,
        ShortcutAction::OverviewZoomIn,
        ShortcutAction::OverviewZoomOut,
        ShortcutAction::ToggleMetronome,
        ShortcutAction::MetronomeLouder,
        ShortcutAction::MetronomeQuieter,
        ShortcutAction::MidiLearn,
        ShortcutAction::ComputerKeyboard,
        ShortcutAction::Panic,
        ShortcutAction::GroupTracks,
        ShortcutAction::UngroupTracks,
        ShortcutAction::FreezeTrack,
        ShortcutAction::BounceInPlace,
        ShortcutAction::RenameTrack,
        ShortcutAction::ShowTakeLanes,
        ShortcutAction::NextTake,
        ShortcutAction::PreviousTake,
        ShortcutAction::AddToGroup,
        ShortcutAction::RemoveFromGroup,
        ShortcutAction::ToggleCueMarker,
        ShortcutAction::PreviousCueMarker,
        ShortcutAction::NextCueMarker,
        ShortcutAction::ToggleFullscreen,
        ShortcutAction::VisualMixPan,
        ShortcutAction::GridZoomIn,
        ShortcutAction::GridZoomOut,
        ShortcutAction::GridPan,
    ];

    pub fn id(&self) -> &'static str {
        match self {
            ShortcutAction::Undo => "undo",
            ShortcutAction::Redo => "redo",
            ShortcutAction::Save => "save",
            ShortcutAction::Copy => "copy",
            ShortcutAction::Cut => "cut",
            ShortcutAction::Paste => "paste",
            ShortcutAction::Duplicate => "duplicate",
            ShortcutAction::SelectAll => "select-all",
            ShortcutAction::Delete => "delete",
            ShortcutAction::AddTrack => "add-track",
            ShortcutAction::AddInstrumentTrack => "add-instrument-track",
            ShortcutAction::MoveTrackUp => "move-track-up",
            ShortcutAction::MoveTrackDown => "move-track-down",
            ShortcutAction::SplitAtPlayhead => "split-at-playhead",
            ShortcutAction::JoinClips => "join-clips",
            ShortcutAction::ToggleArrangementLoop => "toggle-arrangement-loop",
            ShortcutAction::ToggleClipLoop => "toggle-clip-loop",
            ShortcutAction::ToggleClipMute => "toggle-clip-mute",
            ShortcutAction::CreateClipFromSelection => "create-clip-from-selection",
            ShortcutAction::CopyClipDrag => "copy-clip-drag",
            ShortcutAction::CopyClipDuplicate => "copy-clip-duplicate",
            ShortcutAction::EnvelopePoint => "envelope-point",
            ShortcutAction::ZoomToFit => "zoom-to-fit",
            ShortcutAction::ZoomToSelection => "zoom-to-selection",
            ShortcutAction::ZoomBack => "zoom-back",
            ShortcutAction::TogglePlayback => "toggle-playback",
            ShortcutAction::TogglePianoRollEditMode => "toggle-piano-roll-edit-mode",
            ShortcutAction::QuickAdd => "quick-add",
            ShortcutAction::OverviewZoomIn => "overview-zoom-in",
            ShortcutAction::OverviewZoomOut => "overview-zoom-out",
            ShortcutAction::ToggleMetronome => "toggle-metronome",
            ShortcutAction::MetronomeLouder => "metronome-louder",
            ShortcutAction::MetronomeQuieter => "metronome-quieter",
            ShortcutAction::MidiLearn => "midi-learn",
            ShortcutAction::ComputerKeyboard => "computer-keyboard",
            ShortcutAction::Panic => "panic",
            ShortcutAction::GroupTracks => "group-tracks",
            ShortcutAction::UngroupTracks => "ungroup-tracks",
            ShortcutAction::FreezeTrack => "freeze-track",
            ShortcutAction::BounceInPlace => "bounce-in-place",
            ShortcutAction::RenameTrack => "rename-track",
            ShortcutAction::ShowTakeLanes => "show-take-lanes",
            ShortcutAction::NextTake => "next-take",
            ShortcutAction::PreviousTake => "previous-take",
            ShortcutAction::AddToGroup => "add-to-group",
            ShortcutAction::RemoveFromGroup => "remove-from-group",
            ShortcutAction::ToggleCueMarker => "toggle-cue-marker",
            ShortcutAction::PreviousCueMarker => "previous-cue-marker",
            ShortcutAction::NextCueMarker => "next-cue-marker",
            ShortcutAction::ToggleFullscreen => "toggle-fullscreen",
            ShortcutAction::VisualMixPan => "visual-mix-pan",
            ShortcutAction::GridZoomIn => "grid-zoom-in",
            ShortcutAction::GridZoomOut => "grid-zoom-out",
            ShortcutAction::GridPan => "grid-pan",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ShortcutAction::Undo => "Undo",
            ShortcutAction::Redo => "Redo",
            ShortcutAction::Save => "Save project",
            ShortcutAction::Copy => "Copy",
            ShortcutAction::Cut => "Cut",
            ShortcutAction::Paste => "Paste",
            ShortcutAction::Duplicate => "Duplicate (notes, else clips)",
            ShortcutAction::SelectAll => "Select all",
            ShortcutAction::Delete => "Delete (notes, else clips)",
            ShortcutAction::AddTrack => "Add audio track",
            ShortcutAction::AddInstrumentTrack => "Add instrument track",
            ShortcutAction::MoveTrackUp => "Move track up",
            ShortcutAction::MoveTrackDown => "Move track down",
            ShortcutAction::SplitAtPlayhead => "Split at playhead",
            ShortcutAction::JoinClips => "Join clips",
            ShortcutAction::ToggleArrangementLoop => "Toggle arrangement loop",
            ShortcutAction::ToggleClipLoop => "Toggle clip loop",
            ShortcutAction::ToggleClipMute => "Mute or unmute clip",
            ShortcutAction::CreateClipFromSelection => "Create clip from selection",
            ShortcutAction::CopyClipDrag => "Copy clip by dragging (mouse)",
            ShortcutAction::CopyClipDuplicate => "Copy clip, click duplicates (mouse)",
            ShortcutAction::EnvelopePoint => {
                "Add or remove a gain envelope point on the waveform (mouse)"
            }
            ShortcutAction::ZoomToFit => "Zoom to fit",
            ShortcutAction::ZoomToSelection => "Zoom to selection",
            ShortcutAction::ZoomBack => "Zoom back",
            ShortcutAction::TogglePlayback => "Play / stop",
            ShortcutAction::TogglePianoRollEditMode => "Piano roll draw mode",
            ShortcutAction::QuickAdd => "Quick add palette",
            ShortcutAction::OverviewZoomIn => "Overview zoom in (wheel)",
            ShortcutAction::OverviewZoomOut => "Overview zoom out (wheel)",
            ShortcutAction::ToggleMetronome => "Metronome on / off",
            ShortcutAction::MetronomeLouder => "Metronome louder",
            ShortcutAction::MetronomeQuieter => "Metronome quieter",
            ShortcutAction::MidiLearn => "MIDI learn",
            ShortcutAction::ComputerKeyboard => "Computer MIDI keyboard on / off",
            ShortcutAction::Panic => "Panic: all notes off",
            ShortcutAction::GroupTracks => "Group selected tracks",
            ShortcutAction::UngroupTracks => "Ungroup",
            ShortcutAction::FreezeTrack => "Freeze / unfreeze track",
            ShortcutAction::BounceInPlace => "Bounce track in place",
            ShortcutAction::RenameTrack => "Rename track or group",
            ShortcutAction::ShowTakeLanes => "Show / hide take lanes",
            ShortcutAction::NextTake => "Next take for the selected clip",
            ShortcutAction::PreviousTake => "Previous take for the selected clip",
            ShortcutAction::AddToGroup => "Move selection into selected group",
            ShortcutAction::RemoveFromGroup => "Move selection out of its group",
            ShortcutAction::ToggleCueMarker => "Set or delete a cue marker at the playhead",
            ShortcutAction::PreviousCueMarker => "Previous cue marker",
            ShortcutAction::NextCueMarker => "Next cue marker",
            ShortcutAction::ToggleFullscreen => "Enter or leave full screen",
            ShortcutAction::VisualMixPan => "Move the Visual Mix view (mouse)",
            ShortcutAction::GridZoomIn => "Zoom in the patch (wheel)",
            ShortcutAction::GridZoomOut => "Zoom out the patch (wheel)",
            ShortcutAction::GridPan => "Move the patch view (mouse)",
        }
    }

    pub fn group(&self) -> &'static str {
        match self {
            ShortcutAction::Undo
            | ShortcutAction::Redo
            | ShortcutAction::Save
            | ShortcutAction::Copy
            | ShortcutAction::Cut
            | ShortcutAction::Paste
            | ShortcutAction::Duplicate
            | ShortcutAction::SelectAll
            | ShortcutAction::Delete => "Editing",
            ShortcutAction::AddTrack
            | ShortcutAction::AddInstrumentTrack
            | ShortcutAction::MoveTrackUp
            | ShortcutAction::MoveTrackDown => "Tracks",
            ShortcutAction::SplitAtPlayhead
            | ShortcutAction::JoinClips
            | ShortcutAction::ToggleArrangementLoop
            | ShortcutAction::ToggleClipLoop
            | ShortcutAction::ToggleClipMute
            | ShortcutAction::CreateClipFromSelection
            | ShortcutAction::CopyClipDrag
            | ShortcutAction::CopyClipDuplicate
            | ShortcutAction::EnvelopePoint => "Clips",
            ShortcutAction::ZoomToFit
            | ShortcutAction::ZoomToSelection
            | ShortcutAction::ZoomBack
            | ShortcutAction::TogglePlayback
            | ShortcutAction::QuickAdd
            | ShortcutAction::OverviewZoomIn
            | ShortcutAction::OverviewZoomOut
            | ShortcutAction::ToggleFullscreen
            | ShortcutAction::VisualMixPan => "View and transport",
            ShortcutAction::GridZoomIn | ShortcutAction::GridZoomOut | ShortcutAction::GridPan => {
                "Grid"
            }
            ShortcutAction::TogglePianoRollEditMode => "Piano roll",
            ShortcutAction::ToggleMetronome
            | ShortcutAction::MetronomeLouder
            | ShortcutAction::MetronomeQuieter => "Metronome",
            ShortcutAction::MidiLearn
            | ShortcutAction::ComputerKeyboard
            | ShortcutAction::Panic => "MIDI",
            ShortcutAction::GroupTracks
            | ShortcutAction::UngroupTracks
            | ShortcutAction::AddToGroup
            | ShortcutAction::RemoveFromGroup => "Groups",
            ShortcutAction::ToggleCueMarker
            | ShortcutAction::PreviousCueMarker
            | ShortcutAction::NextCueMarker => "Cue markers",
            ShortcutAction::FreezeTrack
            | ShortcutAction::BounceInPlace
            | ShortcutAction::RenameTrack => "Tracks",
            ShortcutAction::ShowTakeLanes
            | ShortcutAction::NextTake
            | ShortcutAction::PreviousTake => "Takes",
        }
    }

    /// Whether this action is bound to the mouse wheel rather than keys.
    pub fn is_wheel(&self) -> bool {
        matches!(
            self,
            ShortcutAction::OverviewZoomIn
                | ShortcutAction::OverviewZoomOut
                | ShortcutAction::GridZoomIn
                | ShortcutAction::GridZoomOut
        )
    }

    /// Whether this action belongs to the Grid's editor. It covers the rest
    /// of the window, so its gestures may also be bound elsewhere.
    pub fn is_grid(&self) -> bool {
        matches!(
            self,
            ShortcutAction::GridZoomIn | ShortcutAction::GridZoomOut | ShortcutAction::GridPan
        )
    }

    /// Whether this action is a mouse gesture.
    pub fn is_pointer(&self) -> bool {
        matches!(
            self,
            ShortcutAction::CopyClipDrag
                | ShortcutAction::CopyClipDuplicate
                | ShortcutAction::EnvelopePoint
                | ShortcutAction::VisualMixPan
                | ShortcutAction::GridPan
        )
    }

    /// The bindings this action ships with.
    pub fn default_combos(&self) -> Vec<KeyCombo> {
        let c = |key: &str| KeyCombo::new(key, true, false, false);
        let cs = |key: &str| KeyCombo::new(key, true, true, false);
        match self {
            ShortcutAction::Undo => vec![c("z")],
            ShortcutAction::Redo => vec![cs("z"), c("y")],
            ShortcutAction::Save => vec![c("s")],
            ShortcutAction::Copy => vec![c("c")],
            ShortcutAction::Cut => vec![c("x")],
            ShortcutAction::Paste => vec![c("v")],
            ShortcutAction::Duplicate => vec![c("d")],
            ShortcutAction::SelectAll => vec![c("a")],
            ShortcutAction::Delete => {
                vec![
                    KeyCombo::new("Delete", false, false, false),
                    KeyCombo::new("Backspace", false, false, false),
                ]
            }
            ShortcutAction::AddTrack => vec![c("t")],
            ShortcutAction::AddInstrumentTrack => vec![cs("t")],
            ShortcutAction::MoveTrackUp => vec![c("ArrowUp")],
            ShortcutAction::MoveTrackDown => vec![c("ArrowDown")],
            ShortcutAction::SplitAtPlayhead => vec![c("e")],
            ShortcutAction::JoinClips => vec![c("j")],
            ShortcutAction::ToggleArrangementLoop => vec![c("l")],
            ShortcutAction::ToggleClipLoop => vec![cs("l")],
            // Live's "0" deactivates the selected clips.
            ShortcutAction::ToggleClipMute => vec![KeyCombo::new("0", false, false, false)],
            ShortcutAction::CreateClipFromSelection => vec![c("m")],
            ShortcutAction::CopyClipDrag => vec![c(MOUSE_LEFT)],
            ShortcutAction::CopyClipDuplicate => vec![c(MOUSE_RIGHT)],
            ShortcutAction::EnvelopePoint => vec![KeyCombo::new(MOUSE_LEFT, false, false, true)],
            ShortcutAction::VisualMixPan | ShortcutAction::GridPan => {
                vec![KeyCombo::new(MOUSE_MIDDLE, false, false, false)]
            }
            ShortcutAction::GridZoomIn => vec![KeyCombo::new(WHEEL_UP, false, false, false)],
            ShortcutAction::GridZoomOut => vec![KeyCombo::new(WHEEL_DOWN, false, false, false)],
            ShortcutAction::ZoomToFit => vec![c("0")],
            ShortcutAction::ZoomToSelection => vec![KeyCombo::new("z", false, false, false)],
            ShortcutAction::ZoomBack => vec![KeyCombo::new("x", false, false, false)],
            ShortcutAction::TogglePlayback => vec![KeyCombo::new("Space", false, false, false)],
            ShortcutAction::TogglePianoRollEditMode => {
                vec![KeyCombo::new("b", false, false, false)]
            }
            ShortcutAction::QuickAdd => vec![c("p")],
            ShortcutAction::OverviewZoomIn => vec![KeyCombo::new(WHEEL_UP, true, false, false)],
            ShortcutAction::OverviewZoomOut => vec![KeyCombo::new(WHEEL_DOWN, true, false, false)],
            ShortcutAction::ToggleMetronome => vec![c("k")],
            ShortcutAction::MetronomeLouder => vec![cs("ArrowUp")],
            ShortcutAction::MetronomeQuieter => vec![cs("ArrowDown")],
            ShortcutAction::MidiLearn => vec![cs("k")],
            ShortcutAction::ComputerKeyboard => vec![KeyCombo::new("k", true, false, true)],
            ShortcutAction::Panic => vec![KeyCombo::new("p", true, false, true)],
            ShortcutAction::GroupTracks => vec![c("g")],
            ShortcutAction::UngroupTracks => vec![cs("g")],
            ShortcutAction::FreezeTrack => vec![cs("f")],
            // Ctrl+B stays free: bare B draws in the piano roll.
            ShortcutAction::BounceInPlace => vec![KeyCombo::new("b", true, false, true)],
            ShortcutAction::RenameTrack => vec![c("r")],
            ShortcutAction::ShowTakeLanes => vec![KeyCombo::new("u", true, false, true)],
            ShortcutAction::NextTake => vec![KeyCombo::new("ArrowDown", true, false, true)],
            ShortcutAction::PreviousTake => vec![KeyCombo::new("ArrowUp", true, false, true)],
            ShortcutAction::AddToGroup => vec![KeyCombo::new("g", true, false, true)],
            ShortcutAction::RemoveFromGroup => vec![KeyCombo::new("g", true, true, true)],
            // Live and Bitwig leave these unbound; arrows with Ctrl+Alt stay
            // with the desktop, which switches workspaces with them.
            ShortcutAction::ToggleCueMarker => vec![KeyCombo::new("m", true, false, true)],
            ShortcutAction::PreviousCueMarker => {
                vec![KeyCombo::new("ArrowLeft", false, true, true)]
            }
            ShortcutAction::NextCueMarker => vec![KeyCombo::new("ArrowRight", false, true, true)],
            // F11, as Bitwig and Live on Windows.
            ShortcutAction::ToggleFullscreen => vec![KeyCombo::new("F11", false, false, false)],
        }
    }

    /// The message this action dispatches to.
    pub fn message(&self) -> Message {
        match self {
            ShortcutAction::Undo => Message::Project(ProjectMsg::Undo),
            ShortcutAction::Redo => Message::Project(ProjectMsg::Redo),
            ShortcutAction::Save => Message::SaveProject,
            ShortcutAction::Copy => Message::Arrangement(ArrangementMsg::CopySelectedClips),
            ShortcutAction::Cut => Message::Arrangement(ArrangementMsg::CutSelectedClips),
            ShortcutAction::Paste => Message::Arrangement(ArrangementMsg::PasteClips),
            ShortcutAction::Duplicate => Message::DuplicatePressed,
            ShortcutAction::SelectAll => Message::SelectAllPressed,
            ShortcutAction::Delete => Message::DeleteKeyPressed,
            ShortcutAction::AddTrack => Message::Arrangement(ArrangementMsg::AddTrack),
            ShortcutAction::AddInstrumentTrack => {
                Message::Arrangement(ArrangementMsg::AddInstrumentTrack)
            }
            ShortcutAction::MoveTrackUp => {
                Message::Arrangement(ArrangementMsg::MoveSelectedTrackUp)
            }
            ShortcutAction::MoveTrackDown => {
                Message::Arrangement(ArrangementMsg::MoveSelectedTrackDown)
            }
            ShortcutAction::SplitAtPlayhead => Message::split_selected_at_playhead(),
            ShortcutAction::JoinClips => Message::join_selected_clips(),
            ShortcutAction::ToggleArrangementLoop => {
                Message::Transport(TransportMsg::ToggleArrangementLoop)
            }
            ShortcutAction::ToggleClipLoop => {
                Message::Arrangement(ArrangementMsg::ToggleSelectedClipLoop)
            }
            ShortcutAction::ToggleClipMute => {
                Message::Arrangement(ArrangementMsg::ToggleSelectedClipMute)
            }
            ShortcutAction::CreateClipFromSelection => Message::create_clip_from_selection(),
            // Mouse gestures are matched from the lanes' own events (see
            // CopyGestures); no key ever reaches these.
            ShortcutAction::CopyClipDrag | ShortcutAction::CopyClipDuplicate => {
                Message::DuplicatePressed
            }
            // Matched by the Visual Mix from its own events; nothing to send.
            // The Grid's are matched by its editor from its own events.
            ShortcutAction::VisualMixPan
            | ShortcutAction::EnvelopePoint
            | ShortcutAction::GridZoomIn
            | ShortcutAction::GridZoomOut
            | ShortcutAction::GridPan => Message::Tick,
            ShortcutAction::ZoomToFit => Message::View(ViewMsg::ZoomToFit),
            ShortcutAction::ZoomToSelection => Message::View(ViewMsg::ZoomToSelection),
            ShortcutAction::ZoomBack => Message::View(ViewMsg::ZoomBack),
            ShortcutAction::TogglePlayback => Message::Transport(TransportMsg::TogglePlayback),
            ShortcutAction::TogglePianoRollEditMode => {
                Message::PianoRoll(PianoRollMsg::ToggleEditMode)
            }
            ShortcutAction::QuickAdd => Message::OpenQuickAdd,
            // Wheel actions are matched from wheel events (see
            // WheelZoom); bound to a key instead, they zoom
            // the arrangement around its centre.
            ShortcutAction::OverviewZoomIn => Message::View(ViewMsg::ZoomIn),
            ShortcutAction::OverviewZoomOut => Message::View(ViewMsg::ZoomOut),
            ShortcutAction::ToggleMetronome => Message::Transport(TransportMsg::ToggleMetronome),
            ShortcutAction::MetronomeLouder => {
                Message::Transport(TransportMsg::NudgeMetronomeVolume(0.1))
            }
            ShortcutAction::MetronomeQuieter => {
                Message::Transport(TransportMsg::NudgeMetronomeVolume(-0.1))
            }
            ShortcutAction::GroupTracks => {
                Message::Arrangement(ArrangementMsg::GroupSelectedTracks)
            }
            ShortcutAction::UngroupTracks => Message::Arrangement(ArrangementMsg::UngroupSelected),
            ShortcutAction::AddToGroup => Message::AddSelectionToSelectedGroup,
            ShortcutAction::RemoveFromGroup => {
                Message::Arrangement(ArrangementMsg::RemoveSelectionFromGroup)
            }
            ShortcutAction::ToggleCueMarker => Message::CueMarker(CueMarkerMsg::Toggle),
            ShortcutAction::PreviousCueMarker => Message::CueMarker(CueMarkerMsg::Previous),
            ShortcutAction::NextCueMarker => Message::CueMarker(CueMarkerMsg::Next),
            ShortcutAction::ToggleFullscreen => Message::View(ViewMsg::ToggleFullscreen),
            ShortcutAction::FreezeTrack => Message::ToggleSelectedTrackFreeze,
            ShortcutAction::BounceInPlace => Message::BounceSelectedTrackInPlace,
            ShortcutAction::RenameTrack => Message::RenameSelectedTrack,
            ShortcutAction::ShowTakeLanes => Message::ToggleSelectedTrackTakeLanes,
            ShortcutAction::NextTake => {
                Message::Arrangement(ArrangementMsg::CycleTake { forward: true })
            }
            ShortcutAction::PreviousTake => {
                Message::Arrangement(ArrangementMsg::CycleTake { forward: false })
            }
            ShortcutAction::ComputerKeyboard => Message::ToggleComputerKeyboard,
            ShortcutAction::Panic => Message::Panic,
            ShortcutAction::MidiLearn => {
                Message::MidiMap(crate::app::midi_mapping::MidiMapMsg::ToggleLearn)
            }
        }
    }
}

/// Reads saved overrides, passing over actions this version does not have,
/// such as one a later version added.
pub fn known_overrides<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<HashMap<ShortcutAction, Vec<KeyCombo>>, D::Error> {
    let saved = HashMap::<String, Vec<KeyCombo>>::deserialize(deserializer)?;
    Ok(saved
        .into_iter()
        .filter_map(|(name, combos)| {
            let action = serde_json::from_value(serde_json::Value::String(name)).ok()?;
            Some((action, combos))
        })
        .collect())
}

/// The effective shortcut map: defaults plus the user's overrides. An
/// action with an override uses only the override's combos; resetting an
/// action drops its override.
#[derive(Debug, Clone, Default)]
pub struct Shortcuts {
    overrides: HashMap<ShortcutAction, Vec<KeyCombo>>,
}

impl Shortcuts {
    pub fn from_overrides(overrides: HashMap<ShortcutAction, Vec<KeyCombo>>) -> Self {
        Self { overrides }
    }

    /// Which action, if any, the key event triggers. Exact matches win
    /// over shift-loose ones (see [`KeyCombo::matches_event_with`]).
    pub fn action_for(
        &self,
        key: &Key,
        modifiers: Modifiers,
        on_macos: bool,
    ) -> Option<ShortcutAction> {
        let exact = ShortcutAction::ALL.iter().copied().find(|action| {
            self.combos_for(*action)
                .iter()
                .any(|combo| combo.matches_event_with(key, modifiers, on_macos, false))
        });
        exact.or_else(|| {
            ShortcutAction::ALL.iter().copied().find(|action| {
                self.combos_for(*action)
                    .iter()
                    .any(|combo| combo.matches_event_with(key, modifiers, on_macos, true))
            })
        })
    }

    pub fn combos_for(&self, action: ShortcutAction) -> Vec<KeyCombo> {
        self.overrides
            .get(&action)
            .cloned()
            .unwrap_or_else(|| action.default_combos())
    }

    /// Replace an action's combos. Passing the defaults (or an empty list)
    /// resets the action. A combo bound elsewhere, by default or by choice,
    /// is taken from that other action, so one combo cannot trigger two.
    pub fn set_binding(&mut self, action: ShortcutAction, combos: Vec<KeyCombo>) {
        let taken = if combos.is_empty() {
            action.default_combos()
        } else {
            combos.clone()
        };
        for &other in ShortcutAction::ALL {
            if other == action || other.is_grid() != action.is_grid() {
                continue;
            }
            let mut kept = self.combos_for(other);
            let held = kept.len();
            kept.retain(|combo| !taken.contains(combo));
            if kept.len() != held {
                // An action left with nothing stays unbound until reset.
                self.overrides.insert(other, kept);
            }
        }
        if combos.is_empty() || combos == action.default_combos() {
            self.overrides.remove(&action);
        } else {
            self.overrides.insert(action, combos);
        }
    }

    pub fn is_custom(&self, action: ShortcutAction) -> bool {
        self.overrides.contains_key(&action)
    }

    pub fn overrides(&self) -> &HashMap<ShortcutAction, Vec<KeyCombo>> {
        &self.overrides
    }
}

/// The mouse gestures that copy a clip, handed to the timeline lanes.
#[derive(Debug, Clone)]
pub struct CopyGestures {
    pub drag: Vec<KeyCombo>,
    pub duplicate: Vec<KeyCombo>,
}

impl Default for CopyGestures {
    fn default() -> Self {
        copy_gestures(&Shortcuts::default())
    }
}

impl CopyGestures {
    /// Whether a press of `button` with `modifiers` held copies the clip
    /// under it, and if so whether a click without a drag duplicates it.
    pub fn matching(
        &self,
        button: mouse::Button,
        modifiers: Modifiers,
        on_macos: bool,
    ) -> Option<bool> {
        let key = mouse_key(button)?;
        let bound = |combos: &[KeyCombo]| {
            combos
                .iter()
                .any(|combo| combo.matches_mouse(key, modifiers, on_macos))
        };
        if bound(&self.duplicate) {
            Some(true)
        } else {
            bound(&self.drag).then_some(false)
        }
    }
}

pub fn copy_gestures(shortcuts: &Shortcuts) -> CopyGestures {
    CopyGestures {
        drag: shortcuts.combos_for(ShortcutAction::CopyClipDrag),
        duplicate: shortcuts.combos_for(ShortcutAction::CopyClipDuplicate),
    }
}

/// The mouse gesture that adds a gain envelope point on the audio editor's
/// waveform, or removes the one under the pointer (Alt+click by default,
/// rebindable in Settings → Shortcuts).
#[derive(Debug, Clone, Default)]
pub struct EnvelopeGesture {
    pub combos: Vec<KeyCombo>,
}

impl EnvelopeGesture {
    /// Whether a press of `button` with `modifiers` held is the gesture.
    pub fn matching(&self, button: mouse::Button, modifiers: Modifiers, on_macos: bool) -> bool {
        mouse_key(button).is_some_and(|key| {
            self.combos
                .iter()
                .any(|combo| combo.matches_mouse(key, modifiers, on_macos))
        })
    }
}

pub fn envelope_gesture(shortcuts: &Shortcuts) -> EnvelopeGesture {
    EnvelopeGesture {
        combos: shortcuts.combos_for(ShortcutAction::EnvelopePoint),
    }
}

/// The wheel-zoom bindings plus the modifiers currently held, handed to
/// timeline widgets (overview, ruler, lanes, clip editors) so one wheel
/// gesture — Ctrl+WheelUp/Down by default, rebindable in Settings →
/// Shortcuts — zooms everywhere.
#[derive(Debug, Clone, Default)]
pub struct WheelZoom {
    pub combos: Vec<KeyCombo>,
    pub modifiers: Modifiers,
}

impl WheelZoom {
    /// Whether a wheel turn in `direction_up` matches a bound zoom combo.
    pub fn matches(&self, direction_up: bool, on_macos: bool) -> bool {
        self.combos
            .iter()
            .any(|combo| combo.matches_wheel(direction_up, self.modifiers, on_macos))
    }
}

/// Both wheel actions' combos plus the modifiers currently held.
pub fn wheel_zoom(shortcuts: &Shortcuts, held: Modifiers) -> WheelZoom {
    let mut combos = shortcuts.combos_for(ShortcutAction::OverviewZoomIn);
    combos.extend(shortcuts.combos_for(ShortcutAction::OverviewZoomOut));
    WheelZoom {
        combos,
        modifiers: held,
    }
}

/// The Grid editor's mouse gestures and the modifiers currently held.
#[derive(Debug, Clone, Default)]
pub struct GridGestures {
    zoom_in: Vec<KeyCombo>,
    zoom_out: Vec<KeyCombo>,
    pan: Vec<KeyCombo>,
    modifiers: Modifiers,
}

impl GridGestures {
    /// Whether a wheel turn zooms in (`Some(true)`), out, or neither.
    pub fn zoom(&self, direction_up: bool, on_macos: bool) -> Option<bool> {
        let bound = |combos: &[KeyCombo]| {
            combos
                .iter()
                .any(|combo| combo.matches_wheel(direction_up, self.modifiers, on_macos))
        };
        if bound(&self.zoom_in) {
            Some(true)
        } else {
            bound(&self.zoom_out).then_some(false)
        }
    }

    /// The modifiers currently held.
    pub fn held(&self) -> Modifiers {
        self.modifiers
    }

    /// Whether pressing `button` now drags the view.
    pub fn pans(&self, button: mouse::Button, on_macos: bool) -> bool {
        pointer_bound(&self.pan, button, self.modifiers, on_macos)
    }
}

pub fn grid_gestures(shortcuts: &Shortcuts, held: Modifiers) -> GridGestures {
    GridGestures {
        zoom_in: shortcuts.combos_for(ShortcutAction::GridZoomIn),
        zoom_out: shortcuts.combos_for(ShortcutAction::GridZoomOut),
        pan: shortcuts.combos_for(ShortcutAction::GridPan),
        modifiers: held,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctrl() -> Modifiers {
        Modifiers::CTRL
    }

    #[test]
    fn zero_mutes_the_selected_clips_and_command_zero_still_zooms() {
        let shortcuts = Shortcuts::default();
        let zero = Key::Character("0".into());
        assert_eq!(
            shortcuts.action_for(&zero, Modifiers::empty(), false),
            Some(ShortcutAction::ToggleClipMute)
        );
        assert_eq!(
            shortcuts.action_for(&zero, ctrl(), false),
            Some(ShortcutAction::ZoomToFit)
        );
        assert!(matches!(
            ShortcutAction::ToggleClipMute.message(),
            Message::Arrangement(ArrangementMsg::ToggleSelectedClipMute)
        ));
    }

    #[test]
    fn defaults_match_the_historic_bindings() {
        let shortcuts = Shortcuts::default();
        let key = |c: &str| Key::Character(c.into());
        assert_eq!(
            shortcuts.action_for(&key("d"), ctrl(), false),
            Some(ShortcutAction::Duplicate)
        );
        assert_eq!(
            shortcuts.action_for(&Key::Named(Named::Delete), Modifiers::empty(), false),
            Some(ShortcutAction::Delete)
        );
        assert_eq!(
            shortcuts.action_for(&Key::Named(Named::Space), Modifiers::empty(), false),
            Some(ShortcutAction::TogglePlayback)
        );
        assert_eq!(
            shortcuts.action_for(&key("z"), Modifiers::empty(), false),
            Some(ShortcutAction::ZoomToSelection)
        );
        // Ctrl+Z is undo, not zoom.
        assert_eq!(
            shortcuts.action_for(&key("z"), ctrl(), false),
            Some(ShortcutAction::Undo)
        );
        // An unrelated key triggers nothing.
        assert_eq!(shortcuts.action_for(&key("q"), ctrl(), false), None);
    }

    #[test]
    fn a_rebound_action_stops_answering_its_default_key() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.set_binding(
            ShortcutAction::Duplicate,
            vec![KeyCombo::new("p", true, false, false)],
        );
        assert_eq!(
            shortcuts.action_for(&Key::Character("p".into()), ctrl(), false),
            Some(ShortcutAction::Duplicate)
        );
        assert_eq!(
            shortcuts.action_for(&Key::Character("d".into()), ctrl(), false),
            None
        );
        assert!(shortcuts.is_custom(ShortcutAction::Duplicate));
    }

    #[test]
    fn resetting_restores_the_default() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.set_binding(
            ShortcutAction::Duplicate,
            vec![KeyCombo::new("p", true, false, false)],
        );
        shortcuts.set_binding(
            ShortcutAction::Duplicate,
            ShortcutAction::Duplicate.default_combos(),
        );
        assert!(!shortcuts.is_custom(ShortcutAction::Duplicate));
        assert_eq!(
            shortcuts.action_for(&Key::Character("d".into()), ctrl(), false),
            Some(ShortcutAction::Duplicate)
        );
    }

    #[test]
    fn one_combo_cannot_trigger_two_actions() {
        let mut shortcuts = Shortcuts::default();
        // Bind Copy to Ctrl+D, which Duplicate owns by default.
        shortcuts.set_binding(
            ShortcutAction::Copy,
            vec![KeyCombo::new("d", true, false, false)],
        );
        assert_eq!(
            shortcuts.action_for(&Key::Character("d".into()), ctrl(), false),
            Some(ShortcutAction::Copy)
        );
    }

    #[test]
    fn pure_modifier_presses_are_not_shortcuts() {
        assert!(KeyCombo::from_event(&Key::Named(Named::Control), ctrl(), false).is_none());
        assert!(KeyCombo::from_event(&Key::Named(Named::Shift), Modifiers::SHIFT, false).is_none());
    }

    #[test]
    fn wheel_actions_default_to_ctrl_wheel() {
        let shortcuts = Shortcuts::default();
        assert!(ShortcutAction::OverviewZoomIn.is_wheel());
        assert!(ShortcutAction::OverviewZoomOut.is_wheel());
        assert!(!ShortcutAction::Duplicate.is_wheel());
        let zooms = |up, held| wheel_zoom(&shortcuts, held).matches(up, false);
        assert!(zooms(true, ctrl()));
        assert!(zooms(false, ctrl()));
        // Plain wheel and Shift+Ctrl+wheel are not bound by default.
        assert!(!zooms(true, Modifiers::empty()));
        assert!(!zooms(true, ctrl() | Modifiers::SHIFT));
        // Wheel combos never answer key events.
        assert_eq!(
            shortcuts.action_for(&Key::Character(WHEEL_UP.into()), ctrl(), false),
            None
        );
    }

    #[test]
    fn wheel_binding_can_be_rebound_and_labels_pretty_print() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.set_binding(
            ShortcutAction::OverviewZoomIn,
            vec![KeyCombo::new(WHEEL_UP, false, false, false)],
        );
        let zooms = |up, held| wheel_zoom(&shortcuts, held).matches(up, false);
        assert!(zooms(true, Modifiers::empty()));
        assert!(!zooms(true, ctrl()));
        assert!(shortcuts.is_custom(ShortcutAction::OverviewZoomIn));
        assert_eq!(
            KeyCombo::new(WHEEL_UP, true, false, false).label(false),
            "Ctrl+Wheel ↑"
        );
        assert_eq!(
            KeyCombo::new(WHEEL_DOWN, true, false, false).label(false),
            "Ctrl+Wheel ↓"
        );
        // A wheel combo survives a serde round-trip (ui.json overrides).
        let json = serde_json::to_string(&KeyCombo::new(WHEEL_UP, true, false, false)).unwrap();
        let back: KeyCombo = serde_json::from_str(&json).unwrap();
        assert_eq!(back, KeyCombo::new(WHEEL_UP, true, false, false));
    }

    #[test]
    fn copy_gestures_default_to_the_command_modifier_and_either_button() {
        let gestures = CopyGestures::default();
        let press = |button, held| gestures.matching(button, held, false);
        assert_eq!(press(mouse::Button::Left, ctrl()), Some(false));
        assert_eq!(press(mouse::Button::Right, ctrl()), Some(true));
        assert_eq!(press(mouse::Button::Left, Modifiers::empty()), None);
        assert_eq!(press(mouse::Button::Left, ctrl() | Modifiers::SHIFT), None);
        assert_eq!(press(mouse::Button::Middle, ctrl()), None);
    }

    #[test]
    fn a_rebound_copy_gesture_replaces_the_default_one() {
        let mut shortcuts = Shortcuts::default();
        let alt_left = KeyCombo::pointer(mouse::Button::Left, Modifiers::ALT, false).unwrap();
        assert_eq!(alt_left.label(false), "Alt+Left button");
        shortcuts.set_binding(ShortcutAction::CopyClipDrag, vec![alt_left]);
        let gestures = copy_gestures(&shortcuts);
        assert_eq!(
            gestures.matching(mouse::Button::Left, Modifiers::ALT, false),
            Some(false)
        );
        assert_eq!(gestures.matching(mouse::Button::Left, ctrl(), false), None);
    }

    #[test]
    fn a_plain_or_shift_click_is_never_a_gesture() {
        for held in [Modifiers::empty(), Modifiers::SHIFT] {
            assert!(KeyCombo::pointer(mouse::Button::Left, held, false).is_none());
        }
    }

    #[test]
    fn taking_another_actions_default_combo_leaves_that_one_unbound() {
        let mut shortcuts = Shortcuts::default();
        // Ctrl+C belongs to Copy, listed before Duplicate.
        let ctrl_c = KeyCombo::new("c", true, false, false);
        shortcuts.set_binding(ShortcutAction::Duplicate, vec![ctrl_c]);
        let key = Key::Character("c".into());
        assert_eq!(
            shortcuts.action_for(&key, ctrl(), false),
            Some(ShortcutAction::Duplicate)
        );
        assert!(shortcuts.combos_for(ShortcutAction::Copy).is_empty());

        shortcuts.set_binding(ShortcutAction::Copy, Vec::new());

        assert_eq!(
            shortcuts.action_for(&key, ctrl(), false),
            Some(ShortcutAction::Copy)
        );
        assert!(shortcuts.combos_for(ShortcutAction::Duplicate).is_empty());
    }
}
