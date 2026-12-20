//! Off-callback storage exchanges retain complete owners for one pending content edit.

use std::sync::{
    atomic::{fence, Ordering},
    Arc,
};

use foniq_core::automation::AutomationLane;
use foniq_core::id::{ClipId, LaneId, TrackId};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::playback_source::{
    EngineClip, EngineNoteClip, NoteInsertionStorage, PreparedPlaybackSource,
};
use foniq_core::midi::MidiNote;
use foniq_core::perform::GrooveGrid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipInsertionTarget {
    Clip(ClipId),
    AutomationLane(LaneId),
}

#[derive(Clone)]
pub struct ClipInsertionId(Arc<()>);

impl PartialEq for ClipInsertionId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ClipInsertionId {}

impl std::fmt::Debug for ClipInsertionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ClipInsertionId")
            .field(&Arc::as_ptr(&self.0))
            .finish()
    }
}

struct ClipStorage<T> {
    live: Vec<T>,
    removed: Vec<T>,
}

impl<T> ClipStorage<T> {
    fn new(capacity: usize) -> Self {
        Self {
            live: Vec::with_capacity(capacity),
            removed: Vec::with_capacity(capacity),
        }
    }

    fn install_if_needed(&mut self, live: &mut Vec<T>, removed: &mut Vec<T>) -> bool {
        let required = live.len().saturating_add(1);
        if live.capacity() >= required && removed.capacity() >= required {
            return true;
        }
        if self.live.capacity() < required || self.removed.capacity() < required {
            return false;
        }
        // Only current engine values move. Empty old allocations stay inside
        // the complete return owner, including the removal staging allocation.
        debug_assert!(self.live.is_empty());
        debug_assert!(self.removed.is_empty());
        debug_assert!(removed.is_empty());
        self.live.append(live);
        std::mem::swap(live, &mut self.live);
        std::mem::swap(removed, &mut self.removed);
        true
    }
}

#[derive(Clone, Copy, Debug)]
enum ClipInsertionKind {
    Audio,
    NoteClip,
    NoteValue,
    AutomationLane,
}

enum ClipInsertionStorage {
    Audio(ClipStorage<EngineClip>),
    NoteClip(ClipStorage<EngineNoteClip>),
    NoteValue(NoteInsertionStorage),
    AutomationLane(Vec<AutomationLane>),
}

impl ClipInsertionStorage {
    fn new(kind: ClipInsertionKind, capacity: usize) -> Self {
        match kind {
            ClipInsertionKind::Audio => Self::Audio(ClipStorage::new(capacity)),
            ClipInsertionKind::NoteClip => Self::NoteClip(ClipStorage::new(capacity)),
            ClipInsertionKind::NoteValue => Self::NoteValue(NoteInsertionStorage::new(capacity)),
            ClipInsertionKind::AutomationLane => Self::AutomationLane(Vec::with_capacity(capacity)),
        }
    }

    fn kind(&self) -> ClipInsertionKind {
        match self {
            Self::Audio(_) => ClipInsertionKind::Audio,
            Self::NoteClip(_) => ClipInsertionKind::NoteClip,
            Self::NoteValue(_) => ClipInsertionKind::NoteValue,
            Self::AutomationLane(_) => ClipInsertionKind::AutomationLane,
        }
    }
}

pub(crate) enum ClipInsertionDelta {
    Audio(EngineClip),
    NoteClip(EngineNoteClip),
    NoteValue(MidiNote),
    AutomationLane(AutomationLane),
}

/// Required sender-owned control. Construct only outside the audio callback.
///
/// Capacity is a hint, never a content limit or a snapshot of clip values.
/// Native consumers must fulfill every ClipInsertionStorageRequested event.
/// A pending exchange pauses later FIFO commands, including NoteOff, but not
/// the transport ring; serving its request is required for progress even when
/// its target is stale.
#[must_use = "send the prepared control with AddClip or drop it off callback"]
pub struct PreparedClipInsertion {
    pub(crate) id: ClipInsertionId,
    sender: Option<Producer<ClipInsertionStorage>>,
    receiver: Consumer<ClipInsertionStorage>,
    storage: ClipInsertionStorage,
    reply: Option<ClipInsertionStorage>,
    pub(crate) clip: Option<ClipInsertionDelta>,
    pub(crate) target: Option<(TrackId, ClipInsertionTarget)>,
    /// The Audio Clip inserted is a take to listen to.
    pub(crate) audition: bool,
    /// The Audio Clip inserted starts switched off.
    pub(crate) muted: bool,
}

impl PreparedClipInsertion {
    pub fn new() -> Box<Self> {
        Self::with_capacity(1)
    }

    pub fn with_capacity(capacity: usize) -> Box<Self> {
        // The interpolation table is built here, on the sending thread, so the
        // first block that reads the clip never builds it on the audio thread.
        foniq_core::sinc::prepare();
        Self::prepare(ClipInsertionKind::Audio, capacity, None)
    }

    fn prepare(
        kind: ClipInsertionKind,
        capacity: usize,
        clip: Option<ClipInsertionDelta>,
    ) -> Box<Self> {
        let (sender, receiver) = RingBuffer::new(1);
        Box::new(Self {
            id: ClipInsertionId(Arc::new(())),
            sender: Some(sender),
            receiver,
            storage: ClipInsertionStorage::new(kind, capacity),
            reply: None,
            clip,
            target: None,
            audition: false,
            muted: false,
        })
    }

    /// Marks the Audio Clip this inserts as a take to listen to: the track
    /// plays its auditioned Clips alone until they are removed.
    pub fn for_audition(mut self: Box<Self>) -> Box<Self> {
        self.audition = true;
        self
    }

    /// Inserts the Audio Clip switched off.
    pub fn with_muted(mut self: Box<Self>, muted: bool) -> Box<Self> {
        self.muted = muted;
        self
    }

    pub fn id(&self) -> ClipInsertionId {
        self.id.clone()
    }

    pub(crate) fn try_apply(
        &mut self,
        source: &mut PreparedPlaybackSource,
    ) -> ClipInsertionAttempt {
        let Some((_, target)) = self.target else {
            return ClipInsertionAttempt::MissingClip;
        };
        // Replacing the first existing ID never needs more outer storage,
        // even when the channel is exactly full or the target changes.
        let replacement_index = match self.clip.as_ref() {
            Some(ClipInsertionDelta::AutomationLane(lane)) => source
                .automation
                .iter()
                .position(|current| current.id == lane.id),
            _ => None,
        };
        if let Some(index) = replacement_index {
            let Some(ClipInsertionDelta::AutomationLane(lane)) = self.clip.take() else {
                return ClipInsertionAttempt::MissingClip;
            };
            return ClipInsertionAttempt::Applied(Some(std::mem::replace(
                &mut source.automation[index],
                lane,
            )));
        }
        let storage = self.reply.as_mut().unwrap_or(&mut self.storage);
        let Some(delta) = self.clip.as_ref() else {
            return ClipInsertionAttempt::MissingClip;
        };
        let (ready, length) = match (storage, delta, target) {
            (
                ClipInsertionStorage::Audio(storage),
                ClipInsertionDelta::Audio(_),
                ClipInsertionTarget::Clip(_),
            ) => (
                storage.install_if_needed(&mut source.clips, &mut source.removed_audio_clips),
                source.clips.len(),
            ),
            (
                ClipInsertionStorage::NoteClip(storage),
                ClipInsertionDelta::NoteClip(_),
                ClipInsertionTarget::Clip(_),
            ) => (
                storage.install_if_needed(&mut source.note_clips, &mut source.removed_note_clips),
                source.note_clips.len(),
            ),
            (
                ClipInsertionStorage::NoteValue(storage),
                ClipInsertionDelta::NoteValue(_),
                ClipInsertionTarget::Clip(clip_id),
            ) => {
                let Some(clip) = source.note_clips.iter_mut().find(|clip| clip.id == clip_id)
                else {
                    return ClipInsertionAttempt::MissingClip;
                };
                (storage.install_if_needed(clip), clip.notes.len())
            }
            (
                ClipInsertionStorage::AutomationLane(storage),
                ClipInsertionDelta::AutomationLane(_),
                ClipInsertionTarget::AutomationLane(_),
            ) => {
                let required = source.automation.len().saturating_add(1);
                let ready = if source.automation.capacity() >= required {
                    true
                } else if storage.capacity() >= required {
                    debug_assert!(storage.is_empty());
                    storage.append(&mut source.automation);
                    std::mem::swap(storage, &mut source.automation);
                    true
                } else {
                    false
                };
                (ready, source.automation.len())
            }
            // Private preparation keeps delta, target and storage kinds paired;
            // a mismatch leaves the delta with its owner, which reports it.
            _ => return ClipInsertionAttempt::MissingClip,
        };
        if !ready {
            return ClipInsertionAttempt::NeedsCapacity(length.saturating_add(1));
        }
        let Some(delta) = self.clip.take() else {
            return ClipInsertionAttempt::MissingClip;
        };
        match delta {
            ClipInsertionDelta::Audio(clip) => source.clips.push(clip),
            ClipInsertionDelta::NoteClip(clip) => source.note_clips.push(clip),
            ClipInsertionDelta::NoteValue(note) => {
                // A note value always targets its clip, and the admitted clip is
                // still current; otherwise the value stays with its owner.
                let found = match target {
                    ClipInsertionTarget::Clip(clip_id) => {
                        source.note_clips.iter_mut().find(|clip| clip.id == clip_id)
                    }
                    _ => None,
                };
                let Some(clip) = found else {
                    self.clip = Some(ClipInsertionDelta::NoteValue(note));
                    return ClipInsertionAttempt::MissingClip;
                };
                clip.push_note(note);
            }
            ClipInsertionDelta::AutomationLane(lane) => source.automation.push(lane),
        }
        ClipInsertionAttempt::Applied(None)
    }

    pub(crate) fn affects_length(&self) -> bool {
        matches!(
            self.storage,
            ClipInsertionStorage::Audio(_) | ClipInsertionStorage::NoteClip(_)
        )
    }

    /// The request for more storage; `None` when the command has no target or
    /// its one request was already made.
    pub(crate) fn request(&mut self, required: usize) -> Option<ClipInsertionStorageRequest> {
        let (track_id, target) = self.target?;
        Some(ClipInsertionStorageRequest {
            id: self.id.clone(),
            track_id,
            target,
            capacity: required.checked_mul(2).unwrap_or(required),
            kind: self.storage.kind(),
            sender: self.sender.take()?,
        })
    }

    pub(crate) fn receive(&mut self) -> ClipInsertionReply {
        if self.reply.is_some() {
            return ClipInsertionReply::Ready;
        }
        if let Ok(reply) = self.receiver.pop() {
            self.reply = Some(reply);
            return ClipInsertionReply::Ready;
        }
        if !self.receiver.is_abandoned() {
            return ClipInsertionReply::Waiting;
        }
        // rtrb permits a final push followed by producer destruction. Its
        // documented Acquire fence/recheck closes the preceding empty race.
        fence(Ordering::Acquire);
        if let Ok(reply) = self.receiver.pop() {
            self.reply = Some(reply);
            ClipInsertionReply::Ready
        } else {
            ClipInsertionReply::Abandoned
        }
    }
}

/// A note clip and its complete storage exchange, prepared off callback.
///
/// The private wrapper cannot be used as an audio control. A clip that already
/// has notes carries them with [`Self::with_notes`], so the whole clip costs
/// one storage exchange; AddNote is for single edits.
#[must_use = "send this prepared note clip or drop it off callback"]
pub struct PreparedNoteClipInsertion(Box<PreparedClipInsertion>);

impl PreparedNoteClipInsertion {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        clip_id: ClipId,
        position_beats: f64,
        duration_beats: f64,
        start_marker_beats: f64,
        loop_enabled: bool,
        loop_start_beats: f64,
        loop_end_beats: f64,
        groove_grid: GrooveGrid,
    ) -> Self {
        Self::with_capacity(
            clip_id,
            position_beats,
            duration_beats,
            start_marker_beats,
            loop_enabled,
            loop_start_beats,
            loop_end_beats,
            groove_grid,
            1,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_capacity(
        clip_id: ClipId,
        position_beats: f64,
        duration_beats: f64,
        start_marker_beats: f64,
        loop_enabled: bool,
        loop_start_beats: f64,
        loop_end_beats: f64,
        groove_grid: GrooveGrid,
        capacity: usize,
    ) -> Self {
        let finite = |value: f64| if value.is_finite() { value } else { 0.0 };
        let (position_beats, duration_beats, start_marker_beats) = (
            finite(position_beats),
            finite(duration_beats),
            finite(start_marker_beats),
        );
        let (loop_start_beats, loop_end_beats) = (finite(loop_start_beats), finite(loop_end_beats));
        let clip = EngineNoteClip::new(
            clip_id,
            position_beats,
            duration_beats,
            Vec::new(),
            start_marker_beats,
            loop_enabled,
            loop_start_beats,
            loop_end_beats,
            groove_grid,
        );
        Self(PreparedClipInsertion::prepare(
            ClipInsertionKind::NoteClip,
            capacity,
            Some(ClipInsertionDelta::NoteClip(clip)),
        ))
    }

    pub fn with_notes(mut self, notes: Vec<MidiNote>) -> Self {
        if let Some(ClipInsertionDelta::NoteClip(clip)) = self.0.clip.as_mut() {
            clip.replace_notes(notes);
        }
        self
    }

    /// Inserts the note clip switched off.
    /// The wheels and aftertouch written in the clip.
    pub fn with_controllers(
        mut self,
        controllers: Vec<foniq_core::midi_expression::ControllerEvent>,
    ) -> Self {
        if let Some(ClipInsertionDelta::NoteClip(clip)) = self.0.clip.as_mut() {
            clip.controllers = controllers;
        }
        self
    }

    pub fn with_muted(mut self, muted: bool) -> Self {
        if let Some(ClipInsertionDelta::NoteClip(clip)) = self.0.clip.as_mut() {
            clip.muted = muted;
        }
        self
    }

    pub fn id(&self) -> ClipInsertionId {
        self.0.id()
    }

    pub(crate) fn into_control(self) -> (ClipId, Box<PreparedClipInsertion>) {
        // The wrapper always owns one note clip; a fresh id is the fallback.
        let id = match self.0.clip.as_ref() {
            Some(ClipInsertionDelta::NoteClip(clip)) => clip.id,
            _ => ClipId::new(),
        };
        (id, self.0)
    }
}

/// One original note value and its complete storage exchange, prepared off callback.
#[must_use = "send this prepared note or drop it off callback"]
pub struct PreparedNoteInsertion(Box<PreparedClipInsertion>);

impl PreparedNoteInsertion {
    pub fn new(note: MidiNote) -> Self {
        Self::with_capacity(note, 1)
    }

    pub fn with_capacity(mut note: MidiNote, capacity: usize) -> Self {
        finite_note(&mut note);
        Self(PreparedClipInsertion::prepare(
            ClipInsertionKind::NoteValue,
            capacity,
            Some(ClipInsertionDelta::NoteValue(note)),
        ))
    }

    pub fn id(&self) -> ClipInsertionId {
        self.0.id()
    }

    pub(crate) fn into_control(self) -> Box<PreparedClipInsertion> {
        self.0
    }
}

/// A note whose times are numbers: a NaN start or length is read as zero.
pub(crate) fn finite_note(note: &mut MidiNote) {
    for beat in [&mut note.start_beat, &mut note.duration_beats] {
        if !beat.is_finite() {
            *beat = 0.0;
        }
    }
}

/// One original whole lane and its outer storage, prepared off callback.
#[must_use = "send this prepared lane or drop it off callback"]
pub struct PreparedAutomationLaneInsertion(Box<PreparedClipInsertion>);

impl PreparedAutomationLaneInsertion {
    pub fn new(lane: AutomationLane) -> Self {
        Self::with_capacity(lane, 1)
    }

    pub fn with_capacity(mut lane: AutomationLane, capacity: usize) -> Self {
        // Built on the sending thread, where this may allocate. A point that is
        // not a number has no place on the timeline and none in the output; a
        // lane handed over out of order is put in order.
        lane.points
            .retain(|point| point.beat.is_finite() && point.value.is_finite());
        for point in &mut lane.points {
            if !point.curve.is_finite() {
                point.curve = 0.0;
            }
        }
        if !lane.points.is_sorted_by(|a, b| a.beat <= b.beat) {
            lane.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        }
        Self(PreparedClipInsertion::prepare(
            ClipInsertionKind::AutomationLane,
            capacity,
            Some(ClipInsertionDelta::AutomationLane(lane)),
        ))
    }

    pub fn id(&self) -> ClipInsertionId {
        self.0.id()
    }

    pub(crate) fn into_control(self) -> (LaneId, Box<PreparedClipInsertion>) {
        // The wrapper always owns one original lane; a fresh id is the fallback.
        let id = match self.0.clip.as_ref() {
            Some(ClipInsertionDelta::AutomationLane(lane)) => lane.id,
            _ => LaneId::new(),
        };
        (id, self.0)
    }
}

pub(crate) enum ClipInsertionAttempt {
    Applied(Option<AutomationLane>),
    NeedsCapacity(usize),
    MissingClip,
}

pub(crate) enum ClipInsertionReply {
    Ready,
    Waiting,
    Abandoned,
}

/// Consume this on the UI/native event-consumer thread, including stale targets.
/// Dropping it unfulfilled makes the pending command fail with Abandoned.
#[must_use = "fulfill off callback or explicitly abandon the original edit"]
pub struct ClipInsertionStorageRequest {
    pub id: ClipInsertionId,
    pub track_id: TrackId,
    pub target: ClipInsertionTarget,
    capacity: usize,
    kind: ClipInsertionKind,
    sender: Producer<ClipInsertionStorage>,
}

impl ClipInsertionStorageRequest {
    /// Allocate synchronously on the UI/native consumer thread and reply through
    /// the independent mailbox. Never call this inside an audio callback or
    /// replace it with a command queued behind the blocked original edit.
    pub fn fulfill(mut self) {
        // A consumer may already be destroyed. Even a successful orphaned push
        // remains owned by this producer and is destroyed here off callback.
        let _ = self
            .sender
            .push(ClipInsertionStorage::new(self.kind, self.capacity));
    }
}

impl std::fmt::Debug for ClipInsertionStorageRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipInsertionStorageRequest")
            .field("id", &self.id)
            .field("track_id", &self.track_id)
            .field("kind", &self.kind)
            .field("target", &self.target)
            .field("capacity", &self.capacity)
            .finish()
    }
}

impl PartialEq for ClipInsertionStorageRequest {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipInsertionOutcome {
    Applied,
    MissingTrack,
    MissingClip,
    MissingChannel,
    Abandoned,
}

/// Every displaced/rejected owner and the final mailbox endpoint stay alive
/// until this complete payload is destroyed outside the audio callback.
#[must_use = "retain or destroy the complete insertion owner off callback"]
pub struct CompletedClipInsertion {
    pub track_id: TrackId,
    pub target: ClipInsertionTarget,
    pub outcome: ClipInsertionOutcome,
    pub(crate) owner: Box<PreparedClipInsertion>,
}

impl CompletedClipInsertion {
    pub fn id(&self) -> ClipInsertionId {
        self.owner.id()
    }
}

impl std::fmt::Debug for CompletedClipInsertion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CompletedClipInsertion")
            .field("id", &self.owner.id)
            .field("track_id", &self.track_id)
            .field("kind", &self.owner.storage.kind())
            .field("target", &self.target)
            .field("outcome", &self.outcome)
            .finish()
    }
}

impl PartialEq for CompletedClipInsertion {
    fn eq(&self, other: &Self) -> bool {
        self.owner.id == other.owner.id && self.outcome == other.outcome
    }
}

#[cfg(test)]
#[path = "note_clip_insertion_owner_tests.rs"]
mod note_owner_tests;

#[cfg(test)]
#[path = "note_value_insertion_owner_tests.rs"]
mod note_value_owner_tests;

#[cfg(test)]
#[path = "automation_lane_insertion_owner_tests.rs"]
mod automation_lane_owner_tests;

#[cfg(test)]
#[path = "clip_insertion_audio_contract_tests.rs"]
mod audio_contract_tests;
