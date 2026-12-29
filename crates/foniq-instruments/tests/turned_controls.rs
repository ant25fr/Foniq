//! A control turned under a held note must not step the signal.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::midi::InstrumentKind;
use foniq_instruments::{create_instrument, Instrument};

const RATE: f32 = 48_000.0;

fn instrument(kind: InstrumentKind) -> Box<dyn Instrument> {
    let mut instrument = create_instrument(kind, RATE);
    if kind == InstrumentKind::Sampler {
        let tone: Vec<f32> = (0..96_000)
            .map(|i| (i as f32 * std::f32::consts::TAU * 220.0 / RATE).sin() * 0.5)
            .collect();
        let audio = DecodedAudio {
            channels: vec![tone],
            sample_rate: 48_000,
        };
        let _ = instrument.load_sample(Arc::new(audio), "tone".into());
    }
    instrument
}

fn play(instrument: &mut dyn Instrument, frames: usize) -> Vec<f32> {
    let mut buffer = vec![0.0; frames * 2];
    instrument.render(&mut buffer, 2);
    buffer.into_iter().step_by(2).collect()
}

fn steepest(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn a_turned_control_does_not_step_a_held_note() {
    use InstrumentKind::{FmSynth, GranularSynth, HybridSynth, Sampler, WavetableSynth};
    // Each control from one value to the other, under a held note.
    let turns: &[(InstrumentKind, &str, f32, f32)] = &[
        (Sampler, "Sustain", 0.0, 1.0),
        (Sampler, "Start", 0.0, 1.0),
        (Sampler, "End", 1.0, 0.0),
        (Sampler, "Stretch", 1.0, 0.0),
        (Sampler, "Freeze", 0.0, 1.0),
        (Sampler, "Filter Type", 4.0, 0.0),
        (FmSynth, "Op A Sustain", 1.0, 0.0),
        (WavetableSynth, "Sustain", 1.0, 0.0),
        (HybridSynth, "Sustain", 1.0, 0.0),
        (HybridSynth, "Resonance", 0.0, 1.0),
        (HybridSynth, "Character", 1.0, 0.0),
        (FmSynth, "Op A Feedback", 0.0, 1.0),
        (GranularSynth, "Sustain", 1.0, 0.0),
    ];
    let mut failures = Vec::new();
    for &(kind, name, from, to) in turns {
        let mut synth = instrument(kind);
        let index = synth
            .param_descriptors()
            .iter()
            .position(|d| d.name == name)
            .unwrap_or_else(|| panic!("{kind:?} has no {name}"));
        synth.set_param(index, from);
        synth.note_on(45, 100);
        let before = play(synth.as_mut(), 20_000);
        synth.set_param(index, to);
        let mut turning = vec![before[before.len() - 1]];
        turning.extend(play(synth.as_mut(), 10_000));
        let settled = steepest(&turning[turning.len() - 2_000..])
            .max(steepest(&before[before.len() - 2_000..]));
        let turned = steepest(&turning[..1_024]);
        if turned > (settled * 2.0).max(0.04) {
            failures.push(format!("{kind:?} {name}: {turned} against {settled}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
