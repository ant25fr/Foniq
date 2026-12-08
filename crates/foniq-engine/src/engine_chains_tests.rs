//! Independent track chains render the same on several threads as on one.

use super::*;
use foniq_core::effect::EffectType;
use foniq_core::id::{ClipId, EffectId};
use foniq_core::midi::InstrumentKind;
use foniq_core::routing::{RoutingChannel, RoutingEffect};

fn channel(id: TrackId) -> RoutingChannel {
    RoutingChannel {
        id,
        is_bus: false,
        effects: vec![],
        sends: vec![],
        output: None,
        midi_from: None,
    }
}

fn effect(id: EffectId) -> RoutingEffect {
    RoutingEffect {
        id,
        inputs: vec![],
        assignments: vec![],
        inactive_inputs: vec![],
    }
}

/// A clip of two tones, different on each side, so effects have work.
fn tones(hz: f32) -> EngineClip {
    let frames = 48_000;
    let side = |offset: f32| -> Vec<f32> {
        (0..frames)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                0.3 * (std::f32::consts::TAU * hz * t).sin()
                    + 0.1 * (std::f32::consts::TAU * (hz * 2.7 + offset) * t).sin()
            })
            .collect()
    };
    EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo: false,
        audition: false,
        id: ClipId::new(),
        audio: Arc::new(DecodedAudio {
            sample_rate: 48_000,
            channels: vec![side(0.0), side(13.0)],
        }),
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: frames as u64,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    }
}

/// The project's identities, the same for every engine built from it.
struct Project {
    synths: Vec<TrackId>,
    audio: Vec<TrackId>,
    group: TrackId,
    reverb_return: TrackId,
    /// Each track's effects, by kind.
    effects: Vec<(TrackId, Vec<(EffectId, EffectType)>)>,
}

impl Project {
    fn new() -> Self {
        let synths: Vec<TrackId> = (0..4).map(|_| TrackId::new()).collect();
        let audio: Vec<TrackId> = (0..4).map(|_| TrackId::new()).collect();
        let group = TrackId::new();
        let reverb_return = TrackId::new();
        let kinds = [
            EffectType::Filter,
            EffectType::Delay,
            EffectType::Compressor,
            EffectType::Reverb,
        ];
        let mut effects = Vec::new();
        for (number, &track) in synths.iter().chain(&audio).enumerate() {
            let chain = (0..1 + number % 3)
                .map(|step| (EffectId::new(), kinds[(number + step) % kinds.len()]))
                .collect();
            effects.push((track, chain));
        }
        effects.push((group, vec![(EffectId::new(), EffectType::Compressor)]));
        effects.push((reverb_return, vec![(EffectId::new(), EffectType::Reverb)]));
        Self {
            synths,
            audio,
            group,
            reverb_return,
            effects,
        }
    }

    fn engine(&self, threads: usize) -> AudioEngine {
        let (mut engine, _, _) = AudioEngine::new();
        engine.sample_rate = 48_000;
        let mut models = Vec::new();
        for (track, chain) in &self.effects {
            let bus = *track == self.group || *track == self.reverb_return;
            let mut model = channel(*track);
            model.is_bus = bus;
            model.effects = chain.iter().map(|(id, _)| effect(*id)).collect();
            let mut strip = EngineTrack::new(*track);
            for (id, kind) in chain {
                strip.effects.push(EffectSlot {
                    levels: Default::default(),
                    id: *id,
                    effect: foniq_dsp::factory::create_effect(*kind, 48_000.0),
                    bypass: false,
                });
            }
            strip.pan = if models.len() % 2 == 0 { -0.4 } else { 0.3 };
            // Two synths through the group, every audio track to the return.
            if self.synths[..2].contains(track) {
                model.output = Some(self.group);
            }
            if let Some(number) = self.audio.iter().position(|audio| audio == track) {
                model.sends = vec![self.reverb_return];
                strip
                    .sends
                    .push((self.reverb_return, 0.2 * (number + 1) as f32));
                strip
                    .playback_source
                    .clips
                    .push(tones(110.0 * (number + 1) as f32));
            }
            if let Some(number) = self.synths.iter().position(|synth| synth == track) {
                let mut synth = foniq_instruments::create_instrument(
                    InstrumentKind::SubtractiveSynth,
                    48_000.0,
                );
                synth.note_on(48 + 7 * number as u8, 100);
                synth.note_on(55 + 7 * number as u8, 90);
                strip.instrument = Some(synth);
            }
            models.push(model);
            if bus {
                engine.buses.push(Box::new(strip));
            } else {
                engine.tracks.push(Box::new(strip));
            }
        }
        let mut master = channel(TrackId::MASTER);
        master.is_bus = true;
        models.push(master);
        engine.routing = crate::routing::PreparedRouting::prepare(&models, 512).unwrap();
        engine.project_routing_published = true;
        engine.transport.play();
        engine.use_render_threads(threads);
        engine
    }
}

fn render(engine: &mut AudioEngine, blocks: usize) -> Vec<f32> {
    let mut all = Vec::new();
    let mut output = vec![0.0f32; 256 * 2];
    for _ in 0..blocks {
        engine.process(&mut output, 2);
        all.extend_from_slice(&output);
    }
    all
}

#[test]
fn chains_on_several_threads_sound_exactly_as_on_one() {
    let project = Project::new();
    let mut alone = project.engine(0);
    let mut threaded = project.engine(3);
    assert_eq!(alone.render_threads(), 0);
    assert_eq!(threaded.render_threads(), 3);
    let one = render(&mut alone, 120);
    let many = render(&mut threaded, 120);
    // Every track chain went to the jobs: the 8 tracks, not the buses.
    assert_eq!(threaded.routing.chain_jobs.len(), 8);
    assert!(
        one.iter().any(|sample| sample.abs() > 0.01),
        "the project is silent"
    );
    assert!(one.iter().all(|sample| sample.is_finite()));
    let first_difference = one
        .iter()
        .zip(&many)
        .position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(first_difference, None, "the threaded render differs");
}

#[test]
fn chains_tied_to_another_channel_stay_in_the_walk() {
    let project = Project::new();
    let mut engine = project.engine(2);
    render(&mut engine, 2);
    assert_eq!(engine.routing.chain_jobs.len(), 8);
    // A track whose notes another track plays stays out of the jobs.
    let played = project.synths[2];
    let listener = engine.routing.channel_indices[&project.synths[3]];
    let index = engine.routing.channel_indices[&played];
    engine.routing.channels[listener].note_source = Some(index);
    render(&mut engine, 1);
    assert!(!engine.routing.chain_eligible[index]);
    assert!(!engine.routing.chain_eligible[listener]);
    assert_eq!(engine.routing.chain_jobs.len(), 6);
    engine.routing.channels[listener].note_source = None;
    // Turning the threads off keeps the same chains, rendered in turn.
    engine.set_multicore(false);
    render(&mut engine, 1);
    assert_eq!(engine.routing.chain_jobs.len(), 8);
}

/// Everything the watching readers took from `engine` over `blocks`.
struct Taps {
    output: Vec<f32>,
    spectrum: Vec<f32>,
    effect_input: Vec<f32>,
    effect_output: Vec<f32>,
    side: Vec<f32>,
    stem: Vec<f32>,
}

fn watch(project: &Project, engine: &mut AudioEngine, blocks: usize) -> Taps {
    use crate::effect_spectrum::{EffectSpectrumPosition, EffectSpectrumTarget};
    let watched = project.audio[1];
    let (_, chain) = project
        .effects
        .iter()
        .find(|(track, _)| *track == watched)
        .unwrap();
    let effect_id = chain[0].0;
    let target = |position| {
        Some(EffectSpectrumTarget {
            track_id: watched,
            effect_id,
            position,
            generation: 1,
        })
    };
    engine.spectrum_track = Some(watched);
    engine
        .side_spectrum
        .select(target(EffectSpectrumPosition::Output));
    engine.collect_offline_stems(&[watched], 256 * blocks);
    let mut spectrum_rx = engine.take_spectrum_consumer().unwrap();
    let mut effect_rx = engine.take_effect_spectrum_consumer().unwrap();
    let mut side_rx = engine.take_side_spectrum_consumer().unwrap();
    let mut taps = Taps {
        output: Vec::new(),
        spectrum: Vec::new(),
        effect_input: Vec::new(),
        effect_output: Vec::new(),
        side: Vec::new(),
        stem: Vec::new(),
    };
    let mut output = vec![0.0f32; 256 * 2];
    for block in 0..blocks {
        // The analyser is moved from the input to the output halfway.
        let position = if block < blocks / 2 {
            EffectSpectrumPosition::Input
        } else {
            EffectSpectrumPosition::Output
        };
        engine.effect_spectrum.select(target(position));
        engine.process(&mut output, 2);
        taps.output.extend_from_slice(&output);
        while let Ok(value) = spectrum_rx.pop() {
            taps.spectrum.push(value);
        }
        while let Ok(sample) = effect_rx.pop() {
            match position {
                EffectSpectrumPosition::Input => taps.effect_input.push(sample.value),
                EffectSpectrumPosition::Output => taps.effect_output.push(sample.value),
            }
        }
        while let Ok(sample) = side_rx.pop() {
            taps.side.push(sample.value);
        }
    }
    taps.stem = engine
        .take_offline_stems()
        .into_iter()
        .flat_map(|(_, _, samples)| samples)
        .collect();
    taps
}

#[test]
fn a_watched_track_renders_apart_and_its_readers_hear_the_same() {
    let project = Project::new();
    let mut walked = project.engine(0);
    walked.walk_only = true;
    let mut threaded = project.engine(3);
    let blocks = 40;
    let before = watch(&project, &mut walked, blocks);
    let after = watch(&project, &mut threaded, blocks);
    assert!(walked.routing.chain_jobs.is_empty());
    // The watched track is one of the jobs now.
    assert_eq!(threaded.routing.chain_jobs.len(), 8);
    for (name, a, b) in [
        ("output", &before.output, &after.output),
        ("spectrum", &before.spectrum, &after.spectrum),
        ("effect input", &before.effect_input, &after.effect_input),
        ("effect output", &before.effect_output, &after.effect_output),
        ("side", &before.side, &after.side),
        ("stem", &before.stem, &after.stem),
    ] {
        assert!(!a.is_empty(), "{name}: nothing was read");
        assert!(a.iter().any(|value| *value != 0.0), "{name}: silent");
        assert_eq!(a.len(), b.len(), "{name}: not as long");
        let first = a
            .iter()
            .zip(b)
            .position(|(x, y)| x.to_bits() != y.to_bits());
        assert_eq!(first, None, "{name} differs");
    }
}

#[test]
#[ignore = "measures the speed-up; run with --ignored --nocapture in release"]
fn measure_the_speed_up_on_a_heavy_project() {
    let heavy = |threads: usize| {
        let mut project = Project::new();
        project.synths = (0..8).map(|_| TrackId::new()).collect();
        project.audio = (0..8).map(|_| TrackId::new()).collect();
        project.effects.clear();
        for &track in project.synths.iter().chain(&project.audio) {
            project.effects.push((
                track,
                vec![
                    (EffectId::new(), EffectType::Reverb),
                    (EffectId::new(), EffectType::Compressor),
                    (EffectId::new(), EffectType::Delay),
                ],
            ));
        }
        project.effects.push((
            project.group,
            vec![(EffectId::new(), EffectType::Compressor)],
        ));
        project.effects.push((
            project.reverb_return,
            vec![(EffectId::new(), EffectType::Reverb)],
        ));
        project.engine(threads)
    };
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let blocks = 48_000 * 10 / 256;
    let mut serial = heavy(0);
    let started = std::time::Instant::now();
    let one = render(&mut serial, blocks);
    let alone = started.elapsed();
    for threads in [1, 3, cores.saturating_sub(1).max(1)] {
        let mut parallel = heavy(threads);
        let started = std::time::Instant::now();
        let many = render(&mut parallel, blocks);
        let took = started.elapsed();
        assert_eq!(one.len(), many.len());
        println!(
            "10 s, 16 tracks, 256-frame blocks: 1 thread {:.0} ms, {} more threads {:.0} ms ({:.1}x)",
            alone.as_secs_f64() * 1e3,
            threads,
            took.as_secs_f64() * 1e3,
            alone.as_secs_f64() / took.as_secs_f64()
        );
    }
}

/// An instrument that renders like `inner` until `after` blocks, then panics.
struct FailingInstrument {
    inner: crate::test_support::DelayProbeInstrument,
    after: usize,
}

impl foniq_instruments::Instrument for FailingInstrument {
    fn instrument_kind(&self) -> InstrumentKind {
        self.inner.instrument_kind()
    }
    fn param_descriptors(&self) -> &'static [foniq_core::effect::ParamDescriptor] {
        self.inner.param_descriptors()
    }
    fn set_param(&mut self, index: usize, value: f32) -> bool {
        self.inner.set_param(index, value)
    }
    fn get_param(&self, index: usize) -> f32 {
        self.inner.get_param(index)
    }
    fn note_on(&mut self, pitch: u8, velocity: u8) {
        self.inner.note_on(pitch, velocity);
    }
    fn note_off(&mut self, pitch: u8) {
        self.inner.note_off(pitch);
    }
    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        if self.after == 0 {
            buffer.fill(f32::NAN);
            panic!("a failing instrument");
        }
        self.after -= 1;
        self.inner.render(buffer, channels);
    }
    fn reset(&mut self) {
        self.inner.reset();
    }
}

#[test]
fn a_chain_that_panics_goes_silent_the_same_way_with_or_without_threads() {
    let project = Project::new();
    let failing = project.synths[2];
    let mut renders = Vec::new();
    for threads in [0, 3] {
        let mut engine = project.engine(threads);
        let index = engine
            .tracks
            .iter()
            .position(|track| track.id == failing)
            .unwrap();
        engine.tracks[index].instrument = Some(Box::new(FailingInstrument {
            inner: crate::test_support::DelayProbeInstrument::new(0, 0.5),
            after: 3,
        }));
        let output = render(&mut engine, 20);
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert!(output.iter().any(|sample| sample.abs() > 0.01));
        assert!(engine.tracks[index].chain_failed);
        // Each block hands the interface what failed; this one went out.
        assert!(!engine.tracks[index].chain_failure_unreported);
        engine.tracks[index].chain_failure_unreported = true;
        assert_eq!(
            engine.take_device_processing_error(),
            Some((failing, None, super::processing::CHAIN_PANIC_REASON))
        );
        assert_eq!(engine.take_device_processing_error(), None);
        renders.push(output);
    }
    let first = renders[0]
        .iter()
        .zip(&renders[1])
        .position(|(a, b)| a.to_bits() != b.to_bits());
    assert_eq!(first, None, "the threaded render differs");
}
