//! A stopped, silent project costs little: its chains stay on the audio
//! thread, its effects rest even with a sidechain, and its instruments render
//! whole spans between notes (`docs/BUGS.md`, load of a stopped project).

use super::*;
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::id::EffectId;
use foniq_core::note_output::BlockNote;
use foniq_core::routing::{
    ExternalInputDescriptor, ExternalInputId, RoutingChannel, RoutingEffect, SidechainAssignment,
    SourceTap,
};
use foniq_dsp::effect::AudioEffect;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Adds `level` to what it hears; counts its calls and those made off the
/// thread that built it.
struct Probe {
    calls: Arc<AtomicUsize>,
    elsewhere: Arc<AtomicUsize>,
    level: Arc<AtomicU32>,
    sleeps: bool,
    home: std::thread::ThreadId,
}

impl AudioEffect for Probe {
    fn may_sleep(&self) -> bool {
        self.sleeps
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
        if std::thread::current().id() != self.home {
            self.elsewhere.fetch_add(1, Ordering::Relaxed);
        }
        let level = f32::from_bits(self.level.load(Ordering::Relaxed));
        if level != 0.0 {
            // Slow enough that the pool's threads take some of the jobs,
            // even on a machine busy with other tests.
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        samples.iter_mut().for_each(|sample| *sample += level);
    }
    fn reset(&mut self) {}
}

#[derive(Clone, Default)]
struct Counts {
    calls: Arc<AtomicUsize>,
    elsewhere: Arc<AtomicUsize>,
    level: Arc<AtomicU32>,
}

impl Counts {
    fn probe(&self, sleeps: bool) -> Box<dyn AudioEffect> {
        Box::new(Probe {
            calls: Arc::clone(&self.calls),
            elsewhere: Arc::clone(&self.elsewhere),
            level: Arc::clone(&self.level),
            sleeps,
            home: std::thread::current().id(),
        })
    }
    fn set_level(&self, level: f32) {
        self.level.store(level.to_bits(), Ordering::Relaxed);
    }
}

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

/// A stopped engine at 1 kHz. Each track holds one probe; the last track's
/// probe, when `keyed`, listens to the first track by a sidechain.
fn stopped(tracks: &[(Counts, bool)], keyed: bool) -> AudioEngine {
    let (mut engine, _, _) = AudioEngine::new();
    engine.sample_rate = 1000;
    let ids: Vec<TrackId> = tracks.iter().map(|_| TrackId::new()).collect();
    let mut models = Vec::new();
    for (number, ((counts, sleeps), &id)) in tracks.iter().zip(&ids).enumerate() {
        let effect = EffectId::new();
        let mut strip = EngineTrack::new(id);
        strip.effects.push(EffectSlot {
            levels: Default::default(),
            id: effect,
            effect: counts.probe(*sleeps),
            bypass: false,
        });
        engine.tracks.push(Box::new(strip));
        let key = keyed && number == tracks.len() - 1;
        let mut model = channel(id);
        model.effects.push(RoutingEffect {
            id: effect,
            inputs: if key {
                vec![ExternalInputDescriptor {
                    id: ExternalInputId(0),
                    name: "Sidechain".into(),
                    channels: 2,
                }]
            } else {
                vec![]
            },
            assignments: if key {
                vec![SidechainAssignment {
                    input_id: ExternalInputId(0),
                    input_name: "Sidechain".into(),
                    source: ids[0],
                    source_name: "Key".into(),
                    tap: SourceTap::AfterEffects,
                }]
            } else {
                vec![]
            },
            inactive_inputs: vec![],
        });
        models.push(model);
    }
    let mut master = channel(TrackId::MASTER);
    master.is_bus = true;
    models.push(master);
    engine.routing = crate::routing::PreparedRouting::prepare(&models, 512).unwrap();
    engine.project_routing_published = true;
    engine
}

/// Renders `blocks` blocks of a tenth of a second.
fn run(engine: &mut AudioEngine, blocks: usize) {
    let mut output = vec![0.0f32; 100 * 2];
    for _ in 0..blocks {
        engine.process(&mut output, 2);
    }
}

#[test]
fn silent_stopped_chains_stay_on_the_audio_thread_until_one_sounds() {
    let tracks: Vec<(Counts, bool)> = (0..3).map(|_| (Counts::default(), false)).collect();
    let mut engine = stopped(&tracks, false);
    engine.use_render_threads(2);
    assert_eq!(engine.render_threads(), 2);
    // The first block may still go to the pool: nothing is known yet.
    run(&mut engine, 2);
    assert_eq!(
        engine.routing.chain_jobs.len(),
        3,
        "every chain renders apart"
    );
    let elsewhere = |tracks: &[(Counts, bool)]| -> usize {
        tracks
            .iter()
            .map(|(counts, _)| counts.elsewhere.load(Ordering::Relaxed))
            .sum()
    };
    let before = elsewhere(&tracks);
    run(&mut engine, 30);
    assert_eq!(elsewhere(&tracks), before, "no thread woken for silence");
    assert!(
        tracks[0].0.calls.load(Ordering::Relaxed) >= 30,
        "still rendered"
    );

    // Chains that sound hand the next blocks to the pool again. All three
    // sound, so the audio thread cannot do every job itself while the
    // pool's threads wake.
    for (counts, _) in &tracks {
        counts.set_level(0.25);
    }
    // A pool thread takes a chain only if it wakes before the audio thread
    // has done them all, which a loaded machine does not promise within any
    // set number of blocks.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while elsewhere(&tracks) <= before && std::time::Instant::now() < deadline {
        run(&mut engine, 30);
        std::thread::yield_now();
    }
    assert!(
        elsewhere(&tracks) > before,
        "the pool takes the chains again"
    );
}

#[test]
fn an_effect_with_a_silent_sidechain_rests_and_wakes_when_the_key_sounds() {
    let key = Counts::default();
    let keyed = Counts::default();
    let mut engine = stopped(&[(key.clone(), false), (keyed.clone(), true)], true);
    run(&mut engine, 60);
    let resting = keyed.calls.load(Ordering::Relaxed);
    assert!(resting > 0);
    run(&mut engine, 20);
    assert_eq!(
        keyed.calls.load(Ordering::Relaxed),
        resting,
        "silent main input and sidechain: it rests"
    );

    key.set_level(0.5);
    run(&mut engine, 1);
    assert!(
        keyed.calls.load(Ordering::Relaxed) > resting,
        "the sidechain wakes it at once"
    );
}

/// Counts its render calls and logs the frame each note lands on.
struct Spans {
    renders: Arc<AtomicUsize>,
    notes: Arc<std::sync::Mutex<Vec<(u64, u8, bool)>>>,
    rendered: u64,
}

impl foniq_instruments::Instrument for Spans {
    fn instrument_kind(&self) -> foniq_core::midi::InstrumentKind {
        foniq_core::midi::InstrumentKind::SubtractiveSynth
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
    fn note_on(&mut self, pitch: u8, _: u8) {
        self.notes
            .lock()
            .unwrap()
            .push((self.rendered, pitch, true));
    }
    fn note_off(&mut self, pitch: u8) {
        self.notes
            .lock()
            .unwrap()
            .push((self.rendered, pitch, false));
    }
    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        self.renders.fetch_add(1, Ordering::Relaxed);
        self.rendered += (buffer.len() / channels) as u64;
    }
    fn reset(&mut self) {}
}

#[test]
fn a_stopped_instrument_renders_whole_spans_and_keeps_each_note_on_its_frame() {
    let renders = Arc::new(AtomicUsize::new(0));
    let notes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut track = EngineTrack::new(TrackId::new());
    track.instrument = Some(Box::new(Spans {
        renders: Arc::clone(&renders),
        notes: Arc::clone(&notes),
        rendered: 0,
    }));
    let _tempo = foniq_core::time::TempoMap::new(120.0, 48_000);
    let render = |track: &mut EngineTrack| {
        track.render_instrument_idle(128, 2);
    };
    render(&mut track);
    assert_eq!(
        renders.load(Ordering::Relaxed),
        1,
        "one call for a quiet block"
    );

    track.audition_notes.admit(
        Some(1),
        &[BlockNote::on(37, 60, 100), BlockNote::on(90, 64, 100)],
        128,
    );
    render(&mut track);
    assert_eq!(
        renders.load(Ordering::Relaxed),
        4,
        "three spans, not 128 calls"
    );
    assert_eq!(
        *notes.lock().unwrap(),
        vec![(128 + 37, 60, true), (128 + 90, 64, true)]
    );
}

#[test]
fn a_built_in_synth_sounds_the_same_rendered_in_spans_as_frame_by_frame() {
    let synth = || {
        foniq_instruments::create_instrument(
            foniq_core::midi::InstrumentKind::SubtractiveSynth,
            48_000.0,
        )
    };
    let mut track = EngineTrack::new(TrackId::new());
    track.instrument = Some(synth());
    track
        .audition_notes
        .admit(Some(1), &[BlockNote::on(37, 57, 100)], 256);
    let _tempo = foniq_core::time::TempoMap::new(120.0, 48_000);
    track.render_instrument_idle(256, 2);
    let spans = track.mix_buffer[..512].to_vec();

    let mut alone = synth();
    let mut frames = vec![0.0f32; 512];
    for frame in 0..256 {
        if frame == 37 {
            alone.note_on(57, 100);
        }
        alone.render(&mut frames[frame * 2..frame * 2 + 2], 2);
    }
    assert!(spans.iter().any(|sample| sample.abs() > 1e-4), "it sounds");
    for (a, b) in spans.iter().zip(&frames) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }
}

/// Every built-in instrument, loaded so that it sounds.
fn every_instrument() -> Vec<Box<dyn foniq_instruments::Instrument>> {
    let sample = Arc::new(DecodedAudio {
        sample_rate: 48_000,
        channels: vec![
            (0..9_600)
                .map(|i| 0.5 * (i as f32 * 0.031).sin() * (1.0 - i as f32 / 9_600.0))
                .collect();
            2
        ],
    });
    foniq_core::midi::InstrumentKind::all()
        .iter()
        .map(|&kind| {
            let mut instrument = foniq_instruments::create_instrument(kind, 48_000.0);
            let _ = instrument.load_sample(Arc::clone(&sample), "test".into());
            for pad in 0..4 {
                let _ = instrument.load_drum_pad_sample(pad, Arc::clone(&sample), "pad".into());
            }
            instrument
        })
        .collect()
}

/// Notes at frames, wheel moves and control changes between blocks, then a
/// long silence: everything a played clip hands an instrument.
const EVENTS: [(usize, u8, bool); 10] = [
    (13, 36, true),
    (13, 57, true),
    (200, 38, true),
    (201, 64, true),
    (700, 57, false),
    (1_100, 40, true),
    (1_500, 64, false),
    (1_501, 69, true),
    (2_047, 69, false),
    (2_048, 37, true),
];

fn play(instrument: &mut dyn foniq_instruments::Instrument, in_spans: bool) -> Vec<f32> {
    let frames = 48_000 / 2;
    let block = 512;
    let mut out = vec![0.0f32; frames * 2];
    for start in (0..frames).step_by(block) {
        let end = (start + block).min(frames);
        instrument.set_audio_context(foniq_core::audio_context::DeviceAudioContext {
            musical_sample: start as u64,
            continuous_sample: start as u64,
            sample_rate: 48_000,
            bpm: 174.0,
            playing: true,
        });
        if start == 1_024 {
            instrument.set_pitch_bend(1.5);
            let count = instrument.param_descriptors().len();
            for index in [0, 3, 7].into_iter().filter(|&index| index < count) {
                let value = instrument.get_param(index);
                instrument.set_param(index, value * 0.9);
            }
        }
        let mut frame = start;
        while frame < end {
            for &(at, pitch, on) in EVENTS.iter().filter(|event| event.0 == frame) {
                let _ = at;
                if on {
                    instrument.note_on(pitch, 100);
                } else {
                    instrument.note_off(pitch);
                }
            }
            let next = if in_spans {
                EVENTS
                    .iter()
                    .map(|event| event.0)
                    .filter(|&at| at > frame)
                    .min()
                    .unwrap_or(end)
                    .min(end)
            } else {
                frame + 1
            };
            instrument.render(&mut out[frame * 2..next * 2], 2);
            frame = next;
        }
    }
    out
}

#[test]
fn every_built_in_instrument_sounds_the_same_in_spans_as_frame_by_frame() {
    let arpeggiated = |mut instrument: Box<dyn foniq_instruments::Instrument>| {
        instrument.set_midi_effects(foniq_core::midi_effects::MidiEffects {
            arpeggiator: Some(Default::default()),
            ..Default::default()
        });
        instrument
    };
    let alone = every_instrument()
        .into_iter()
        .chain(every_instrument().into_iter().map(arpeggiated));
    let spans = every_instrument()
        .into_iter()
        .chain(every_instrument().into_iter().map(arpeggiated));
    for (mut alone, mut spans) in alone.zip(spans) {
        let kind = alone.instrument_kind();
        let by_frame = play(alone.as_mut(), false);
        let by_span = play(spans.as_mut(), true);
        assert!(
            by_frame.iter().any(|sample| sample.abs() > 1e-3),
            "{kind:?} is silent"
        );
        let worst = by_frame
            .iter()
            .zip(&by_span)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert_eq!(worst, 0.0, "{kind:?} differs");
    }
}

#[test]
fn a_playing_clip_renders_its_instrument_in_spans_with_each_note_on_its_frame() {
    let renders = Arc::new(AtomicUsize::new(0));
    let notes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut track = EngineTrack::new(TrackId::new());
    track.instrument = Some(Box::new(Spans {
        renders: Arc::clone(&renders),
        notes: Arc::clone(&notes),
        rendered: 0,
    }));
    let note = |pitch: u8, start_beat: f64| foniq_core::midi::MidiNote {
        pitch,
        velocity: 100,
        start_beat,
        duration_beats: 0.5,
        play: Default::default(),
    };
    track
        .playback_source
        .push_note_clip(crate::mixer::EngineNoteClip::new(
            foniq_core::id::ClipId::new(),
            0.0,
            4.0,
            vec![note(60, 0.37), note(64, 1.0)],
            0.0,
            false,
            0.0,
            4.0,
            foniq_core::perform::GrooveGrid::Off,
        ));
    // 100 samples per beat, blocks of 64.
    let tempo = foniq_core::time::TempoMap::new(60.0, 100);
    for pos in (0..256).step_by(64) {
        track.render_instrument(crate::mixer::InstrumentRenderContext {
            pos,
            frames: 64,
            positions: 64,
            channels: 1,
            tempo_map: &tempo,
            project_swing: foniq_core::perform::SwingAmount::STRAIGHT,
            loop_pass: 0,
        });
    }
    assert_eq!(
        *notes.lock().unwrap(),
        vec![
            (37, 60, true),
            (87, 60, false),
            (100, 64, true),
            (150, 64, false)
        ]
    );
    // Four blocks, cut once by each of the four notes: not 256 calls.
    assert_eq!(renders.load(Ordering::Relaxed), 8);
}
