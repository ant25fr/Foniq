//! Compensated routing preserves alignment across prepared graph and device edits.

use super::*;
use crate::events::{
    InstrumentNoteInputEvent, PerformanceCaptureStartedEvent, SourceNoteInputEvent,
};
use crate::test_support::DelayProbe;
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::id::{ClipId, EffectId};
use foniq_core::routing::*;
use foniq_dsp::effect::AudioEffect;

fn channel(id: TrackId, fx: &[EffectId]) -> RoutingChannel {
    RoutingChannel {
        id,
        is_bus: false,
        sends: vec![],
        effects: fx
            .iter()
            .map(|&id| RoutingEffect {
                inactive_inputs: vec![],
                id,
                inputs: vec![],
                assignments: vec![],
            })
            .collect(),
        output: None,
        midi_from: None,
    }
}

fn pulse_clip(track_id: TrackId, amplitude: f32) -> EngineCommand {
    let mut samples = vec![0.0; 4096];
    for onset in [0, 17, 511, 1030] {
        samples[onset] = amplitude;
    }
    EngineCommand::AddClip {
        gain_envelope: Default::default(),
        insertion: crate::clip_insertion::PreparedClipInsertion::new(),
        track_id,
        clip_id: ClipId::new(),
        audio: Arc::new(DecodedAudio {
            channels: vec![samples.clone(), samples],
            sample_rate: 44100,
        }),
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

fn cancellation_run(reported: u32, bypass: bool, order_reversed: bool) -> Vec<f32> {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let delayed = TrackId::new();
    let dry = TrackId::new();
    let fx = EffectId::new();
    for id in if order_reversed {
        [dry, delayed]
    } else {
        [delayed, dry]
    } {
        commands.push(EngineCommand::add_track(id)).unwrap();
    }
    commands.push(pulse_clip(delayed, 1.0)).unwrap();
    commands.push(pulse_clip(dry, -1.0)).unwrap();
    commands
        .push(EngineCommand::InsertEffect {
            track_id: delayed,
            effect_id: fx,
            effect: Box::new(DelayProbe::with_report(137, reported)),
            position: None,
        })
        .unwrap();
    let channels = [
        channel(dry, &[]),
        channel(delayed, &[fx]),
        channel(TrackId::MASTER, &[]),
    ];
    let reports = [(
        RoutingNode {
            channel: delayed,
            stage: NodeStage::Effect(fx),
        },
        reported,
    )];
    let plan =
        crate::routing::PreparedRouting::prepare_compensated(&channels, 512, &reports, &[], 3)
            .unwrap();
    commands.push(EngineCommand::SetRouting(plan)).unwrap();
    commands.push(EngineCommand::Play).unwrap();
    engine.drain_commands();
    engine
        .tracks
        .iter_mut()
        .find(|track| track.id == delayed)
        .unwrap()
        .effects[0]
        .bypass = bypass;
    let mut result = Vec::new();
    for frames in [1, 17, 511, 3, 64].into_iter().cycle().take(20) {
        let mut block = vec![0.0; frames * 2];
        engine.process(&mut block, 2);
        result.extend(block);
        while events.pop().is_ok() {}
    }
    result
}

#[test]
fn production_graph_aligns_parallel_pulses_independent_of_source_order() {
    for reversed in [false, true] {
        let actual = cancellation_run(137, false, reversed);
        assert!(actual.iter().all(|sample| sample.abs() <= 1e-7));
    }
    let wrong = cancellation_run(138, false, false);
    assert!(wrong.iter().any(|sample| sample.abs() > 0.1));
    let uncompensated = cancellation_run(0, false, false);
    assert!(uncompensated.iter().any(|sample| sample.abs() > 0.1));
}

#[test]
fn host_bypass_preserves_declared_processing_delay() {
    let bypassed = cancellation_run(137, true, false);
    assert!(bypassed.iter().all(|sample| sample.abs() <= 1e-7));
}

struct ChangingDelay {
    inner: DelayProbe,
    pending: Arc<std::sync::atomic::AtomicU32>,
    stopped: bool,
}

impl AudioEffect for ChangingDelay {
    fn latency_samples(&self) -> u32 {
        self.inner.latency_samples()
    }
    fn reconfiguration_requested(&self) -> bool {
        self.pending.load(std::sync::atomic::Ordering::Acquire) != self.inner.latency_samples()
    }
    fn stop_for_reconfiguration(&mut self) {
        self.stopped = true;
    }
    fn reconfigure_on_main_thread(&mut self) -> Result<(), String> {
        assert!(self.stopped);
        let report = self.pending.load(std::sync::atomic::Ordering::Acquire);
        self.inner.set_report(report);
        if report <= 4096 {
            self.inner.set_actual_delay(report);
        }
        self.stopped = false;
        Ok(())
    }
    fn effect_type(&self) -> EffectType {
        EffectType::Gain
    }
    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        &[]
    }
    fn set_param(&mut self, _: usize, _: f32) -> bool {
        false
    }
    fn get_param(&self, _: usize) -> f32 {
        0.0
    }
    fn process(&mut self, samples: &mut [f32], channels: usize) {
        assert!(!self.stopped);
        self.inner.process(samples, channels);
    }
    fn reset(&mut self) {
        self.inner.reset();
    }
}

pub(super) fn changing_delay(
    initial: u32,
    pending: Arc<std::sync::atomic::AtomicU32>,
) -> Box<dyn AudioEffect> {
    Box::new(ChangingDelay {
        inner: DelayProbe::with_report(initial, initial),
        pending,
        stopped: false,
    })
}

#[test]
fn coordinated_latency_changes_keep_transport_running_and_regain_alignment() {
    use std::sync::atomic::{AtomicU32, Ordering};
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let delayed = TrackId::new();
    let dry = TrackId::new();
    let effect = EffectId::new();
    let pending = Arc::new(AtomicU32::new(137));
    for (id, amplitude) in [(delayed, 1.0), (dry, -1.0)] {
        commands.push(EngineCommand::add_track(id)).unwrap();
        let mut clip = pulse_clip(id, amplitude);
        if let EngineCommand::AddClip { audio, .. } = &mut clip {
            *audio = Arc::new(DecodedAudio {
                channels: vec![vec![amplitude; 4096]; 2],
                sample_rate: 44100,
            });
        }
        commands.push(clip).unwrap();
    }
    commands
        .push(EngineCommand::InsertEffect {
            track_id: delayed,
            effect_id: effect,
            effect: changing_delay(137, Arc::clone(&pending)),
            position: None,
        })
        .unwrap();
    let channels = [
        channel(delayed, &[effect]),
        channel(dry, &[]),
        channel(TrackId::MASTER, &[]),
    ];
    let make_plan = |report, generation| {
        crate::routing::PreparedRouting::prepare_compensated(
            &channels,
            64,
            &[(
                RoutingNode {
                    channel: delayed,
                    stage: NodeStage::Effect(effect),
                },
                report,
            )],
            &[],
            generation,
        )
    };
    commands
        .push(EngineCommand::SetRouting(make_plan(137, 1).unwrap()))
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    let mut output = [0.0; 128];
    for _ in 0..10 {
        engine.process(&mut output, 2);
        assert!(output.iter().all(|sample| sample.abs() < 1e-7));
        while events.pop().is_ok() {}
    }
    for (generation, report) in [(2, 521), (3, 137)] {
        pending.store(report, Ordering::Release);
        engine.process(&mut output, 2);
        assert!(engine.transport.is_playing());
        assert!(output.iter().all(|sample| *sample == 0.0));
        let mut device = loop {
            if let EngineEvent::DeviceReconfiguration(device) = events.pop().unwrap() {
                break device;
            }
        };
        device.reconfigure_on_main_thread().unwrap();
        commands
            .push(EngineCommand::ResumeDeviceReconfiguration {
                device,
                routing: make_plan(report, generation).unwrap(),
            })
            .unwrap();
        for _ in 0..12 {
            engine.process(&mut output, 2);
            assert!(engine.transport.is_playing());
            assert!(output.iter().all(|sample| sample.abs() < 1e-7));
            while events.pop().is_ok() {}
        }
        assert_eq!(engine.routing.as_ref().compensation.generation, generation);
    }
    pending.store(
        crate::compensation::MAX_DEVICE_LATENCY + 1,
        Ordering::Release,
    );
    engine.process(&mut output, 2);
    let mut device = loop {
        if let EngineEvent::DeviceReconfiguration(device) = events.pop().unwrap() {
            break device;
        }
    };
    device.reconfigure_on_main_thread().unwrap();
    assert!(make_plan(device.latency_samples(), 4).is_err());
    commands
        .push(EngineCommand::RejectDeviceReconfiguration {
            device,
            reason: "Controlled excessive latency report".into(),
        })
        .unwrap();
    engine.process(&mut output, 2);
    assert!(!engine.transport.is_playing());
    assert!(output.iter().all(|sample| *sample == 0.0));
}

#[test]
fn structural_effect_edit_can_wait_for_plan_in_a_later_callback() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track = TrackId::new();
    let effect = EffectId::new();
    commands.push(EngineCommand::add_track(track)).unwrap();
    commands.push(pulse_clip(track, 1.0)).unwrap();
    commands
        .push(EngineCommand::InsertEffect {
            track_id: track,
            effect_id: effect,
            effect: Box::new(DelayProbe::with_report(137, 137)),
            position: None,
        })
        .unwrap();
    let channels = [channel(track, &[effect]), channel(TrackId::MASTER, &[])];
    let reports = [(
        RoutingNode {
            channel: track,
            stage: NodeStage::Effect(effect),
        },
        137,
    )];
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare_compensated(&channels, 64, &reports, &[], 1)
                .unwrap(),
        ))
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    let mut block = [0.0; 128];
    for _ in 0..5 {
        engine.process(&mut block, 2);
        while events.pop().is_ok() {}
    }
    commands
        .push(EngineCommand::RemoveEffect(track, effect))
        .unwrap();
    engine.process(&mut block, 2);
    assert!(engine.transport.is_playing());
    assert!(engine.compensation_plan.awaiting_structural_plan());
    assert!(block.iter().all(|&value| value == 0.0));
    assert!(
        !std::iter::from_fn(|| events.pop().ok()).any(|event| matches!(
            event,
            EngineEvent::CompensationInvalid { .. } | EngineEvent::PlaybackStopped
        ))
    );
    let channels = [channel(track, &[]), channel(TrackId::MASTER, &[])];
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare_compensated(&channels, 64, &[], &[], 2)
                .unwrap(),
        ))
        .unwrap();
    engine.process(&mut block, 2);
    assert!(engine.transport.is_playing());
    assert!(!engine.compensation_plan.awaiting_structural_plan());
    assert!(engine.compensation_plan.applied_plan_is_valid());
}

#[test]
fn automation_target_addition_and_point_edit_preserve_running_delay_history() {
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track = TrackId::new();
    let effect = EffectId::new();
    commands.push(EngineCommand::add_track(track)).unwrap();
    let mut clip = pulse_clip(track, 1.0);
    if let EngineCommand::AddClip { audio, .. } = &mut clip {
        *audio = Arc::new(DecodedAudio {
            channels: vec![vec![1.0; 4096]; 2],
            sample_rate: 44100,
        });
    }
    commands.push(clip).unwrap();
    commands
        .push(EngineCommand::InsertEffect {
            track_id: track,
            effect_id: effect,
            effect: Box::new(DelayProbe::with_report(137, 137)),
            position: None,
        })
        .unwrap();
    let channels = [channel(track, &[effect]), channel(TrackId::MASTER, &[])];
    let reports = [(
        RoutingNode {
            channel: track,
            stage: NodeStage::Effect(effect),
        },
        137,
    )];
    let make = |generation, targets: &[AutomationTarget]| {
        let mut plan = crate::routing::PreparedRouting::prepare_compensated(
            &channels,
            64,
            &reports,
            &[],
            generation,
        )
        .unwrap();
        plan.configure_automation(
            &targets
                .iter()
                .map(|&target| (track, target))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        plan
    };
    let gain = AutomationTarget::TrackGain;
    let mut lane = AutomationLane::new(gain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.5,
        curve: 0.0,
    });
    commands
        .push(EngineCommand::SetAutomationLane {
            track_id: track,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane.clone()),
        })
        .unwrap();
    commands
        .push(EngineCommand::SetRouting(make(1, &[gain])))
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    let mut block = [0.0; 128];
    for _ in 0..5 {
        engine.process(&mut block, 2);
        while events.pop().is_ok() {}
    }
    let before = block[0];
    assert!(before > 0.1);
    commands
        .push(EngineCommand::UpdateAutomationRouting(make(
            2,
            &[gain, AutomationTarget::TrackPan],
        )))
        .unwrap();
    engine.process(&mut block, 2);
    assert!(block.iter().all(|&value| (value - before).abs() < 1e-6));
    assert_eq!(engine.output_gate.remaining_morph_frames(), 0);
    lane.points[0].value = 0.25;
    commands
        .push(EngineCommand::SetAutomationLane {
            track_id: track,
            insertion: crate::clip_insertion::PreparedAutomationLaneInsertion::new(lane),
        })
        .unwrap();
    engine.process(&mut block, 2);
    assert!(block.iter().all(|&value| (value - before).abs() < 1e-6));
    for _ in 0..3 {
        engine.process(&mut block, 2);
    }
    assert!(block
        .iter()
        .all(|&value| (value - before * 0.5).abs() < 1e-6));
    assert!(engine.transport.is_playing());
}

#[test]
fn reduced_monitoring_capture_uses_the_heard_clock() {
    use crate::playback_source::PreparedPlaybackSource;
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track = TrackId::new();
    let slow = TrackId::new();
    let fast_fx = EffectId::new();
    let slow_fx = EffectId::new();
    commands.push(EngineCommand::SetSampleRate(128)).unwrap();
    commands.push(EngineCommand::SetBpm(60.0)).unwrap();
    for (id, fx, delay) in [(track, fast_fx, 137), (slow, slow_fx, 521)] {
        commands.push(EngineCommand::add_track(id)).unwrap();
        commands
            .push(EngineCommand::InsertEffect {
                track_id: id,
                effect_id: fx,
                effect: Box::new(DelayProbe::with_report(delay, delay)),
                position: None,
            })
            .unwrap();
    }
    let channels = [
        channel(track, &[fast_fx]),
        channel(slow, &[slow_fx]),
        channel(TrackId::MASTER, &[]),
    ];
    let reports = [
        (
            RoutingNode {
                channel: track,
                stage: NodeStage::Effect(fast_fx),
            },
            137,
        ),
        (
            RoutingNode {
                channel: slow,
                stage: NodeStage::Effect(slow_fx),
            },
            521,
        ),
    ];
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare_compensated(
                &channels,
                64,
                &reports,
                &[track],
                1,
            )
            .unwrap(),
        ))
        .unwrap();
    let row = || {
        crate::test_support::launch_row(
            vec![(track, PreparedPlaybackSource::new(vec![], vec![], vec![]))],
            (4.0_f64 * 128.0) as u64,
            true,
        )
    };
    commands.push(row()).unwrap();
    for _ in 0..16 {
        engine.process(&mut [0.0; 128], 2);
        while events.pop().is_ok() {}
    }
    assert_eq!(engine.performance_position, 1024);
    commands.push(row()).unwrap();
    commands
        .push(EngineCommand::ExternalNoteOn {
            track_id: track,
            pitch: 60,
            velocity: 100,
        })
        .unwrap();
    commands
        .push(EngineCommand::StartPerformanceCapture)
        .unwrap();
    engine.process(&mut [0.0; 2], 2);
    let immediate: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
    assert!(immediate.iter().any(|event|matches!(event,EngineEvent::SourceNoteInput(SourceNoteInputEvent {position,..}) if position.effective_at_samples==1024)));
    assert!(immediate.iter().any(|event| matches!(
        event,
        EngineEvent::PerformanceCaptureStarted(PerformanceCaptureStartedEvent {
            effective_at_samples: 503,
            ..
        })
    )));
    for _ in 0..3 {
        engine.process(&mut [0.0; 128], 2);
    }
    let notes: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
    // The relaunched Clip is heard where the track's own path puts it.
    assert!(notes.iter().any(|event| matches!(
        event,
        EngineEvent::ClipTransitioned {
            effective_at_samples: 640,
            ..
        }
    )));
    assert!(notes.iter().any(|event| matches!(
        event,
        EngineEvent::InstrumentNoteInput(InstrumentNoteInputEvent {
            effective_at_samples: 640,
            ..
        })
    )));
    commands
        .push(EngineCommand::StartPerformanceCapture)
        .unwrap();
    engine.process(&mut [0.0; 2], 2);
    let restarted: Vec<_> = std::iter::from_fn(|| events.pop().ok()).collect();
    assert!(restarted.iter().any(|event| matches!(
        event,
        EngineEvent::PerformanceCaptureStarted(PerformanceCaptureStartedEvent {
            effective_at_samples: 696,
            ..
        })
    )));
}

#[test]
fn cold_reduced_monitoring_keeps_the_first_clip_sample_on_its_actual_path() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let fast = TrackId::new();
    let slow = TrackId::new();
    let fast_fx = EffectId::new();
    let slow_fx = EffectId::new();
    for (track, effect, delay) in [(fast, fast_fx, 137), (slow, slow_fx, 521)] {
        commands.push(EngineCommand::add_track(track)).unwrap();
        commands
            .push(pulse_clip(track, if track == fast { 1.0 } else { 0.0 }))
            .unwrap();
        commands
            .push(EngineCommand::InsertEffect {
                track_id: track,
                effect_id: effect,
                effect: Box::new(DelayProbe::with_report(delay, delay)),
                position: None,
            })
            .unwrap();
    }
    let channels = [
        channel(fast, &[fast_fx]),
        channel(slow, &[slow_fx]),
        channel(TrackId::MASTER, &[]),
    ];
    let reports = [
        (
            RoutingNode {
                channel: fast,
                stage: NodeStage::Effect(fast_fx),
            },
            137,
        ),
        (
            RoutingNode {
                channel: slow,
                stage: NodeStage::Effect(slow_fx),
            },
            521,
        ),
    ];
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare_compensated(
                &channels,
                64,
                &reports,
                &[fast],
                1,
            )
            .unwrap(),
        ))
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    let mut output = Vec::new();
    for _ in 0..10 {
        let mut block = [0.0; 128];
        engine.process(&mut block, 2);
        output.extend(block);
        while events.pop().is_ok() {}
    }
    assert_eq!(
        output
            .as_chunks::<2>()
            .0
            .iter()
            .position(|frame| frame[0].abs() > 0.1),
        Some(137)
    );
    commands.push(EngineCommand::Seek(511)).unwrap();
    let mut output = Vec::new();
    for _ in 0..5 {
        let mut block = [0.0; 128];
        engine.process(&mut block, 2);
        output.extend(block);
        while events.pop().is_ok() {}
    }
    assert_eq!(
        output
            .as_chunks::<2>()
            .0
            .iter()
            .position(|frame| frame[0].abs() > 0.1),
        Some(8)
    );
    // The already rendered pulse drains at 648; the newly sought pulse still
    // traverses its actual 137-sample device path instead of being advanced.
    assert!(output[137 * 2].abs() > 0.1);
    assert!(output[136 * 2].abs() < 1e-7);
}

#[test]
fn changed_rate_keeps_native_owners_but_rejects_their_old_configuration_even_after_republication() {
    for instrument in [false, true] {
        let (mut engine, mut commands, mut events) = AudioEngine::new();
        let track = TrackId::new();
        let effect = EffectId::new();
        commands.push(EngineCommand::add_track(track)).unwrap();
        if instrument {
            commands
                .push(EngineCommand::set_built_in_instrument(
                    track,
                    foniq_core::midi::InstrumentKind::SubtractiveSynth,
                    crate::engine::DEFAULT_SAMPLE_RATE,
                ))
                .unwrap();
        } else {
            commands
                .push(EngineCommand::insert_built_in_effect(
                    track,
                    effect,
                    EffectType::Filter,
                    crate::engine::DEFAULT_SAMPLE_RATE,
                ))
                .unwrap();
        }
        let channels = [
            channel(
                track,
                if instrument {
                    &[]
                } else {
                    std::slice::from_ref(&effect)
                },
            ),
            channel(TrackId::MASTER, &[]),
        ];
        let make = || {
            crate::routing::PreparedRouting::prepare_compensated(&channels, 64, &[], &[], 1)
                .unwrap()
        };
        commands.push(EngineCommand::SetRouting(make())).unwrap();
        commands.push(EngineCommand::Play).unwrap();
        engine.process(&mut [0.0; 128], 2);
        while events.pop().is_ok() {}
        commands.push(EngineCommand::SetSampleRate(48000)).unwrap();
        engine.process(&mut [0.0; 128], 2);
        assert!(!engine.transport.is_playing());
        assert!(!engine.compensation_plan.applied_plan_is_valid());
        assert!(std::iter::from_fn(||events.pop().ok()).any(|event|matches!(event,EngineEvent::CompensationInvalid{track_id,reason,..} if track_id==track && reason.contains("sample rate"))));
        let channel = engine
            .tracks
            .iter()
            .find(|channel| channel.id == track)
            .unwrap();
        assert!(if instrument {
            channel.instrument.is_some()
        } else {
            !channel.effects.is_empty()
        });
        commands.push(EngineCommand::SetRouting(make())).unwrap();
        commands.push(EngineCommand::Play).unwrap();
        engine.process(&mut [0.0; 128], 2);
        assert!(!engine.compensation_plan.applied_plan_is_valid());
        assert!(!engine.transport.is_playing());
    }
}
