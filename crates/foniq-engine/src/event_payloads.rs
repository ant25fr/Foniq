//! Engine-event payload values.

use super::*;

#[derive(Debug, PartialEq)]
pub struct SourceNoteInputEvent {
    pub track_id: TrackId,
    pub pitch: u8,
    pub velocity: u8,
    pub on: bool,
    pub position: SourceRecordingPosition,
}

#[derive(Debug, PartialEq)]
pub struct MeteringEvent {
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
}

#[derive(Debug, PartialEq)]
pub struct TrackMeterEvent {
    pub track_id: TrackId,
    pub peak_l: f32,
    pub peak_r: f32,
}

#[derive(Debug, PartialEq)]
pub struct TrackNoteActivityEvent {
    pub track_id: TrackId,
    pub triggered_notes: u128,
}

#[derive(Debug, PartialEq)]
pub struct TrackMuteChangedEvent {
    pub track_id: TrackId,
    pub muted: bool,
    pub effective_at_samples: u64,
}

#[derive(Debug, PartialEq)]
pub struct AutomationOverrideChangedEvent {
    pub track_id: TrackId,
    pub target: foniq_core::automation::AutomationTarget,
    pub overridden: bool,
}

#[derive(Debug, PartialEq)]
pub struct AutomationGestureChangedEvent {
    pub track_id: TrackId,
    pub target: foniq_core::automation::AutomationTarget,
    pub normalized_value: f32,
    pub phase: AutomationGesturePhase,
    pub effective_at_samples: u64,
}

#[derive(Debug, PartialEq)]
pub struct InstrumentNoteInputEvent {
    pub track_id: TrackId,
    pub pitch: u8,
    pub velocity: u8,
    pub on: bool,
    pub effective_at_samples: u64,
}

#[derive(Debug, PartialEq)]
pub struct PerformanceCaptureStartedEvent {
    pub offsets: std::sync::Arc<[(TrackId, u32)]>,
    pub effective_at_samples: u64,
}
