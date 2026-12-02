//! No built-in instrument touches the heap in anything the audio thread
//! calls: notes, edits, MIDI effects, rendering, sample loads and resets.

#[path = "../../foniq-dsp/tests/support/counting_allocator.rs"]
mod counting_allocator;

use std::sync::Arc;

use counting_allocator::heap_calls;
use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::midi::InstrumentKind;
use foniq_core::midi_effects::{ArpPattern, ArpRate, Arpeggiator, MidiEffects};
use foniq_core::scale::{ChordKind, Scale, ScaleKind};
use foniq_core::track::{DrumPadState, DRUM_RACK_BASE_NOTE, DRUM_RACK_PAD_COUNT};
use foniq_instruments::{create_instrument, Instrument, InstrumentMediaOwners};

const BLOCKS: [usize; 4] = [1, 64, 517, 4_096];

/// Collects the steps that touched the heap.
struct Report {
    name: String,
    failures: Vec<String>,
}

impl Report {
    fn check(&mut self, what: &str, calls: usize) {
        if calls > 0 {
            self.failures
                .push(format!("{}: {what} made {calls} heap calls", self.name));
        }
    }
}

fn render(instrument: &mut dyn Instrument, buffer: &mut [f32]) -> usize {
    let mut calls = 0;
    for frames in BLOCKS {
        for channels in [2, 1] {
            let samples = &mut buffer[..frames * channels];
            samples.fill(0.0);
            calls += heap_calls(|| {
                instrument.render(samples, channels);
                let _ = instrument.note_output();
                let _ = instrument.take_processing_error();
                let _ = instrument.latency_samples();
            });
        }
    }
    calls
}

/// Plays far more notes than any instrument has voices, then lets some go.
fn play(instrument: &mut dyn Instrument) -> usize {
    heap_calls(|| {
        for pitch in 0..=127u8 {
            instrument.note_on(pitch, 1 + pitch % 127);
        }
        for pitch in (0..=127u8).step_by(2) {
            instrument.note_off(pitch);
        }
        for (frame, pitch) in (30..90u8).enumerate() {
            instrument.note_on_at(pitch, 100, frame as u32);
            instrument.note_off_at(pitch, frame as u32 + 40);
        }
        instrument.set_pitch_bend(1.5);
        instrument.set_pitch_bend(-48.0);
        instrument.set_pitch_bend(0.0);
    })
}

fn midi_effects() -> [MidiEffects; 3] {
    let arpeggiated = MidiEffects {
        chord: ChordKind::ALL[ChordKind::ALL.len() - 1],
        scale: Some(Scale {
            root: 2,
            kind: ScaleKind::ALL[0],
        }),
        follow_key: false,
        arpeggiator: Some(Arpeggiator {
            rate: ArpRate::ALL[0],
            pattern: ArpPattern::ALL[ArpPattern::ALL.len() - 1],
            octaves: 4,
            gate: 100,
        }),
        velocity: foniq_core::midi_effects::VelocityShape {
            drive: 40,
            low: 20,
            high: 120,
            random: 10,
        },
        humanize: foniq_core::midi_effects::Humanize {
            timing_ms: 30,
            velocity: 10,
        },
    };
    let faster = MidiEffects {
        arpeggiator: Some(Arpeggiator {
            rate: ArpRate::ALL[ArpRate::ALL.len() - 1],
            ..Default::default()
        }),
        ..arpeggiated
    };
    [arpeggiated, faster, MidiEffects::default()]
}

fn sample() -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels: vec![(0..8_000).map(|i| (i as f32 * 0.05).sin()).collect(); 2],
        sample_rate: 44_100,
    })
}

/// Everything the engine may ask of an instrument. The media a call hands
/// back is kept, as the engine sends it to the interface to be freed.
fn exercise(instrument: &mut dyn Instrument, name: String) -> Vec<String> {
    let mut report = Report {
        name,
        failures: Vec::new(),
    };
    let mut buffer = vec![0.0; 4_096 * 2];
    let mut returned: Vec<InstrumentMediaOwners> = Vec::with_capacity(1_024);

    report.check("an idle render", render(instrument, &mut buffer));
    report.check("the first notes", play(instrument));
    report.check("rendering them", render(instrument, &mut buffer));

    // Loads and pad edits, with everything they take built beforehand.
    for round in 0..2 {
        let audio = sample();
        let label = format!("sample {round}");
        let calls = heap_calls(|| returned.push(instrument.load_sample(audio, label)));
        report.check("loading a sample", calls);
        for pad in [0, 1, DRUM_RACK_PAD_COUNT - 1, DRUM_RACK_PAD_COUNT] {
            let audio = sample();
            let label = format!("pad {pad}");
            let state = DrumPadState {
                name: Some(format!("name {pad}")),
                choke_group: Some(1),
                ..Default::default()
            }
            .into();
            let calls = heap_calls(|| {
                returned.push(instrument.load_drum_pad_sample(pad, audio, label));
                returned.push(instrument.set_drum_pad_state(pad, state));
                for index in 0..64 {
                    instrument.set_drum_pad_param(pad, index, 0.5);
                }
            });
            report.check("loading and editing a drum pad", calls);
        }
        report.check("notes on loaded samples", play(instrument));
        let drums = heap_calls(|| {
            instrument.note_on(DRUM_RACK_BASE_NOTE, 127);
            instrument.note_on(DRUM_RACK_BASE_NOTE + 1, 127);
        });
        report.check("hitting pads", drums);
        report.check("rendering samples", render(instrument, &mut buffer));
    }
    let cleared = heap_calls(|| returned.push(instrument.clear_drum_pad(0)));
    report.check("clearing a pad", cleared);

    let descriptors = instrument.param_descriptors();
    for (index, descriptor) in descriptors.iter().enumerate() {
        let middle = (descriptor.min + descriptor.max) / 2.0;
        for value in [descriptor.max, descriptor.min, middle, descriptor.default] {
            let edited = heap_calls(|| {
                instrument.set_param(index, value);
            });
            report.check(&format!("setting {} to {value}", descriptor.name), edited);
            report.check("notes after an edit", play(instrument));
            report.check(
                &format!("rendering with {} at {value}", descriptor.name),
                render(instrument, &mut buffer),
            );
        }
    }

    for effects in midi_effects() {
        let set = heap_calls(|| instrument.set_midi_effects(effects));
        report.check("setting MIDI effects", set);
        report.check("notes through MIDI effects", play(instrument));
        for _ in 0..8 {
            report.check(
                "rendering through MIDI effects",
                render(instrument, &mut buffer),
            );
        }
    }

    report.check("reset", heap_calls(|| instrument.reset()));
    report.check("rendering after a reset", render(instrument, &mut buffer));
    report.check("stopping", heap_calls(|| instrument.stop_processing()));
    report.failures
}

#[test]
fn no_instrument_touches_the_heap_while_playing() {
    let mut failures = Vec::new();
    for &kind in InstrumentKind::all() {
        for sample_rate in [44_100.0, 96_000.0] {
            let mut instrument = create_instrument(kind, sample_rate);
            let name = format!("{} at {sample_rate} Hz", kind.name());
            failures.extend(exercise(instrument.as_mut(), name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
