//! Prepared ownership and parameter commands delivered to the real-time engine.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::effect::EffectType;
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote};
use foniq_core::perform::MusicalBoundary;
use foniq_core::perform::{GrooveGrid, SwingAmount, SwingOffset};
use foniq_core::track::DrumPadState;
use foniq_dsp::effect::AudioEffect;
use foniq_instruments::Instrument;
use std::sync::Arc;

use crate::playback_source::PreparedClipPlayback;

/// Automatic start policy selected by the Browser audition treatment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditionStart {
    Immediate,
    NextBar,
}

/// Commands sent from the UI thread to the audio engine (via rtrb).
///
/// These are pushed into an `rtrb::Producer<EngineCommand>` on the UI side
/// and drained from an `rtrb::Consumer<EngineCommand>` inside the real-time
/// audio callback.  Every variant must be safe to construct on the UI thread
/// and safe to drop on the audio thread without blocking.
pub enum EngineCommand {
    UpdateAutomationRouting(Box<crate::routing::PreparedRouting>),
    RejectRoutingUpdate {
        reason: String,
    },
    ResumeDeviceReconfiguration {
        device: crate::engine::reconfiguration::DeviceReconfiguration,
        routing: Box<crate::routing::PreparedRouting>,
    },
    RejectDeviceReconfiguration {
        device: crate::engine::reconfiguration::DeviceReconfiguration,
        reason: String,
    },
    SetRouting(Box<crate::routing::PreparedRouting>),
    /// Start playback from the current transport position.
    Play,
    /// [`Self::Play`] from a stopped transport behind `bars` of count-in,
    /// clicked while the song holds its position.
    PlayWithCountIn {
        bars: u8,
    },
    /// Stop playback (transport position is preserved).
    Stop,
    /// Seek the transport to an absolute sample position.
    Seek(u64),
    /// Seek to `to` when playback reaches `at`, as a jump quantized to the
    /// beat or the bar. Without playback of Arrange, or once `at` has passed,
    /// it is a seek.
    QueueJump {
        at: u64,
        to: u64,
    },
    /// Change the project tempo.
    SetBpm(f64),
    /// Click on every beat while the transport plays.
    SetMetronome(bool),
    /// Level of the click, 0 to 2 where 1 is the normal level.
    SetMetronomeVolume(f32),
    /// Starts the master's loudness measure again.
    ResetLoudness,
    /// Whether playing from a stop starts that measure again.
    SetLoudnessRestarts(bool),
    /// Arrange's time signatures.
    SetMeterMap(foniq_core::meter::MeterMap),
    /// Add, edit or remove (`None`) one of a channel's modulators.
    SetModulator {
        track_id: TrackId,
        slot: u8,
        settings: Option<foniq_core::modulation::ModulatorSettings>,
    },
    /// Set or remove one parameter a modulator moves.
    SetModulationLink {
        track_id: TrackId,
        slot: u8,
        link: u8,
        value: Option<foniq_core::modulation::ModulationLink>,
    },
    /// Set Project Swing for generated events and opted-in MIDI clips.
    SetProjectSwing(SwingAmount),
    /// All tracks in a row share one engine-owned launch boundary.
    QueueClips {
        clips: Vec<Box<PreparedClipPlayback>>,
        quantization: MusicalBoundary,
    },
    /// [`Self::QueueClips`] for one exact Perform position `at`, as a follow
    /// action's time ends there. A command arriving later than that lands on
    /// the next `otherwise` boundary.
    QueueClipsAt {
        clips: Vec<Box<PreparedClipPlayback>>,
        at: u64,
        otherwise: MusicalBoundary,
    },
    /// A whole scene on one boundary, where the project takes `tempo` and
    /// Perform counts in `signature` as its Clips start. The Clips are
    /// prepared at the tempo of the moment.
    QueueScene {
        clips: Vec<Box<PreparedClipPlayback>>,
        quantization: MusicalBoundary,
        tempo: Option<f64>,
        signature: Option<foniq_core::meter::TimeSignature>,
    },
    /// Perform counts in 4/4 again, as a new project does.
    ResetPerformMeter,
    /// Perform must silence Arrange even before the first Clip launch.
    BeginClipPerformance,
    /// The prepared source must be resident before the recording boundary.
    ArmClipRecord {
        free_length: bool,
        prepared: Box<PreparedClipPlayback>,
        count_in_bars: u8,
    },
    /// Immediate cancellation also clears a take still waiting for its count-in.
    StopClipRecord {
        immediate: bool,
    },
    /// Recording previews preserve the resident Clip clock.
    RefreshClip(Box<PreparedClipPlayback>),
    /// Separate owners keep active and queued edits allocation-free in the callback.
    EditClip {
        active: Box<PreparedClipPlayback>,
        queued: Box<PreparedClipPlayback>,
    },
    /// Mark the exact engine boundary where Capture into Arrange begins.
    StartPerformanceCapture,
    /// Mark the exact engine boundary where Capture into Arrange stops.
    StopPerformanceCapture,
    /// Stop playback and clear the active Perform and Capture lifecycle.
    UnloadAudio,

    // -- Multi-track commands --
    /// A project track prepared by [`EngineCommand::add_track`].
    AddTrack(Box<crate::mixer::EngineTrack>),
    /// Remove a track by ID.
    RemoveTrack(TrackId),
    /// Reorder tracks to match the given ID order.
    ReorderTracks(Vec<TrackId>),
    /// Add a clip to a track.
    AddClip {
        insertion: Box<crate::clip_insertion::PreparedClipInsertion>,
        track_id: TrackId,
        clip_id: ClipId,
        audio: Arc<DecodedAudio>,
        position: u64,
        source_offset: u64,
        start_marker: u64,
        duration: u64,
        loop_enabled: bool,
        loop_start: u64,
        loop_end: u64,
        linear_gain: f32,
        fades: foniq_core::track::ClipFades,
        gain_envelope: foniq_core::track::GainEnvelope,
        playback_direction: foniq_core::track::ClipPlaybackDirection,
        warp_markers: foniq_core::warp_marker::WarpMarkers,
    },
    /// Remove a clip from a track.
    RemoveClip(TrackId, ClipId),
    /// Swap the audio buffer backing an existing clip in place. Used
    /// by the warp / quantize pipelines to install a stretched buffer
    /// without round-tripping through RemoveClip + AddClip (which
    /// would break playback continuity and lose selection state).
    /// The caller is responsible for scaling `duration`,
    /// `source_offset`, and loop bounds by the stretch ratio.
    ReplaceClipAudio {
        track_id: TrackId,
        clip_id: ClipId,
        audio: Arc<DecodedAudio>,
        duration: u64,
        source_offset: u64,
        start_marker: u64,
        loop_start: u64,
        loop_end: u64,
    },
    /// Plays a warped Arrange Clip's audio at `tempo_rate` frames per sample
    /// while its stretch to a new tempo is being made; `ReplaceClipAudio`
    /// sets it back to 1.
    SetClipTempoRate {
        track_id: TrackId,
        clip_id: ClipId,
        tempo_rate: f64,
    },
    /// Replace only the rendered buffer while preserving Clip geometry.
    /// Used by duration-preserving Transpose renders.
    ReplaceClipBuffer {
        track_id: TrackId,
        clip_id: ClipId,
        audio: Arc<DecodedAudio>,
    },
    /// Move a clip to a new position on the timeline.
    MoveClip {
        track_id: TrackId,
        clip_id: ClipId,
        new_position: u64,
    },
    /// Update one resident Audio Clip's pre-channel gain.
    SetClipGain {
        track_id: TrackId,
        clip_id: ClipId,
        linear_gain: f32,
    },
    /// Switch one resident clip, audio or notes, off or on. A switched-off
    /// clip stays on the timeline and plays nothing.
    SetClipMuted {
        track_id: TrackId,
        clip_id: ClipId,
        muted: bool,
    },
    /// Replace one resident Audio Clip's gain envelope. The old one comes
    /// back as `RetiredGainEnvelope`.
    SetClipGainEnvelope {
        track_id: TrackId,
        clip_id: ClipId,
        envelope: foniq_core::track::GainEnvelope,
    },
    /// Update one resident Audio Clip's edge fades.
    SetClipFades {
        track_id: TrackId,
        clip_id: ClipId,
        fades: foniq_core::track::ClipFades,
    },
    /// Change traversal direction without replacing decoded audio.
    SetClipPlaybackDirection {
        track_id: TrackId,
        clip_id: ClipId,
        direction: foniq_core::track::ClipPlaybackDirection,
    },
    /// Replace one resident Audio Clip's prepared piecewise timing map.
    SetClipWarpMarkers {
        track_id: TrackId,
        clip_id: ClipId,
        warp_markers: foniq_core::warp_marker::WarpMarkers,
    },
    /// Commit source and loop boundaries without replacing Clip media.
    SetClipBounds {
        track_id: TrackId,
        clip_id: ClipId,
        source_offset: u64,
        start_marker: u64,
        duration: u64,
        loop_start: u64,
        loop_end: u64,
    },
    /// Set the gain for a track.
    SetTrackGain(TrackId, f32),
    /// Upsert one whole lane with its storage prepared off callback.
    /// Native consumers must fulfill storage requests for FIFO progress.
    SetAutomationLane {
        track_id: TrackId,
        insertion: crate::clip_insertion::PreparedAutomationLaneInsertion,
    },
    RemoveAutomationLane {
        track_id: TrackId,
        lane_id: foniq_core::id::LaneId,
    },
    /// Set the pan for a track (0.0 = left, 0.5 = center, 1.0 = right).
    SetTrackPan(TrackId, f32),
    /// Set the mute state for a track.
    SetTrackMute(TrackId, bool),
    /// Enable or clear a manual override for one automated parameter.
    SetAutomationOverride {
        track_id: TrackId,
        target: foniq_core::automation::AutomationTarget,
        overridden: bool,
    },
    /// Mark the first or a subsequent effective value in one live pointer
    /// gesture. The ordinary parameter command follows in the same drain.
    UpdateAutomationGesture {
        track_id: TrackId,
        target: foniq_core::automation::AutomationTarget,
        normalized_value: f32,
        begin: bool,
    },
    /// Yield a live pointer gesture back to its active automation lane.
    EndAutomationGesture {
        track_id: TrackId,
        target: foniq_core::automation::AutomationTarget,
    },
    /// Set the solo state for a track.
    SetTrackSolo(TrackId, bool),
    /// Freeze a track onto one of its audio clips, or unfreeze it: while
    /// frozen only that clip plays and the devices are not processed.
    SetTrackFrozen(TrackId, Option<ClipId>),
    /// The MIDI effects ahead of a track's instrument.
    SetMidiEffects(TrackId, foniq_core::midi_effects::MidiEffects),
    /// Set the optional Project Track Swing adjustment used by generated
    /// events and opted-in MIDI clips on this channel.
    SetTrackSwingOffset(TrackId, Option<SwingOffset>),
    /// Track Delay in milliseconds (`0..=MAX_TRACK_DELAY_MS`): the track, its
    /// sends included, sounds this much later. Not compensated.
    SetTrackDelay(TrackId, f32),
    /// The hardware port and channel a track's notes are also sent to, or none.
    SetTrackMidiOutput(TrackId, Option<foniq_core::track::TrackMidiOutput>),
    /// What MIDI clock, transport messages and time code are sent, and to
    /// which of the output slots (bit n is slot n).
    SetMidiSync {
        settings: foniq_core::midi_sync::SyncSettings,
        slots: u8,
    },

    // -- Busses (return channels) --
    /// Add a bus: a mixer-only channel fed by per-track sends.
    /// A return channel prepared by [`EngineCommand::add_bus`].
    AddBus(Box<crate::mixer::EngineTrack>),
    /// Remove a bus and every send pointing at it.
    RemoveBus(TrackId),
    /// Set a track's post-fader send amount into a bus (0.0 = off).
    /// Take a send before the channel fader and pan instead of after them.
    SetSendPreFader {
        track_id: TrackId,
        bus_id: TrackId,
        pre_fader: bool,
    },
    SetSend {
        track_id: TrackId,
        bus_id: TrackId,
        amount: f32,
    },

    // -- Infrastructure --
    SetSampleRate(u32),
    /// Render independent track chains on the engine's render threads.
    SetMulticore(bool),
    /// Selection generations distinguish queued samples after an insert or source changes.
    SetEffectSpectrumTap(Option<crate::effect_spectrum::EffectSpectrumTarget>),
    /// The second effect analyser, with its own ring: it watches another
    /// insert of the same track at the same time as `SetEffectSpectrumTap`.
    SetSecondEffectSpectrumTap(Option<crate::effect_spectrum::EffectSpectrumTarget>),
    /// Stream the side signal of one effect's output to its own ring.
    SetSideSpectrumTap(Option<crate::effect_spectrum::EffectSpectrumTarget>),
    /// The generation prevents queued readings from a previous panel selection
    /// from appearing after the UI returns to the same channel.
    SetEffectMeterChannel {
        track_id: Option<TrackId>,
        generation: u64,
    },

    // -- Effects --
    RemoveEffect(TrackId, EffectId),
    SetEffectParam {
        track_id: TrackId,
        effect_id: EffectId,
        param_index: usize,
        value: f32,
    },
    SetEffectBypass {
        track_id: TrackId,
        effect_id: EffectId,
        bypass: bool,
    },
    MoveEffect {
        track_id: TrackId,
        effect_id: EffectId,
        new_index: usize,
    },

    // -- Instrument tracks --
    /// Remove the instrument from a track.
    RemoveTrackInstrument(TrackId),
    /// Commit a note clip's length, start and loop bounds without re-adding
    /// it or its notes.
    SetNoteClipBounds {
        track_id: TrackId,
        clip_id: ClipId,
        duration_beats: f64,
        start_marker_beats: f64,
        loop_start_beats: f64,
        loop_end_beats: f64,
    },
    SetNoteClipGrooveGrid {
        track_id: TrackId,
        clip_id: ClipId,
        groove_grid: GrooveGrid,
    },
    AddNoteClip {
        track_id: TrackId,
        insertion: crate::clip_insertion::PreparedNoteClipInsertion,
    },
    RemoveNoteClip(TrackId, ClipId),
    /// The content edits that follow, up to [`EngineCommand::EndContentRebuild`],
    /// may leave the song briefly shorter than it will be once they have all
    /// landed, so Arrange playback does not stop at the song end meanwhile.
    /// Rebuilds nest; the song end returns when the outermost one ends.
    BeginContentRebuild,
    EndContentRebuild,
    /// Move a note clip to a new beat position on the timeline.
    MoveNoteClip {
        track_id: TrackId,
        clip_id: ClipId,
        new_position_beats: f64,
    },
    AddNote {
        track_id: TrackId,
        clip_id: ClipId,
        insertion: crate::clip_insertion::PreparedNoteInsertion,
    },
    RemoveNote {
        track_id: TrackId,
        clip_id: ClipId,
        note_index: usize,
    },
    EditNote {
        track_id: TrackId,
        clip_id: ClipId,
        note_index: usize,
        note: MidiNote,
    },
    SetInstrumentParam {
        track_id: TrackId,
        param_index: usize,
        value: f32,
    },
    LoadSamplerSample {
        track_id: TrackId,
        sample: Arc<DecodedAudio>,
        sample_name: String,
    },
    /// Where the Sampler's loaded sample has its attacks. Held inline: the
    /// audio thread copies it and frees nothing.
    SetSamplerSlices {
        track_id: TrackId,
        slices: foniq_instruments::sampler_slices::SliceMap,
    },
    /// Cut a Sampler's sample where the player placed the cuts.
    SetSamplerCuts {
        track_id: TrackId,
        cuts: Option<foniq_instruments::sampler_slices::ManualCuts>,
    },
    /// Move a multisample Sampler's zone on the keys and velocities.
    SetSamplerZoneSpec {
        track_id: TrackId,
        index: usize,
        spec: foniq_instruments::sampler_zones::SampleZoneSpec,
    },
    /// Add a zone to a multisample Sampler: a sample on the keys and
    /// velocities of `spec`, tuned from its root.
    AddSamplerZone {
        track_id: TrackId,
        sample: Arc<DecodedAudio>,
        sample_name: String,
        spec: foniq_instruments::sampler_zones::SampleZoneSpec,
    },
    /// Remove the zone at `index` of a multisample Sampler.
    RemoveSamplerZone {
        track_id: TrackId,
        index: usize,
    },
    LoadDrumRackPadSample {
        track_id: TrackId,
        pad_index: usize,
        sample: Arc<DecodedAudio>,
        sample_name: String,
    },
    ClearDrumRackPad {
        track_id: TrackId,
        pad_index: usize,
    },
    SetDrumRackPadState {
        track_id: TrackId,
        pad_index: usize,
        state: foniq_instruments::PreparedDrumPadState,
    },
    /// One of a pad's Sampler controls, which unlike a whole pad state
    /// frees nothing on the audio thread.
    SetDrumRackPadParam {
        track_id: TrackId,
        pad_index: usize,
        param_index: usize,
        value: f32,
    },

    // -- Arrangement recording / loop --
    /// Suspend ordinary end-of-content auto-stop while an Audio Track take
    /// extends Arrange. Stop restores the canonical content boundary.
    SetArrangementRecording(bool),
    SetArrangementLoop(bool),
    SetArrangementLoopRegion {
        start: u64,
        end: u64,
    },

    // -- Clip looping --
    SetClipLoop {
        track_id: TrackId,
        clip_id: ClipId,
        enabled: bool,
        loop_start: u64,
        loop_end: u64,
    },
    /// Move the one-shot playback start independently of the loop region.
    SetClipStartMarker {
        track_id: TrackId,
        clip_id: ClipId,
        start_marker: u64,
    },
    SetNoteClipLoop {
        track_id: TrackId,
        clip_id: ClipId,
        enabled: bool,
        loop_start_beats: f64,
        loop_end_beats: f64,
    },
    SetNoteClipStartMarker {
        track_id: TrackId,
        clip_id: ClipId,
        start_marker_beats: f64,
    },

    // -- Dedicated Audition Bus --
    /// Request Browser Audition playback after project master processing.
    /// Next-bar scheduling applies only while transport is already running.
    StartAudition {
        audio: Arc<DecodedAudio>,
        start: AuditionStart,
        looped: bool,
    },
    /// Swap the audio of the audition playing or waiting to start for
    /// `audio`, the same sound in full, keeping the place it has reached.
    /// A Browser preview starts on the first seconds of a file, decoded
    /// at once, and takes the whole file when that is ready. Nothing
    /// is playing or waiting: `audio` is dropped.
    ReplaceAuditionAudio {
        audio: Arc<DecodedAudio>,
    },
    /// Stop the Audition Bus with a short click-safe fade.
    StopAudition,
    /// Jump the active audition voice to `position_frames` (clamped to the
    /// source), click-safe: clears any commanded fade-out.
    SeekAudition {
        position_frames: u64,
    },
    /// Set Audition Bus gain independently from project mixer state.
    SetAuditionGain(f32),
    /// Audition a MIDI file through `target`'s instrument, or through the
    /// preview voice when that track has none. The UI keeps a clone of
    /// `pattern` so the audio thread never drops its last owner.
    StartMidiAudition {
        pattern: Arc<crate::midi_audition::MidiAuditionPattern>,
        target: Option<TrackId>,
        start: AuditionStart,
        looped: bool,
    },
    /// The instrument a MIDI audition without a target track plays through.
    SetAuditionVoice(Box<dyn Instrument>),

    // -- External MIDI input --
    /// Route a live note-on from an external MIDI source (hardware
    /// keyboard, Push, virtual cable) to the instrument on the named
    /// track. Routed outside the clip pipeline so it works regardless
    /// of transport state.
    /// The hardware pitch wheel, applied to a track's instrument.
    ExternalPitchBend {
        track_id: TrackId,
        semitones: f32,
    },
    /// The modulation wheel or aftertouch, from 0 to 1, as vibrato on a
    /// track's instrument.
    ExternalModulation {
        track_id: TrackId,
        amount: f32,
    },
    /// The same gestures as MIDI carries them, for a hosted plugin on the
    /// track, which reads the wheels and aftertouch itself.
    ExternalExpression {
        track_id: TrackId,
        expression: foniq_core::midi_expression::MidiExpression,
    },
    /// One gesture of one held note, from an MPE controller, applied to the
    /// voice of that note on a track's instrument.
    ExternalNoteExpression {
        track_id: TrackId,
        pitch: u8,
        expression: foniq_core::mpe::NoteExpression,
    },
    ExternalNoteOn {
        track_id: TrackId,
        pitch: u8,
        velocity: u8,
    },
    /// Asks where the song is as the commands sent just before take effect,
    /// to place a note being recorded. Answered by `MidiInputStamped`.
    StampMidiInput {
        token: u32,
    },
    /// Route a live note-off from an external MIDI source.
    ExternalNoteOff {
        track_id: TrackId,
        pitch: u8,
    },
    /// Panic: every instrument lets every note go, whatever played it, its
    /// pitch bend and modulation back at rest, and note repeats stop. Clips
    /// keep playing their next notes.
    AllNotesOff,

    // -- External plugins --
    /// Add a pre-loaded external plugin effect to a track.
    InsertEffect {
        track_id: TrackId,
        effect_id: EffectId,
        effect: Box<dyn AudioEffect>,
        position: Option<usize>,
    },
    /// Set a pre-loaded external plugin instrument on a track.
    /// Audition a single note on a track's instrument (piano-roll
    /// key press / drum pad click). Works while the transport is
    /// stopped thanks to idle instrument rendering.
    AuditionNote {
        track_id: TrackId,
        pitch: u8,
        velocity: u8,
        on: bool,
    },
    SetInstrument {
        track_id: TrackId,
        instrument: Box<dyn Instrument>,
    },
}

impl EngineCommand {
    /// Whether this command is a lone number edit that carries a NaN or an
    /// infinity. Such a value has no meaning and, once in a gain, a pan or an
    /// effect parameter, turns the whole output to NaN, and a feedback path
    /// would keep it. The engine refuses the command, so the value stays as it
    /// was. Only commands holding nothing but plain numbers are listed:
    /// refusing one frees nothing on the audio thread.
    pub(crate) fn has_non_finite_number(&self) -> bool {
        match self {
            Self::SetBpm(value) => !value.is_finite(),
            Self::SetMetronomeVolume(value)
            | Self::SetTrackGain(_, value)
            | Self::SetTrackPan(_, value)
            | Self::SetTrackDelay(_, value)
            | Self::SetAuditionGain(value) => !value.is_finite(),
            Self::SetSend { amount, .. } => !amount.is_finite(),
            Self::SetClipGain { linear_gain, .. } => !linear_gain.is_finite(),
            Self::SetClipTempoRate { tempo_rate, .. } => !tempo_rate.is_finite(),
            Self::SetEffectParam { value, .. }
            | Self::SetInstrumentParam { value, .. }
            | Self::SetDrumRackPadParam { value, .. } => !value.is_finite(),
            Self::ExternalPitchBend { semitones, .. } => !semitones.is_finite(),
            Self::ExternalModulation { amount, .. } => !amount.is_finite(),
            Self::UpdateAutomationGesture {
                normalized_value, ..
            } => !normalized_value.is_finite(),
            Self::MoveNoteClip {
                new_position_beats, ..
            } => !new_position_beats.is_finite(),
            Self::SetNoteClipBounds {
                duration_beats,
                start_marker_beats,
                loop_start_beats,
                loop_end_beats,
                ..
            } => ![
                duration_beats,
                start_marker_beats,
                loop_start_beats,
                loop_end_beats,
            ]
            .iter()
            .all(|value| value.is_finite()),
            Self::SetNoteClipLoop {
                loop_start_beats,
                loop_end_beats,
                ..
            } => !(loop_start_beats.is_finite() && loop_end_beats.is_finite()),
            Self::SetNoteClipStartMarker {
                start_marker_beats, ..
            } => !start_marker_beats.is_finite(),
            Self::SetModulator {
                settings: Some(settings),
                ..
            } => [
                settings.rate_hz,
                settings.phase,
                settings.smooth,
                settings.attack_ms,
                settings.decay_ms,
                settings.sustain,
                settings.release_ms,
            ]
            .iter()
            .any(|value| !value.is_finite()),
            Self::SetModulationLink {
                value: Some(link), ..
            } => !link.amount.is_finite(),
            _ => false,
        }
    }

    /// The same for numbers inside a command that owns heap data, which cannot
    /// be dropped on the audio thread: the number is set to a harmless value
    /// in place instead.
    pub(crate) fn clean_non_finite_payload(&mut self) {
        fn or_zero_f32(value: &mut f32) {
            if !value.is_finite() {
                *value = 0.0;
            }
        }
        match self {
            Self::AddClip { linear_gain, .. } => or_zero_f32(linear_gain),
            Self::QueueScene { tempo, .. } if tempo.is_some_and(|tempo| !tempo.is_finite()) => {
                *tempo = None;
            }
            Self::EditNote { note, .. } => crate::clip_insertion::finite_note(note),
            _ => {}
        }
    }

    /// Clip position and bounds edits, keyed by kind and clip. Each kind
    /// writes fields no other kind writes, so waiting ones may be reordered
    /// among themselves and a newer edit with the same key makes an older one
    /// redundant.
    pub fn clip_geometry_key(&self) -> Option<(std::mem::Discriminant<Self>, TrackId, ClipId)> {
        match self {
            Self::MoveClip {
                track_id, clip_id, ..
            }
            | Self::SetClipBounds {
                track_id, clip_id, ..
            }
            | Self::SetClipWarpMarkers {
                track_id, clip_id, ..
            }
            | Self::SetClipTempoRate {
                track_id, clip_id, ..
            }
            | Self::MoveNoteClip {
                track_id, clip_id, ..
            }
            | Self::SetNoteClipBounds {
                track_id, clip_id, ..
            } => Some((std::mem::discriminant(self), *track_id, *clip_id)),
            _ => None,
        }
    }

    /// Resolve names and destroy unused media metadata on the sending thread.
    pub fn set_drum_rack_pad_state(
        track_id: TrackId,
        pad_index: usize,
        state: DrumPadState,
    ) -> Self {
        Self::SetDrumRackPadState {
            track_id,
            pad_index,
            state: state.into(),
        }
    }

    /// Constructs the device on the caller's thread: building one allocates,
    /// which the audio callback must never do.
    pub fn insert_built_in_effect(
        track_id: TrackId,
        effect_id: EffectId,
        effect_type: EffectType,
        sample_rate: u32,
    ) -> Self {
        Self::InsertEffect {
            track_id,
            effect_id,
            effect: foniq_dsp::factory::create_effect(effect_type, sample_rate as f32),
            position: None,
        }
    }

    /// See [`EngineCommand::insert_built_in_effect`].
    pub fn add_track(track_id: TrackId) -> Self {
        Self::AddTrack(Box::new(crate::mixer::EngineTrack::new(track_id)))
    }

    /// See [`EngineCommand::insert_built_in_effect`].
    pub fn add_bus(bus_id: TrackId) -> Self {
        Self::AddBus(Box::new(crate::mixer::EngineTrack::new(bus_id)))
    }

    /// See [`EngineCommand::insert_built_in_effect`].
    pub fn set_built_in_instrument(
        track_id: TrackId,
        kind: InstrumentKind,
        sample_rate: u32,
    ) -> Self {
        Self::SetInstrument {
            track_id,
            instrument: foniq_instruments::create_instrument(kind, sample_rate as f32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_variants_are_constructible() {
        let _play = EngineCommand::Play;
        let _stop = EngineCommand::Stop;
        let _seek = EngineCommand::Seek(44_100);
        let _bpm = EngineCommand::SetBpm(140.0);

        let _unload = EngineCommand::UnloadAudio;
    }

    #[test]
    fn multitrack_command_variants() {
        let tid = TrackId::new();
        let cid = ClipId::new();
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![0.0; 100]],
            sample_rate: 44_100,
        });

        let _add_track = EngineCommand::add_track(tid);
        let _remove_track = EngineCommand::RemoveTrack(tid);
        let _add_clip = EngineCommand::AddClip {
            gain_envelope: Default::default(),
            insertion: crate::clip_insertion::PreparedClipInsertion::new(),
            track_id: tid,
            clip_id: cid,
            audio,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 100,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };
        let _remove_clip = EngineCommand::RemoveClip(tid, cid);
        let _move_clip = EngineCommand::MoveClip {
            track_id: tid,
            clip_id: cid,
            new_position: 500,
        };
        let _gain = EngineCommand::SetTrackGain(tid, 0.8);
        let _pan = EngineCommand::SetTrackPan(tid, 0.3);
        let _mute = EngineCommand::SetTrackMute(tid, true);
        let _solo = EngineCommand::SetTrackSolo(tid, true);
        let _reorder = EngineCommand::ReorderTracks(vec![tid]);
    }

    #[test]
    fn command_can_be_sent_through_rtrb() {
        let (mut producer, mut consumer) = rtrb::RingBuffer::<EngineCommand>::new(16);

        producer.push(EngineCommand::Play).unwrap();
        producer.push(EngineCommand::Seek(1000)).unwrap();
        producer.push(EngineCommand::SetBpm(90.0)).unwrap();
        producer.push(EngineCommand::Stop).unwrap();

        let cmd = consumer.pop().unwrap();
        assert!(matches!(cmd, EngineCommand::Play));

        let cmd = consumer.pop().unwrap();
        assert!(matches!(cmd, EngineCommand::Seek(1000)));

        let cmd = consumer.pop().unwrap();
        match cmd {
            EngineCommand::SetBpm(bpm) => assert!((bpm - 90.0).abs() < f64::EPSILON),
            _ => panic!("expected SetBpm"),
        }

        let cmd = consumer.pop().unwrap();
        assert!(matches!(cmd, EngineCommand::Stop));
    }

    #[test]
    fn reorder_tracks_command_through_rtrb() {
        let (mut producer, mut consumer) = rtrb::RingBuffer::<EngineCommand>::new(16);
        let tid1 = TrackId::new();
        let tid2 = TrackId::new();

        producer
            .push(EngineCommand::ReorderTracks(vec![tid2, tid1]))
            .unwrap();
        let cmd = consumer.pop().unwrap();
        match cmd {
            EngineCommand::ReorderTracks(order) => {
                assert_eq!(order.len(), 2);
                assert_eq!(order[0], tid2);
                assert_eq!(order[1], tid1);
            }
            _ => panic!("expected ReorderTracks"),
        }
    }

    #[test]
    fn replacement_clip_buffer_shares_arc() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![1.0, 2.0]],
            sample_rate: 48_000,
        });
        let cmd = EngineCommand::ReplaceClipBuffer {
            track_id: TrackId::new(),
            clip_id: ClipId::new(),
            audio: Arc::clone(&audio),
        };

        // The Arc should have 2 strong references now.
        assert_eq!(Arc::strong_count(&audio), 2);

        match cmd {
            EngineCommand::ReplaceClipBuffer { audio: a, .. } => {
                assert_eq!(a.num_frames(), 2);
                assert_eq!(a.sample_rate, 48_000);
            }
            _ => panic!("expected ReplaceClipBuffer"),
        }
    }
}

#[cfg(test)]
mod modulator_number_tests {
    use super::*;

    #[test]
    fn a_modulator_with_a_number_that_is_none_is_refused() {
        let command = |rate_hz| EngineCommand::SetModulator {
            track_id: TrackId::new(),
            slot: 0,
            settings: Some(foniq_core::modulation::ModulatorSettings {
                rate_hz,
                ..Default::default()
            }),
        };
        assert!(!command(2.0).has_non_finite_number());
        assert!(command(f32::NAN).has_non_finite_number());
        assert!(command(f32::INFINITY).has_non_finite_number());
    }
}
