//! Every engine command either drains without allocating in the callback or is
//! a named allocation still to remove, so the allocating set can only shrink.

use super::*;
use crate::playback_source::PreparedClipPlayback;
use foniq_core::automation::{AutomationLane, AutomationTarget};
use foniq_core::id::{ClipId, EffectId, LaneId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote};
use graph_test_support::{graph_engine, routing_channel, routing_effect, routing_plan};

/// Where a command's callback allocation is measured.
enum Coverage {
    Table,
    /// Prepared-owner commands whose allocation-free drain is proven by the
    /// named test, because their owners need a full published plan.
    Elsewhere(&'static str),
}

// No wildcard arm: a new command cannot compile without declaring coverage.
fn coverage(command: &EngineCommand) -> Coverage {
    use EngineCommand as C;
    match command {
        C::SetRouting(_) => Coverage::Elsewhere(
            "graph_tests::hardware_first_pair_live_capture_and_populated_graph_are_allocation_free",
        ),
        C::UpdateAutomationRouting(_) => Coverage::Elsewhere(
            "transport_timing_review_tests::unchanged_alignment_publication_preserves_a_varying_waveform_sample_for_sample",
        ),
        C::ResumeDeviceReconfiguration { .. } => Coverage::Elsewhere(
            "recovery_review_tests::parameter_edits_while_main_holds_the_owner_are_coalesced_and_restored_without_allocation",
        ),
        C::RejectDeviceReconfiguration { .. } => Coverage::Elsewhere(
            "recovery_review_tests::reject_worst_case_retirement_is_reserved_before_command_ownership_is_popped",
        ),
        C::QueueClips { .. } => Coverage::Elsewhere(
            "clip_batch_tests::partial_packet_releases_tracks_atomically_at_one_source_timestamp_and_keeps_other_clips_running",
        ),
        C::QueueClipsAt { .. } => Coverage::Elsewhere(
            "clip_batch_tests::a_launch_asked_for_one_position_takes_over_there",
        ),
        C::QueueScene { .. } => Coverage::Elsewhere(
            "clip_tempo_tests::a_scene_takes_its_tempo_where_its_clips_start",
        ),
        C::ResetPerformMeter => Coverage::Elsewhere(
            "clip_tempo_tests::a_scene_signature_counts_bars_from_its_boundary",
        ),
        C::RejectRoutingUpdate { .. }
        | C::Play
        | C::PlayWithCountIn { .. }
        | C::Stop
        | C::Seek(_)
        | C::QueueJump { .. }
        | C::SetBpm(_)
        | C::SetMetronome(_)
        | C::SetMetronomeVolume(_)
        | C::ResetLoudness
        | C::SetLoudnessRestarts(..)
        | C::SetMeterMap(_)
        | C::SetModulator { .. }
        | C::SetModulationLink { .. }
        | C::SetSendPreFader { .. }
        | C::ExternalPitchBend { .. }
        | C::ExternalModulation { .. }
        | C::ExternalNoteExpression { .. }
        | C::ExternalExpression { .. }
        | C::StampMidiInput { .. }
        | C::SetProjectSwing(_)
        | C::BeginClipPerformance
        | C::ArmClipRecord { .. }
        | C::StopClipRecord { .. }
        | C::RefreshClip(_)
        | C::EditClip { .. }
        | C::StartPerformanceCapture
        | C::StopPerformanceCapture
        | C::UnloadAudio
        | C::AddTrack(..)
        | C::RemoveTrack(_)
        | C::ReorderTracks(_)
        | C::AddClip { .. }
        | C::RemoveClip(..)
        | C::ReplaceClipAudio { .. }
        | C::ReplaceClipBuffer { .. }
        | C::MoveClip { .. }
        | C::SetClipGain { .. }
        | C::SetClipMuted { .. }
        | C::SetClipFades { .. }
        | C::SetClipGainEnvelope { .. }
        | C::SetClipPlaybackDirection { .. }
        | C::SetClipWarpMarkers { .. }
        | C::SetClipTempoRate { .. }
        | C::SetClipBounds { .. }
        | C::SetTrackGain(..)
        | C::SetAutomationLane { .. }
        | C::RemoveAutomationLane { .. }
        | C::SetTrackPan(..)
        | C::SetTrackMute(..)
        | C::SetAutomationOverride { .. }
        | C::UpdateAutomationGesture { .. }
        | C::EndAutomationGesture { .. }
        | C::SetTrackSolo(..)
        | C::SetTrackFrozen(..)
        | C::SetMidiEffects(..)
        | C::SetTrackSwingOffset(..)
        | C::SetTrackDelay(..)
        | C::SetTrackMidiOutput(..)
        | C::SetMidiSync { .. }
        | C::AddBus(..)
        | C::RemoveBus(_)
        | C::SetSend { .. }
        | C::SetSampleRate(_)
        | C::SetMulticore(_)
        | C::SetEffectSpectrumTap(_)
        | C::SetSecondEffectSpectrumTap(_)
        | C::SetSideSpectrumTap(_)
        | C::SetEffectMeterChannel { .. }
        | C::RemoveEffect(..)
        | C::SetEffectParam { .. }
        | C::SetEffectBypass { .. }
        | C::MoveEffect { .. }
        | C::RemoveTrackInstrument(_)
        | C::SetNoteClipBounds { .. }
        | C::SetNoteClipGrooveGrid { .. }
        | C::AddNoteClip { .. }
        | C::RemoveNoteClip(..)
        | C::BeginContentRebuild
        | C::EndContentRebuild
        | C::MoveNoteClip { .. }
        | C::AddNote { .. }
        | C::RemoveNote { .. }
        | C::EditNote { .. }
        | C::SetInstrumentParam { .. }
        | C::LoadSamplerSample { .. }
        | C::SetSamplerSlices { .. }
        | C::SetSamplerZoneSpec { .. }
        | C::SetSamplerCuts { .. }
        | C::AddSamplerZone { .. }
        | C::RemoveSamplerZone { .. }
        | C::LoadDrumRackPadSample { .. }
        | C::ClearDrumRackPad { .. }
        | C::SetDrumRackPadState { .. }
        | C::SetDrumRackPadParam { .. }
        | C::SetArrangementRecording(_)
        | C::SetArrangementLoop(_)
        | C::SetArrangementLoopRegion { .. }
        | C::SetClipLoop { .. }
        | C::SetClipStartMarker { .. }
        | C::SetNoteClipLoop { .. }
        | C::SetNoteClipStartMarker { .. }
        | C::StartAudition { .. }
        | C::ReplaceAuditionAudio { .. }
        | C::StopAudition
        | C::SeekAudition { .. }
        | C::SetAuditionGain(_)
        | C::StartMidiAudition { .. }
        | C::SetAuditionVoice(_)
        | C::ExternalNoteOn { .. }
        | C::ExternalNoteOff { .. }
        | C::AllNotesOff
        | C::InsertEffect { .. }
        | C::AuditionNote { .. }
        | C::SetInstrument { .. } => Coverage::Table,
    }
}

/// A playing project with one of everything a command can address, plus empty
/// targets so insertions meet a collection at its capacity boundary.
struct Fixture {
    synth: TrackId,
    drums: TrackId,
    audio: TrackId,
    empty: TrackId,
    empty_audio: TrackId,
    bus: TrackId,
    effect: EffectId,
    clip: ClipId,
    note_clip: ClipId,
    empty_note_clip: ClipId,
    lane: LaneId,
}

fn audio(frames: usize) -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels: vec![vec![0.25; frames]],
        sample_rate: 48_000,
    })
}

fn note() -> MidiNote {
    MidiNote {
        pitch: 60,
        velocity: 100,
        start_beat: 0.0,
        duration_beats: 1.0,
        play: Default::default(),
    }
}

fn nonempty_warp_markers() -> foniq_core::warp_marker::WarpMarkers {
    let mut markers = foniq_core::warp_marker::WarpMarkers::default();
    assert!(markers.add(1024, 2048, 0, 4096, 4096));
    markers
}

fn add_clip(track_id: TrackId, clip_id: ClipId) -> EngineCommand {
    EngineCommand::AddClip {
        gain_envelope: Default::default(),
        insertion: crate::clip_insertion::PreparedClipInsertion::new(),
        track_id,
        clip_id,
        audio: audio(4096),
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: 4096,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    }
}

fn add_note_clip(track_id: TrackId, clip_id: ClipId) -> EngineCommand {
    EngineCommand::AddNoteClip {
        track_id,
        insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
            clip_id,
            0.0,
            4.0,
            0.0,
            false,
            0.0,
            4.0,
            Default::default(),
        ),
    }
}

fn playing(
    setup: impl FnOnce(&mut rtrb::Producer<EngineCommand>, &Fixture),
) -> (
    AudioEngine,
    rtrb::Producer<EngineCommand>,
    rtrb::Consumer<EngineEvent>,
    Fixture,
) {
    let fixture = Fixture {
        synth: TrackId::new(),
        drums: TrackId::new(),
        audio: TrackId::new(),
        empty: TrackId::new(),
        empty_audio: TrackId::new(),
        bus: TrackId::new(),
        effect: EffectId::new(),
        clip: ClipId::new(),
        note_clip: ClipId::new(),
        empty_note_clip: ClipId::new(),
        lane: LaneId::new(),
    };
    let f = &fixture;
    let mut synth = routing_channel(f.synth);
    synth.effects.push(routing_effect(f.effect));
    synth.sends.push(f.bus);
    let mut bus = routing_channel(f.bus);
    bus.is_bus = true;
    let channels = [
        synth,
        routing_channel(f.drums),
        routing_channel(f.audio),
        routing_channel(f.empty),
        routing_channel(f.empty_audio),
        bus,
        routing_channel(TrackId::MASTER),
    ];
    let (engine, mut commands, events) = graph_engine(&channels);
    let mut lane = AutomationLane::new(AutomationTarget::TrackPan);
    lane.id = f.lane;
    for command in [
        EngineCommand::SetSampleRate(48_000),
        EngineCommand::add_track(f.synth),
        EngineCommand::set_built_in_instrument(f.synth, InstrumentKind::SubtractiveSynth, 48_000),
        EngineCommand::add_track(f.drums),
        EngineCommand::set_built_in_instrument(f.drums, InstrumentKind::DrumRack, 48_000),
        EngineCommand::add_track(f.audio),
        EngineCommand::add_track(f.empty),
        EngineCommand::add_track(f.empty_audio),
        EngineCommand::add_bus(f.bus),
        EngineCommand::insert_built_in_effect(
            f.synth,
            f.effect,
            foniq_core::effect::EffectType::Gain,
            48_000,
        ),
        add_clip(f.audio, f.clip),
        add_note_clip(f.synth, f.note_clip),
        EngineCommand::AddNote {
            track_id: f.synth,
            clip_id: f.note_clip,
            insertion: crate::clip_insertion::PreparedNoteInsertion::new(note()),
        },
        add_note_clip(f.synth, f.empty_note_clip),
        EngineCommand::SetSend {
            track_id: f.synth,
            bus_id: f.bus,
            amount: 0.5,
        },
        EngineCommand::SetAutomationLane {
            track_id: f.synth,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        },
    ] {
        assert!(commands.push(command).is_ok());
    }
    setup(&mut commands, f);
    assert!(commands
        .push(EngineCommand::SetRouting(routing_plan(&channels)))
        .is_ok());
    assert!(commands.push(EngineCommand::Play).is_ok());
    let mut engine = engine;
    let mut events = events;
    let mut output = [0.0_f32; 512];
    for _ in 0..4 {
        engine.process(&mut output, 2);
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipInsertionStorageRequested(request) = event {
                request.fulfill();
            }
        }
    }
    assert!(engine.pending_clip_insertion.is_none());
    assert_eq!(
        commands.slots(),
        foniq_core::constants::RING_BUFFER_CAPACITY
    );
    assert!(engine.transport().is_playing());
    let synth = engine
        .tracks()
        .iter()
        .find(|track| track.id == f.synth)
        .unwrap();
    let clips = &synth.playback_source.note_clips;
    assert_eq!(clips.len(), 2);
    assert_eq!([clips[0].id, clips[1].id], [f.note_clip, f.empty_note_clip]);
    assert_eq!(clips[0].notes, [note()]);
    assert!(clips[1].notes.is_empty());
    assert_eq!(clips[1].notes.capacity(), 0);
    (engine, commands, events, fixture)
}

struct Case {
    name: &'static str,
    /// Card 04 work item: this command still allocates or frees in the callback.
    allocates: bool,
    setup: fn(&mut rtrb::Producer<EngineCommand>, &Fixture),
    command: fn(&Fixture) -> EngineCommand,
}

fn no_setup(_: &mut rtrb::Producer<EngineCommand>, _: &Fixture) {}

fn prepare_populated_sampler_replacement(
    commands: &mut rtrb::Producer<EngineCommand>,
    fixture: &Fixture,
) -> std::sync::Weak<DecodedAudio> {
    let sample = audio(8192);
    let owner = Arc::downgrade(&sample);
    for command in [
        EngineCommand::set_built_in_instrument(fixture.empty, InstrumentKind::Sampler, 48_000),
        EngineCommand::SetInstrumentParam {
            track_id: fixture.empty,
            param_index: 9,
            value: 0.5,
        },
        EngineCommand::LoadSamplerSample {
            track_id: fixture.empty,
            sample,
            sample_name: "Populated original sample".into(),
        },
        EngineCommand::ExternalNoteOn {
            track_id: fixture.empty,
            pitch: 60,
            velocity: 127,
        },
    ] {
        commands.push(command).unwrap();
    }
    owner
}

fn fulfill_clip_insertions(
    engine: &mut AudioEngine,
    events: &mut rtrb::Consumer<EngineEvent>,
) -> (usize, usize) {
    let mut total = crate::retirement::tests::allocations(|| {
        engine.process_block(AudioProcessBlock::new(&mut [], 2));
    });
    while engine.pending_clip_insertion.is_some() {
        let waiting = crate::retirement::tests::allocations(|| {
            engine.process_block(AudioProcessBlock::new(&mut [], 2));
        });
        total.0 += waiting.0;
        total.1 += waiting.1;
        let mut fulfilled = false;
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipInsertionStorageRequested(request) = event {
                request.fulfill();
                fulfilled = true;
            }
        }
        assert!(
            fulfilled,
            "the real request must reach its off-callback consumer"
        );
        let completion = crate::retirement::tests::allocations(|| {
            engine.process_block(AudioProcessBlock::new(&mut [], 2));
        });
        total.0 += completion.0;
        total.1 += completion.1;
    }
    total
}

macro_rules! case {
    ($name:literal, $allocates:expr, $command:expr) => {
        Case {
            name: $name,
            allocates: $allocates,
            setup: no_setup,
            command: $command,
        }
    };
    ($name:literal, $allocates:expr, $setup:expr, $command:expr) => {
        Case {
            name: $name,
            allocates: $allocates,
            setup: $setup,
            command: $command,
        }
    };
}

fn cases() -> Vec<Case> {
    use EngineCommand as C;
    vec![
        case!("RejectRoutingUpdate", false, |_| C::RejectRoutingUpdate {
            reason: "test".into()
        }),
        case!("Play", false, |_| C::Play),
        case!("PlayWithCountIn", false, |_| C::PlayWithCountIn { bars: 2 }),
        case!("Stop", false, |_| C::Stop),
        case!("Seek", false, |_| C::Seek(64)),
        case!("QueueJump", false, |_| C::QueueJump { at: 128, to: 64 }),
        case!("SetBpm", false, |_| C::SetBpm(128.0)),
        case!("SetMetronome", false, |_| C::SetMetronome(true)),
        case!("SetMetronomeVolume", false, |_| C::SetMetronomeVolume(0.5)),
        case!("ResetLoudness", false, |_| C::ResetLoudness),
        case!("SetLoudnessRestarts", false, |_| C::SetLoudnessRestarts(
            false
        )),
        case!("SetMeterMap", false, |_| C::SetMeterMap(Default::default())),
        case!("SetModulator", false, |_| C::SetModulator {
            track_id: TrackId::MASTER,
            slot: 0,
            settings: Some(Default::default()),
        }),
        case!("SetModulationLink", false, |_| C::SetModulationLink {
            track_id: TrackId::MASTER,
            slot: 0,
            link: 0,
            value: None,
        }),
        case!("StampMidiInput", false, |_| C::StampMidiInput { token: 1 }),
        case!("ExternalPitchBend", false, |f| C::ExternalPitchBend {
            track_id: f.synth,
            semitones: 1.0,
        }),
        case!("SetSendPreFader", false, |f| C::SetSendPreFader {
            track_id: f.synth,
            bus_id: f.bus,
            pre_fader: true,
        }),
        case!("SetProjectSwing", false, |_| C::SetProjectSwing(
            Default::default()
        )),
        case!("BeginClipPerformance", false, |_| C::BeginClipPerformance),
        case!("ArmClipRecord", false, |f| C::ArmClipRecord {
            free_length: true,
            prepared: PreparedClipPlayback::stop(f.synth, 1),
            count_in_bars: 0,
        }),
        case!("StopClipRecord", false, |_| C::StopClipRecord {
            immediate: true
        }),
        case!("RefreshClip", false, |f| C::RefreshClip(
            PreparedClipPlayback::stop(f.synth, 1)
        )),
        case!("EditClip", false, |f| C::EditClip {
            active: PreparedClipPlayback::stop(f.synth, 1),
            queued: PreparedClipPlayback::stop(f.synth, 2),
        }),
        case!("StartPerformanceCapture", false, |_| {
            C::StartPerformanceCapture
        }),
        case!("StopPerformanceCapture", false, |_| {
            C::StopPerformanceCapture
        }),
        case!("UnloadAudio", false, |_| C::UnloadAudio),
        case!("AddTrack", false, |_| C::add_track(TrackId::new())),
        case!("RemoveTrack", false, |f| C::RemoveTrack(f.audio)),
        case!("ReorderTracks", false, |f| C::ReorderTracks(vec![
            f.audio,
            f.synth,
            f.drums,
            f.empty,
            f.empty_audio
        ])),
        case!("AddClip", false, |f| add_clip(f.empty_audio, ClipId::new())),
        case!("RemoveClip", false, |f| C::RemoveClip(f.audio, f.clip)),
        case!("ReplaceClipAudio", false, |f| C::ReplaceClipAudio {
            track_id: f.audio,
            clip_id: f.clip,
            audio: audio(2048),
            duration: 2048,
            source_offset: 0,
            start_marker: 0,
            loop_start: 0,
            loop_end: 0,
        }),
        case!("ReplaceClipBuffer", false, |f| C::ReplaceClipBuffer {
            track_id: f.audio,
            clip_id: f.clip,
            audio: audio(4096),
        }),
        case!("MoveClip", false, |f| C::MoveClip {
            track_id: f.audio,
            clip_id: f.clip,
            new_position: 128,
        }),
        case!("SetClipTempoRate", false, |f| C::SetClipTempoRate {
            track_id: f.audio,
            clip_id: f.clip,
            tempo_rate: 1.5,
        }),
        case!("SetClipGain", false, |f| C::SetClipGain {
            track_id: f.audio,
            clip_id: f.clip,
            linear_gain: 0.5,
        }),
        case!("SetClipMuted", false, |f| C::SetClipMuted {
            track_id: f.audio,
            clip_id: f.clip,
            muted: true,
        }),
        case!("SetClipFades", false, |f| C::SetClipFades {
            track_id: f.audio,
            clip_id: f.clip,
            fades: Default::default(),
        }),
        case!("SetClipGainEnvelope", false, |f| C::SetClipGainEnvelope {
            track_id: f.audio,
            clip_id: f.clip,
            envelope: foniq_core::track::GainEnvelope::new(vec![
                foniq_core::track::EnvelopePoint::new(0.5, -6.0, 0),
            ]),
        }),
        case!("SetClipPlaybackDirection", false, |f| {
            C::SetClipPlaybackDirection {
                track_id: f.audio,
                clip_id: f.clip,
                direction: Default::default(),
            }
        }),
        case!(
            "SetClipWarpMarkers",
            false,
            |commands, f| {
                commands
                    .push(C::SetClipWarpMarkers {
                        track_id: f.audio,
                        clip_id: f.clip,
                        warp_markers: nonempty_warp_markers(),
                    })
                    .unwrap();
            },
            |f| C::SetClipWarpMarkers {
                track_id: f.audio,
                clip_id: f.clip,
                warp_markers: nonempty_warp_markers(),
            }
        ),
        case!("SetClipWarpMarkersMissingTrack", false, |f| {
            C::SetClipWarpMarkers {
                track_id: TrackId::new(),
                clip_id: f.clip,
                warp_markers: nonempty_warp_markers(),
            }
        }),
        case!("SetClipWarpMarkersMissingClip", false, |f| {
            C::SetClipWarpMarkers {
                track_id: f.empty_audio,
                clip_id: f.clip,
                warp_markers: nonempty_warp_markers(),
            }
        }),
        case!("SetClipBounds", false, |f| C::SetClipBounds {
            track_id: f.audio,
            clip_id: f.clip,
            source_offset: 0,
            start_marker: 0,
            duration: 2048,
            loop_start: 0,
            loop_end: 0,
        }),
        case!("SetTrackGain", false, |f| C::SetTrackGain(f.synth, 0.5)),
        case!("SetAutomationLane", false, |f| C::SetAutomationLane {
            track_id: f.empty,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(
                AutomationLane::new(AutomationTarget::TrackPan)
            ),
        }),
        case!("RemoveAutomationLane", false, |f| C::RemoveAutomationLane {
            track_id: f.synth,
            lane_id: f.lane,
        }),
        case!("SetTrackPan", false, |f| C::SetTrackPan(f.synth, -0.5)),
        case!("SetTrackMute", false, |f| C::SetTrackMute(f.synth, true)),
        case!("SetAutomationOverride", false, |f| {
            C::SetAutomationOverride {
                track_id: f.synth,
                target: AutomationTarget::TrackPan,
                overridden: true,
            }
        }),
        case!("UpdateAutomationGesture", false, |f| {
            C::UpdateAutomationGesture {
                track_id: f.synth,
                target: AutomationTarget::TrackPan,
                normalized_value: 0.25,
                begin: true,
            }
        }),
        case!("EndAutomationGesture", false, |f| C::EndAutomationGesture {
            track_id: f.synth,
            target: AutomationTarget::TrackPan,
        }),
        case!("SetTrackSolo", false, |f| C::SetTrackSolo(f.synth, true)),
        case!("SetTrackFrozen", false, |f| C::SetTrackFrozen(
            f.synth, None
        )),
        case!("SetMidiEffects", false, |f| C::SetMidiEffects(
            f.synth,
            Default::default()
        )),
        case!("SetTrackSwingOffset", false, |f| C::SetTrackSwingOffset(
            f.synth, None
        )),
        case!("SetTrackDelay", false, |f| C::SetTrackDelay(f.synth, 40.0)),
        case!("SetTrackMidiOutput", false, |f| C::SetTrackMidiOutput(
            f.synth,
            Some(foniq_core::track::TrackMidiOutput::new(0, 1))
        )),
        case!("SetMidiSync", false, |_| C::SetMidiSync {
            settings: foniq_core::midi_sync::SyncSettings {
                clock: true,
                transport: true,
                mtc: None,
                mtc_offset_seconds: 0.0,
            },
            slots: 1,
        }),
        case!("AddBus", false, |_| C::add_bus(TrackId::new())),
        case!("RemoveBus", false, |f| C::RemoveBus(f.bus)),
        case!("SetSend", false, |f| C::SetSend {
            track_id: f.empty,
            bus_id: f.bus,
            amount: 0.5,
        }),
        case!("SetSampleRate", false, |_| C::SetSampleRate(48_000)),
        case!("SetMulticore", false, |_| C::SetMulticore(false)),
        case!("SetEffectSpectrumTap", false, |f| {
            C::SetEffectSpectrumTap(Some(crate::effect_spectrum::EffectSpectrumTarget {
                track_id: f.synth,
                effect_id: f.effect,
                position: crate::effect_spectrum::EffectSpectrumPosition::Output,
                generation: 1,
            }))
        }),
        case!("SetSideSpectrumTap", false, |f| {
            C::SetSideSpectrumTap(Some(crate::effect_spectrum::EffectSpectrumTarget {
                track_id: f.synth,
                effect_id: f.effect,
                position: crate::effect_spectrum::EffectSpectrumPosition::Output,
                generation: 1,
            }))
        }),
        case!("SetEffectMeterChannel", false, |f| {
            C::SetEffectMeterChannel {
                track_id: Some(f.synth),
                generation: 1,
            }
        }),
        case!("RemoveEffect", false, |f| C::RemoveEffect(
            f.synth, f.effect
        )),
        case!("SetEffectParam", false, |f| C::SetEffectParam {
            track_id: f.synth,
            effect_id: f.effect,
            param_index: 0,
            value: 0.5,
        }),
        case!("SetEffectBypass", false, |f| C::SetEffectBypass {
            track_id: f.synth,
            effect_id: f.effect,
            bypass: true,
        }),
        case!("MoveEffect", false, |f| C::MoveEffect {
            track_id: f.synth,
            effect_id: f.effect,
            new_index: 0,
        }),
        case!(
            "RemoveTrackInstrument",
            false,
            |f| C::RemoveTrackInstrument(f.synth)
        ),
        case!("SetNoteClipBounds", false, |f| C::SetNoteClipBounds {
            track_id: f.synth,
            clip_id: f.note_clip,
            duration_beats: 2.0,
            start_marker_beats: 0.5,
            loop_start_beats: 0.5,
            loop_end_beats: 1.5,
        }),
        case!("SetNoteClipGrooveGrid", false, |f| {
            C::SetNoteClipGrooveGrid {
                track_id: f.synth,
                clip_id: f.note_clip,
                groove_grid: Default::default(),
            }
        }),
        case!("AddNoteClip", false, |f| add_note_clip(
            f.empty,
            ClipId::new()
        )),
        case!("RemoveNoteClip", false, |f| C::RemoveNoteClip(
            f.synth,
            f.note_clip
        )),
        case!("BeginContentRebuild", false, |_| C::BeginContentRebuild),
        case!(
            "EndContentRebuild",
            false,
            |commands, _| {
                assert!(commands.push(C::BeginContentRebuild).is_ok());
            },
            |_| C::EndContentRebuild
        ),
        case!("MoveNoteClip", false, |f| C::MoveNoteClip {
            track_id: f.synth,
            clip_id: f.note_clip,
            new_position_beats: 1.0,
        }),
        case!("AddNote", false, |f| C::AddNote {
            track_id: f.synth,
            clip_id: f.empty_note_clip,
            insertion: crate::clip_insertion::PreparedNoteInsertion::new(note()),
        }),
        case!("RemoveNote", false, |f| C::RemoveNote {
            track_id: f.synth,
            clip_id: f.note_clip,
            note_index: 0,
        }),
        case!("EditNote", false, |f| C::EditNote {
            track_id: f.synth,
            clip_id: f.note_clip,
            note_index: 0,
            note: note(),
        }),
        case!("SetInstrumentParam", false, |f| C::SetInstrumentParam {
            track_id: f.synth,
            param_index: 0,
            value: 0.5,
        }),
        case!(
            "LoadSamplerSample",
            false,
            |commands, f| {
                prepare_populated_sampler_replacement(commands, f);
            },
            |f| C::LoadSamplerSample {
                track_id: f.empty,
                sample: audio(1024),
                sample_name: "Hit".into(),
            }
        ),
        case!("AddSamplerZone", false, |f| C::AddSamplerZone {
            track_id: f.empty,
            sample: audio(1024),
            sample_name: "Zone".into(),
            spec: foniq_instruments::sampler_zones::SampleZoneSpec {
                root: 60,
                key_low: 0,
                key_high: 127,
                velocity_low: 1,
                velocity_high: 127,
            },
        }),
        case!("RemoveSamplerZone", false, |f| C::RemoveSamplerZone {
            track_id: f.empty,
            index: 0,
        }),
        case!("LoadDrumRackPadSample", false, |f| {
            C::LoadDrumRackPadSample {
                track_id: f.drums,
                pad_index: 0,
                sample: audio(1024),
                sample_name: "Kick".into(),
            }
        }),
        case!("ClearDrumRackPad", false, |f| C::ClearDrumRackPad {
            track_id: f.drums,
            pad_index: 0,
        }),
        case!(
            "SetDrumRackPadState",
            false,
            |f| C::set_drum_rack_pad_state(f.drums, 0, Default::default())
        ),
        case!("SetDrumRackPadParam", false, |f| C::SetDrumRackPadParam {
            track_id: f.drums,
            pad_index: 0,
            param_index: 0,
            value: 0.5,
        }),
        case!("SetArrangementRecording", false, |_| {
            C::SetArrangementRecording(true)
        }),
        case!("SetArrangementLoop", false, |_| C::SetArrangementLoop(true)),
        case!("SetArrangementLoopRegion", false, |_| {
            C::SetArrangementLoopRegion {
                start: 0,
                end: 48_000,
            }
        }),
        case!("SetClipLoop", false, |f| C::SetClipLoop {
            track_id: f.audio,
            clip_id: f.clip,
            enabled: true,
            loop_start: 0,
            loop_end: 1024,
        }),
        case!("SetClipStartMarker", false, |f| C::SetClipStartMarker {
            track_id: f.audio,
            clip_id: f.clip,
            start_marker: 64,
        }),
        case!("SetNoteClipLoop", false, |f| C::SetNoteClipLoop {
            track_id: f.synth,
            clip_id: f.note_clip,
            enabled: true,
            loop_start_beats: 0.0,
            loop_end_beats: 2.0,
        }),
        case!("SetNoteClipStartMarker", false, |f| {
            C::SetNoteClipStartMarker {
                track_id: f.synth,
                clip_id: f.note_clip,
                start_marker_beats: 0.5,
            }
        }),
        case!("StartAudition", false, |_| C::StartAudition {
            audio: audio(4096),
            start: crate::commands::AuditionStart::Immediate,
            looped: false,
        }),
        case!("ReplaceAuditionAudio", false, |_| C::ReplaceAuditionAudio {
            audio: audio(4096)
        }),
        case!("StopAudition", false, |_| C::StopAudition),
        case!("SeekAudition", false, |_| C::SeekAudition {
            position_frames: 128
        }),
        case!("SetAuditionGain", false, |_| C::SetAuditionGain(0.5)),
        case!("StartMidiAudition", false, |f| C::StartMidiAudition {
            pattern: Arc::new(crate::midi_audition::MidiAuditionPattern::new(
                vec![MidiNote {
                    pitch: 60,
                    velocity: 100,
                    start_beat: 0.0,
                    duration_beats: 1.0,
                    play: Default::default()
                }],
                4.0,
            )),
            target: Some(f.synth),
            start: crate::commands::AuditionStart::Immediate,
            looped: true,
        }),
        case!("SetAuditionVoice", false, |_| C::SetAuditionVoice(
            foniq_instruments::create_instrument(InstrumentKind::SubtractiveSynth, 48_000.0)
        )),
        case!("ExternalNoteOn", false, |f| C::ExternalNoteOn {
            track_id: f.synth,
            pitch: 60,
            velocity: 100,
        }),
        case!("ExternalNoteOff", false, |f| C::ExternalNoteOff {
            track_id: f.synth,
            pitch: 60,
        }),
        case!("AllNotesOff", false, |_| C::AllNotesOff),
        case!("InsertEffect", false, |f| C::InsertEffect {
            track_id: f.empty,
            effect_id: EffectId::new(),
            effect: foniq_dsp::factory::create_effect(
                foniq_core::effect::EffectType::Gain,
                48_000.0
            ),
            position: None,
        }),
        case!("AuditionNote", false, |f| C::AuditionNote {
            track_id: f.synth,
            pitch: 60,
            velocity: 100,
            on: true,
        }),
        case!("SetInstrument", false, |f| C::SetInstrument {
            track_id: f.empty,
            instrument: foniq_instruments::create_instrument(
                InstrumentKind::SubtractiveSynth,
                48_000.0
            ),
        }),
    ]
}

#[path = "engine_command_allocation_tests_populated_and_add_clip.rs"]
mod populated_and_add_clip;

#[path = "engine_command_allocation_tests_missing_track_and_contracts.rs"]
mod missing_track_and_contracts;
