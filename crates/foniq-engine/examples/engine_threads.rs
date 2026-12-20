//! How the engine's render threads share the work: the live engine plays N
//! synth tracks (4-note chords, optionally an EQ, compressor, delay and reverb
//! per track), and each 512-frame block is timed as the audio callback runs it,
//! with 0, 1, 3 and 7 render threads beside the audio thread. The figure is the
//! share of the 10.7 ms block the callback needed (its worst block too): over
//! 100 % is a dropout. Run with
//! `cargo run --release -p foniq-engine --example engine_threads`.

use std::time::Instant;

use foniq_core::effect::EffectType;
use foniq_core::id::{EffectId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote};
use foniq_core::perform::GrooveGrid;
use foniq_core::routing::RoutingChannel;
use foniq_engine::commands::EngineCommand;
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};
use foniq_engine::mixer::EngineTrack;
use foniq_engine::playback_source::{EngineNoteClip, PreparedPlaybackSource};
use foniq_engine::routing::PreparedRouting;

const FRAMES: usize = 512;
const RATE: u32 = 48_000;
const BLOCKS: usize = 1_500; // about 16 s

fn block(engine: &mut AudioEngine, out: &mut [f32]) {
    engine.process_block(AudioProcessBlock::new(out, 2));
}

fn run(tracks: usize, effects: &[EffectType], threads: usize) -> (f64, f64) {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    engine.use_render_threads(threads);
    let mut out = vec![0.0f32; FRAMES * 2];
    let _ = commands.push(EngineCommand::SetSampleRate(RATE));
    block(&mut engine, &mut out[..0]);
    let mut ids: Vec<(TrackId, Vec<EffectId>)> = Vec::new();
    for index in 0..tracks {
        let id = TrackId::new();
        let mut effect_ids = Vec::new();
        let base = 48 + (index % 12) as u8;
        let notes = [0u8, 4, 7, 12]
            .iter()
            .map(|offset| MidiNote {
                pitch: base + offset,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 100_000.0,
                play: Default::default(),
            })
            .collect::<Vec<MidiNote>>();
        let source = PreparedPlaybackSource::new(
            Vec::new(),
            vec![EngineNoteClip::new(
                foniq_core::id::ClipId::new(),
                0.0,
                100_000.0,
                notes,
                0.0,
                false,
                0.0,
                100_000.0,
                GrooveGrid::Off,
            )],
            Vec::new(),
        );
        let mut track = EngineTrack::with_playback_source(id, source);
        track.instrument = Some(foniq_instruments::create_instrument(
            InstrumentKind::SubtractiveSynth,
            RATE as f32,
        ));
        if commands
            .push(EngineCommand::AddTrack(Box::new(track)))
            .is_err()
        {
            eprintln!("ring full");
        }
        for effect in effects {
            let effect_id = EffectId::new();
            effect_ids.push(effect_id);
            let _ = commands.push(EngineCommand::insert_built_in_effect(
                id, effect_id, *effect, RATE,
            ));
        }
        ids.push((id, effect_ids));
        // Let the callback take the commands so the ring never fills.
        block(&mut engine, &mut out[..0]);
        while events.pop().is_ok() {}
    }
    let channels: Vec<_> = ids
        .iter()
        .cloned()
        .chain([(TrackId::MASTER, Vec::new())])
        .map(|(id, effects)| RoutingChannel {
            id,
            is_bus: id.is_master(),
            sends: Vec::new(),
            effects: effects
                .into_iter()
                .map(|id| foniq_core::routing::RoutingEffect {
                    inactive_inputs: Vec::new(),
                    id,
                    inputs: Vec::new(),
                    assignments: Vec::new(),
                })
                .collect(),
            output: None,
            midi_from: None,
        })
        .collect();
    match PreparedRouting::prepare(&channels, FRAMES) {
        Ok(routing) => {
            let _ = commands.push(EngineCommand::SetRouting(routing));
        }
        Err(error) => eprintln!("routing: {error}"),
    }
    let _ = commands.push(EngineCommand::SetBpm(120.0));
    let _ = commands.push(EngineCommand::Play);
    for _ in 0..200 {
        block(&mut engine, &mut out);
        while events.pop().is_ok() {}
    }
    let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak < 1e-4 {
        eprintln!("warning: silent output ({tracks} tracks), the load is not real");
    }
    let mut times = Vec::with_capacity(BLOCKS);
    for _ in 0..BLOCKS {
        let start = Instant::now();
        block(&mut engine, &mut out);
        times.push(start.elapsed().as_secs_f64());
        while events.pop().is_ok() {}
    }
    let budget = FRAMES as f64 / RATE as f64;
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    let worst = times.iter().copied().fold(0.0, f64::max);
    (mean / budget * 100.0, worst / budget * 100.0)
}

fn main() {
    let chain = [
        EffectType::Eq,
        EffectType::Compressor,
        EffectType::Delay,
        EffectType::Reverb,
    ];
    println!("tracks | chain | render threads | mean block | worst block");
    for (label, effects) in [("none", &chain[..0]), ("4 fx", &chain[..])] {
        for tracks in [32usize, 64, 128] {
            for threads in [0usize, 1, 3, 7] {
                let (mean, worst) = run(tracks, effects, threads);
                println!(
                    "{tracks:>6} | {label:<5} | {threads:>14} | {mean:>8.1} % | {worst:>8.1} %"
                );
            }
        }
    }
}
