//! Effects rest while the transport is stopped and silent.

use super::*;
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::id::EffectId;
use foniq_core::routing::{RoutingChannel, RoutingEffect};
use foniq_dsp::effect::AudioEffect;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts its calls; adds `level` to what it hears.
struct Probe {
    calls: Arc<AtomicUsize>,
    level: f32,
    sleeps: bool,
    /// What it says of its own rest, in seconds.
    rest_after: f32,
}

impl AudioEffect for Probe {
    fn may_sleep(&self) -> bool {
        self.sleeps
    }
    fn rest_after_seconds(&self) -> f32 {
        self.rest_after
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
    fn process(&mut self, samples: &mut [f32], _: usize) {
        self.calls.fetch_add(1, Ordering::Relaxed);
        samples.iter_mut().for_each(|sample| *sample += self.level);
    }
    fn reset(&mut self) {}
}

struct Stopped {
    engine: AudioEngine,
    commands: Producer<EngineCommand>,
    track: TrackId,
}

/// A stopped engine at 1 kHz with one track holding `chain`.
fn stopped(chain: Vec<(f32, bool, Arc<AtomicUsize>)>) -> Stopped {
    stopped_resting_after(chain, 4.0)
}

/// [`stopped`], each effect resting after `rest_after` seconds.
fn stopped_resting_after(chain: Vec<(f32, bool, Arc<AtomicUsize>)>, rest_after: f32) -> Stopped {
    let (mut engine, commands, _) = AudioEngine::new();
    engine.sample_rate = 1000;
    let track = TrackId::new();
    let mut strip = EngineTrack::new(track);
    let mut model = RoutingChannel {
        id: track,
        is_bus: false,
        effects: vec![],
        sends: vec![],
        output: None,
        midi_from: None,
    };
    for (level, sleeps, calls) in chain {
        let id = EffectId::new();
        model.effects.push(RoutingEffect {
            id,
            inputs: vec![],
            assignments: vec![],
            inactive_inputs: vec![],
        });
        strip.effects.push(EffectSlot {
            levels: Default::default(),
            id,
            effect: Box::new(Probe {
                calls,
                level,
                sleeps,
                rest_after,
            }),
            bypass: false,
        });
    }
    engine.tracks.push(Box::new(strip));
    let master = RoutingChannel {
        id: TrackId::MASTER,
        is_bus: true,
        effects: vec![],
        sends: vec![],
        output: None,
        midi_from: None,
    };
    engine.routing = crate::routing::PreparedRouting::prepare(&[model, master], 512).unwrap();
    engine.project_routing_published = true;
    Stopped {
        engine,
        commands,
        track,
    }
}

impl Stopped {
    /// Renders `seconds` in blocks of a tenth of a second.
    fn run(&mut self, seconds: usize) {
        let mut output = vec![0.0f32; 100 * 2];
        for _ in 0..seconds * 10 {
            self.engine.process(&mut output, 2);
        }
    }
}

#[test]
fn a_silent_effect_rests_while_stopped_and_wakes_on_a_command() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut stopped = stopped(vec![(0.0, true, Arc::clone(&calls))]);
    stopped.run(6);
    let resting = calls.load(Ordering::Relaxed);
    assert!(resting > 0);
    stopped.run(2);
    assert_eq!(calls.load(Ordering::Relaxed), resting, "it rests");

    let track = stopped.track;
    stopped
        .commands
        .push(EngineCommand::SetTrackGain(track, 0.5))
        .unwrap();
    stopped.run(1);
    assert!(
        calls.load(Ordering::Relaxed) > resting,
        "a command wakes it"
    );
}

#[test]
fn an_effect_that_hears_sound_or_a_plugin_never_rests() {
    let source = Arc::new(AtomicUsize::new(0));
    let heard = Arc::new(AtomicUsize::new(0));
    let plugin = Arc::new(AtomicUsize::new(0));
    let mut stopped = stopped(vec![
        (0.25, true, Arc::clone(&source)),
        (0.0, true, Arc::clone(&heard)),
    ]);
    let mut silent_plugin = self::stopped(vec![(0.0, false, Arc::clone(&plugin))]);
    stopped.run(6);
    silent_plugin.run(6);
    let (before, plugin_before) = (
        heard.load(Ordering::Relaxed),
        plugin.load(Ordering::Relaxed),
    );
    stopped.run(1);
    silent_plugin.run(1);
    assert!(heard.load(Ordering::Relaxed) > before);
    assert!(plugin.load(Ordering::Relaxed) > plugin_before);
}

#[test]
fn playback_wakes_a_resting_effect_from_its_first_block() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut stopped = stopped(vec![(0.0, true, Arc::clone(&calls))]);
    stopped.run(6);
    let resting = calls.load(Ordering::Relaxed);
    stopped.engine.transport.play();
    let mut output = vec![0.0f32; 100 * 2];
    stopped.engine.process(&mut output, 2);
    assert!(calls.load(Ordering::Relaxed) > resting);
}

#[test]
fn a_slow_delay_rests_only_after_the_silence_it_asks_for() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut stopped = stopped_resting_after(vec![(0.0, true, Arc::clone(&calls))], 20.0);
    stopped.run(10);
    let before = calls.load(Ordering::Relaxed);
    stopped.run(2);
    assert!(
        calls.load(Ordering::Relaxed) > before,
        "still called at 12 s"
    );
    stopped.run(10);
    let resting = calls.load(Ordering::Relaxed);
    stopped.run(2);
    assert_eq!(calls.load(Ordering::Relaxed), resting, "rests after 20 s");
    assert_eq!(
        foniq_dsp::delay::DelayEffect::new(48_000.0).rest_after_seconds(),
        20.0
    );
}
