#![allow(clippy::expect_used)]
//! Generate the melodic Drum and Bass demo shipped in `assets/`: an original
//! piece, a lead hook over layered basses, played by the built-in instruments
//! only. Run: cargo run -p foniq-ui --example make_anthem_demo

mod demo_kit;

use demo_kit::*;
use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo};
use foniq_core::modulation::{ModDivision, ModShape};
use foniq_core::scale::{Scale, ScaleKind};
use foniq_core::track::{InstrumentStateInfo, TrackInfo};
use foniq_instruments::analog_drums::param as drum;
use foniq_instruments::fm_params::param as fm;
use foniq_instruments::synth_params::{self, param as synth};
use foniq_instruments::wavetable_params::param as wave;
use foniq_instruments::wavetables::table;
use foniq_project::{Project, TimelineAutomationInfo, TimelineInfo};

const BPM: f64 = 174.0;

// The form, in bars.
const INTRO: u32 = 0;
const BUILD: u32 = 16;
const DROP_1: u32 = 24;
const BREAK: u32 = 56;
const REBUILD: u32 = 72;
const DROP_2: u32 = 80;
const OUTRO: u32 = 112;
const END: u32 = 128;

type Bar = fn(u32) -> Vec<MidiNote>;

/// The eight-bar progression in F# minor, two bars a chord: i, VI, III, VII.
/// Each is the sub's root and the notes held above it.
const CHORDS: [(u8, [u8; 4]); 4] = [
    (30, [54, 61, 66, 69]),
    (26, [50, 57, 66, 69]),
    (33, [57, 61, 64, 69]),
    (28, [52, 59, 64, 68]),
];

fn chord(bar: u32) -> (u8, [u8; 4]) {
    CHORDS[(bar / 2 % 4) as usize]
}

/// The hook, `(pitch, start, length)` for each of its eight bars.
fn hook_line(bar: u32) -> &'static [(u8, f64, f64)] {
    match bar % 8 {
        0 => &[
            (78, 0.0, 0.75),
            (81, 0.75, 0.75),
            (85, 1.5, 1.0),
            (83, 2.5, 0.5),
            (81, 3.0, 1.0),
        ],
        1 => &[(78, 0.0, 1.5), (76, 1.5, 0.5), (73, 2.0, 1.75)],
        2 => &[
            (74, 0.0, 0.75),
            (78, 0.75, 0.75),
            (81, 1.5, 1.0),
            (86, 2.5, 1.5),
        ],
        3 => &[(85, 0.0, 1.0), (81, 1.0, 1.0), (78, 2.0, 1.75)],
        4 => &[
            (76, 0.0, 0.75),
            (81, 0.75, 0.75),
            (85, 1.5, 1.0),
            (88, 2.5, 1.0),
            (85, 3.5, 0.5),
        ],
        5 => &[(83, 0.0, 1.5), (81, 1.5, 0.5), (76, 2.0, 1.75)],
        6 => &[
            (80, 0.0, 0.75),
            (83, 0.75, 0.75),
            (88, 1.5, 1.0),
            (86, 2.5, 0.5),
            (83, 3.0, 1.0),
        ],
        _ => &[
            (85, 0.0, 1.0),
            (83, 1.0, 0.5),
            (80, 1.5, 0.5),
            (81, 2.0, 0.5),
            (80, 2.5, 1.4),
        ],
    }
}

fn lead(bar: u32) -> Vec<MidiNote> {
    hook_line(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch, 112, start, length * 0.96))
        .collect()
}

/// The hook an octave lower and softer, as a piano would first sound it.
fn keys(bar: u32) -> Vec<MidiNote> {
    hook_line(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch - 12, 84, start, length))
        .collect()
}

/// Sixteenths running up and down the chord, as an 80s sequencer would.
fn arp(bar: u32) -> Vec<MidiNote> {
    let [a, b, c, d] = chord(bar).1;
    let line = [a, b, c, d, a + 12, d, c, b];
    (0..16)
        .map(|step| {
            let velocity = if step % 4 == 0 { 96 } else { 66 };
            note(
                line[step % line.len()] + 12,
                velocity,
                step as f64 * 0.25,
                0.2,
            )
        })
        .collect()
}

fn strings(bar: u32) -> Vec<MidiNote> {
    if !bar.is_multiple_of(2) {
        return Vec::new();
    }
    chord(bar)
        .1
        .iter()
        .map(|&pitch| note(pitch, 86, 0.0, 2.0 * BAR - 0.1))
        .collect()
}

/// The bass phrase over two bars, as `(above the root, start, length)`.
fn phrase_a(bar: u32) -> &'static [(u8, f64, f64)] {
    if bar.is_multiple_of(2) {
        &[
            (0, 0.0, 0.6),
            (0, 0.75, 0.2),
            (0, 1.5, 0.75),
            (12, 2.5, 0.2),
            (0, 2.75, 1.2),
        ]
    } else {
        &[
            (0, 0.0, 0.9),
            (0, 1.25, 0.2),
            (0, 1.5, 0.2),
            (12, 2.0, 0.45),
            (0, 2.75, 0.2),
            (0, 3.0, 0.2),
            (7, 3.5, 0.45),
        ]
    }
}

/// The second drop's phrase pushes harder.
fn phrase_b(bar: u32) -> &'static [(u8, f64, f64)] {
    if bar.is_multiple_of(2) {
        &[
            (0, 0.0, 0.2),
            (0, 0.25, 0.2),
            (12, 0.75, 0.2),
            (0, 1.25, 0.45),
            (0, 2.0, 0.2),
            (0, 2.25, 0.2),
            (7, 2.75, 0.2),
            (0, 3.25, 0.7),
        ]
    } else {
        &[
            (0, 0.0, 0.7),
            (12, 1.0, 0.2),
            (0, 1.5, 0.45),
            (0, 2.5, 0.2),
            (12, 2.75, 0.2),
            (7, 3.25, 0.2),
            (12, 3.5, 0.45),
        ]
    }
}

fn bass(
    phrase: &[(u8, f64, f64)],
    root: u8,
    keep: impl Fn(f64) -> bool,
    length: f64,
) -> Vec<MidiNote> {
    phrase
        .iter()
        .filter(|&&(_, start, _)| keep(start))
        .map(|&(above, start, held)| note(root + above, 118, start, held * length))
        .collect()
}

/// The sub keeps between 55 and 92 Hz, where it is both felt and heard.
fn sub_root(bar: u32) -> u8 {
    let root = chord(bar).0;
    if root < 31 {
        root + 12
    } else {
        root
    }
}

fn sub_a(bar: u32) -> Vec<MidiNote> {
    // The fifths and octaves of the phrase stay with the basses above.
    let mut notes = bass(phrase_a(bar), sub_root(bar), |_| true, 1.0);
    notes.iter_mut().for_each(|note| note.pitch = sub_root(bar));
    notes
}

fn sub_b(bar: u32) -> Vec<MidiNote> {
    let mut notes = bass(phrase_b(bar), sub_root(bar), |_| true, 1.0);
    notes.iter_mut().for_each(|note| note.pitch = sub_root(bar));
    notes
}

/// The bouncing hits open each bar.
fn bounce_a(bar: u32) -> Vec<MidiNote> {
    bass(phrase_a(bar), chord(bar).0 + 12, |start| start < 2.0, 0.7)
}

fn bounce_b(bar: u32) -> Vec<MidiNote> {
    bass(phrase_b(bar), chord(bar).0 + 12, |start| start < 2.0, 0.7)
}

/// And the talking bass answers in its second half.
fn talk_a(bar: u32) -> Vec<MidiNote> {
    bass(phrase_a(bar), chord(bar).0 + 12, |start| start >= 2.0, 0.95)
}

fn talk_b(bar: u32) -> Vec<MidiNote> {
    bass(phrase_b(bar), chord(bar).0 + 12, |start| start >= 2.0, 0.95)
}

/// A wide held root under it all.
fn reese(bar: u32) -> Vec<MidiNote> {
    vec![note(chord(bar).0 + 12, 100, 0.0, BAR - 0.05)]
}

fn two_step(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(KICK, 127, 0.0, 0.25),
        note(SNARE, 127, 1.0, 0.25),
        note(KICK, 120, 2.5, 0.2),
        note(SNARE, 127, 3.0, 0.25),
    ];
    match bar % 8 {
        3 => notes.push(note(KICK, 100, 2.25, 0.15)),
        7 => notes.extend([
            note(KICK, 108, 1.75, 0.15),
            note(SNARE, 80, 3.5, 0.1),
            note(SNARE, 108, 3.75, 0.1),
        ]),
        _ => {}
    }
    notes
}

fn hats(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .map(|step| {
            let velocity = match step % 4 {
                2 => 104,
                0 => 70,
                _ => 36,
            };
            note(HAT, velocity, f64::from(step) * 0.25, 0.1)
        })
        .collect();
    if bar % 4 == 1 {
        notes.retain(|note| note.start_beat != 3.5);
        notes.push(note(OPEN_HAT, 84, 3.5, 0.4));
    }
    notes
}

fn claps(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(CLAP, 100, 1.0, 0.2),
        note(CLAP, 106, 3.0, 0.2),
        note(SNARE, 34, 0.75, 0.08),
        note(SNARE, 42, 2.25, 0.08),
    ];
    if bar % 2 == 1 {
        notes.push(note(SNARE, 46, 3.75, 0.08));
    }
    notes
}

fn ride(_bar: u32) -> Vec<MidiNote> {
    (0..4)
        .map(|beat| note(CYMBAL, 62, f64::from(beat) + 0.5, 0.3))
        .collect()
}

/// A snare roll doubling over eight bars, the last two beats left open.
fn roll(bar: u32) -> Vec<MidiNote> {
    let step = match bar % 8 {
        0..=3 => 1.0,
        4 | 5 => 0.5,
        6 => 0.25,
        _ => 0.125,
    };
    let end = if bar % 8 == 7 { 2.0 } else { BAR };
    (0..(end / step) as u32)
        .map(|hit| {
            let velocity = (50 + bar % 8 * 10 + hit / 2).min(127) as u8;
            note(SNARE, velocity, f64::from(hit) * step, step * 0.5)
        })
        .collect()
}

fn rise(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(8) {
        vec![note(66, 108, 0.0, 8.0 * BAR - 2.0)]
    } else {
        Vec::new()
    }
}

fn impact(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(8) {
        vec![note(CYMBAL, 120, 0.0, 4.0), note(KICK, 127, 0.0, 1.0)]
    } else {
        Vec::new()
    }
}

fn wavetable(name: &str, color: u8, gain: f32, edits: &[(usize, f32)]) -> TrackInfo {
    let mut track = midi_track(name, InstrumentKind::WavetableSynth, color, gain);
    track.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(InstrumentKind::WavetableSynth, edits),
    });
    track
}

fn frequency_modulated(name: &str, color: u8, gain: f32, edits: &[(usize, f32)]) -> TrackInfo {
    let mut track = midi_track(name, InstrumentKind::FmSynth, color, gain);
    track.native_instrument = Some(InstrumentStateInfo::FmSynth {
        params: instrument_values(InstrumentKind::FmSynth, edits),
    });
    track
}

fn subtractive(name: &str, color: u8, gain: f32, edits: &[(usize, f32)]) -> TrackInfo {
    let mut track = midi_track(name, InstrumentKind::SubtractiveSynth, color, gain);
    track.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: values(synth_params::SYNTH_PARAMS, edits),
    });
    track
}

fn demo() -> Project {
    let mut hall = channel("Hall", 5, 0.75);
    hall.effects.push(effect(
        EffectType::Reverb,
        &[
            (0, 0.82),
            (1, 0.45),
            (2, 1.0),
            (3, 28.0),
            (7, 300.0),
            (8, 8500.0),
        ],
    ));
    let mut echo = channel("Echo", 6, 0.65);
    echo.effects.push(effect(
        EffectType::Echo,
        &[(3, 0.46), (4, 1.0), (15, 450.0), (16, 5200.0)],
    ));

    let mut drums = channel("Drums", 0, 0.95);
    drums.is_group = true;
    drums.effects = vec![
        effect(
            EffectType::Compressor,
            &[(0, -16.0), (1, 3.0), (2, 22.0), (3, 60.0), (4, 3.0)],
        ),
        effect(EffectType::Saturator, &[(0, 4.0), (2, -2.5), (11, 0.0)]),
    ];
    // The bass layers meet here, where they are held together.
    let mut basses = channel("Bass", 3, 1.3);
    basses.is_group = true;

    let mut kick_snare = drum_machine(
        "Kick & Snare",
        0,
        1.0,
        &[
            (drum::TUNE, 1.0),
            (drum::KICK_DECAY, 0.32),
            (drum::KICK_SWEEP, 0.75),
            (drum::SNARE_DECAY, 0.23),
            (drum::SNARE_SNAP, 0.76),
            (drum::DRIVE, 0.55),
            (drum::VOLUME_DB, -3.0),
        ],
    );
    kick_snare.effects = vec![effect(
        EffectType::Eq,
        &[
            (0, 4.0),
            (1, 55.0),
            (3, -3.5),
            (4, 380.0),
            (6, 4.5),
            (7, 3600.0),
        ],
    )];
    let mut hat_track = drum_machine(
        "Hats",
        1,
        1.1,
        &[
            (drum::TUNE, 4.0),
            (drum::HAT_DECAY, 0.05),
            (drum::VOLUME_DB, 1.0),
        ],
    );
    hat_track.pan = 0.57;
    hat_track.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 900.0), (9, 3.0)])];
    let mut clap_track = drum_machine(
        "Claps",
        7,
        0.75,
        &[
            (drum::TUNE, 5.0),
            (drum::SNARE_DECAY, 0.1),
            (drum::SNARE_SNAP, 0.9),
        ],
    );
    clap_track.pan = 0.43;
    clap_track.sends = vec![(hall.id, 0.18)];
    let mut ride_track = drum_machine(
        "Ride",
        8,
        0.35,
        &[(drum::CYMBAL_DECAY, 0.5), (drum::VOLUME_DB, -4.0)],
    );
    ride_track.pan = 0.62;
    let mut crash = drum_machine(
        "Impact",
        8,
        0.45,
        &[
            (drum::TUNE, -4.0),
            (drum::KICK_DECAY, 1.0),
            (drum::CYMBAL_DECAY, 2.8),
            (drum::VOLUME_DB, -5.0),
        ],
    );
    crash.sends = vec![(hall.id, 0.4)];
    for track in [
        &mut kick_snare,
        &mut hat_track,
        &mut clap_track,
        &mut ride_track,
    ] {
        track.output = Some(drums.id);
    }

    let mut sub = subtractive(
        "Sub",
        2,
        1.45,
        &[
            (synth::WAVEFORM, 0.0),
            (synth::ATTACK, 0.003),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 0.03),
            (synth::CUTOFF, 360.0),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 22.0),
            (synth::VOLUME, 0.85),
        ],
    );
    sub.effects = vec![
        effect(EffectType::Saturator, &[(0, 5.0), (2, -2.5), (11, 0.0)]),
        ducked_by(&kick_snare, 0.78, 85.0),
    ];

    let mut bounce = frequency_modulated(
        "Bounce Bass",
        3,
        1.0,
        &[
            (0, 1.0),
            (3, 0.4),
            (7, 0.65),
            (8, 0.08),
            (9, 2.0),
            (11, -6.0),
            (15, 0.18),
            (16, 0.3),
            (18, 3.0),
            (20, -12.0),
            (fm::BRIGHTNESS, 0.7),
            (44, 1.0),
            (45, -9.0),
        ],
    );
    bounce.effects = vec![
        effect(EffectType::Drive, &[(0, 0.6), (1, 0.55), (2, 0.8)]),
        effect(
            EffectType::Eq,
            &[(17, 1.0), (18, 120.0), (6, 2.5), (7, 1400.0)],
        ),
        ducked_by(&kick_snare, 0.65, 100.0),
    ];

    let mut talk = wavetable(
        "Talking Bass",
        4,
        0.8,
        &[
            (wave::OSC_A, table::FORMANT as f32),
            (1, 0.3),
            (3, 22.0),
            (4, 3.0),
            (5, 0.9),
            (7, table::BASIC_SHAPES as f32),
            (8, 0.9),
            (10, 18.0),
            (11, 2.0),
            (12, 0.8),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 1100.0),
            (wave::RESONANCE, 0.6),
            (wave::DRIVE, 0.75),
            (wave::ATTACK, 0.003),
            (wave::SUSTAIN, 1.0),
            (wave::RELEASE, 0.03),
            (wave::VOICES, 1.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    talk.modulators = vec![
        lfo(
            ModShape::Sine,
            ModDivision::Eighth,
            &[(wave::CUTOFF, 0.16), (1, 0.35)],
        ),
        lfo(ModShape::Triangle, ModDivision::OneBar, &[(8, 0.3)]),
    ];
    talk.effects = vec![
        effect(EffectType::Drive, &[(0, 0.7), (1, 0.5), (2, 0.75)]),
        effect(EffectType::Eq, &[(17, 1.0), (18, 140.0)]),
        effect(EffectType::StereoWidener, &[(0, 1.35), (1, 200.0)]),
        ducked_by(&kick_snare, 0.7, 110.0),
    ];

    let mut wide = wavetable(
        "Reese",
        9,
        1.05,
        &[
            (wave::OSC_A, table::BASIC_SHAPES as f32),
            (1, 0.66),
            (3, 28.0),
            (4, 5.0),
            (5, 0.85),
            (7, table::BASIC_SHAPES as f32),
            (8, 0.66),
            (10, 38.0),
            (11, 3.0),
            (12, 0.75),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 850.0),
            (wave::RESONANCE, 0.3),
            (wave::DRIVE, 0.55),
            (wave::ATTACK, 0.008),
            (wave::SUSTAIN, 1.0),
            (wave::RELEASE, 0.08),
            (wave::VOICES, 1.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    wide.modulators = vec![lfo(
        ModShape::Triangle,
        ModDivision::FourBars,
        &[(wave::CUTOFF, 0.08)],
    )];
    wide.effects = vec![
        effect(EffectType::Saturator, &[(0, 8.0), (2, -5.0), (11, 0.0)]),
        effect(EffectType::Eq, &[(17, 1.0), (18, 115.0)]),
        effect(EffectType::StereoWidener, &[(0, 1.6), (1, 180.0)]),
        ducked_by(&kick_snare, 0.85, 130.0),
    ];
    for track in [&mut sub, &mut bounce, &mut talk, &mut wide] {
        track.output = Some(basses.id);
    }

    let mut hook = wavetable(
        "Lead",
        6,
        1.1,
        &[
            (wave::OSC_A, table::BASIC_SHAPES as f32),
            (1, 0.66),
            (3, 18.0),
            (4, 7.0),
            (5, 0.85),
            (7, table::BASIC_SHAPES as f32),
            (8, 0.66),
            (10, 12.0),
            (11, 3.0),
            (12, 0.45),
            (13, 1.0),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 5200.0),
            (wave::RESONANCE, 0.2),
            (wave::ATTACK, 0.012),
            (wave::DECAY, 0.4),
            (wave::SUSTAIN, 0.8),
            (wave::RELEASE, 0.22),
            (wave::VOICES, 4.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    hook.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 260.0), (9, 2.0)]),
        ducked_by(&kick_snare, 0.45, 120.0),
    ];
    hook.sends = vec![(hall.id, 0.32), (echo.id, 0.26)];

    let mut piano = frequency_modulated(
        "Keys",
        10,
        1.1,
        &[
            (6, 0.12),
            (7, 0.0),
            (8, 0.6),
            (9, 1.0),
            (11, -14.0),
            (15, 0.5),
            (16, 0.2),
            (fm::BRIGHTNESS, 0.4),
            (45, -6.0),
        ],
    );
    piano.sends = vec![(hall.id, 0.45), (echo.id, 0.2)];

    let mut sequence = subtractive(
        "Arp",
        11,
        0.24,
        &[
            (synth::WAVEFORM, 2.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 0.16),
            (synth::SUSTAIN, 0.15),
            (synth::RELEASE, 0.08),
            (synth::CUTOFF, 1400.0),
            (synth::RESONANCE, 2.5),
            (synth::VOLUME, 0.5),
            (synth::WAVEFORM_2, 3.0),
            (synth::DETUNE_2, 0.1),
            (synth::LEVEL_2, 0.7),
            (synth::FILTER_ENV, 2.5),
            (synth::FILTER_DECAY, 0.14),
        ],
    );
    sequence.pan = 0.44;
    sequence.sends = vec![(echo.id, 0.35), (hall.id, 0.2)];

    let mut pad = wavetable(
        "Strings",
        5,
        0.55,
        &[
            (wave::OSC_A, table::BASIC_SHAPES as f32),
            (1, 0.66),
            (3, 14.0),
            (4, 5.0),
            (7, table::HARMONIC as f32),
            (8, 0.35),
            (10, 10.0),
            (11, 2.0),
            (12, 0.5),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 2200.0),
            (wave::ATTACK, 0.9),
            (wave::SUSTAIN, 0.9),
            (wave::RELEASE, 1.8),
            (wave::VOICES, 5.0),
            (wave::OUTPUT_DB, -12.0),
        ],
    );
    pad.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 220.0)]),
        ducked_by(&kick_snare, 0.55, 150.0),
    ];
    pad.sends = vec![(hall.id, 0.55)];

    let mut riser = subtractive(
        "Riser",
        11,
        0.45,
        &[
            (synth::WAVEFORM, 1.0),
            (synth::ATTACK, 2.0),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 0.02),
            (synth::CUTOFF, 2400.0),
            (synth::RESONANCE, 4.0),
            (synth::VOLUME, 0.35),
            (synth::NOISE, 1.0),
            (synth::FILTER_TYPE, 3.0),
        ],
    );
    riser.sends = vec![(hall.id, 0.35)];

    let parts: &[(&TrackInfo, &str, u32, u32, Bar)] = &[
        (&pad, "Strings", INTRO, DROP_1, strings),
        (&piano, "Theme", INTRO, BUILD, keys),
        (&sequence, "Sequence", INTRO + 8, DROP_1, arp),
        (&hook, "Hook", BUILD, DROP_1, lead),
        (&kick_snare, "Roll", BUILD, DROP_1, roll),
        (&riser, "Rise", BUILD, DROP_1, rise),
        (&kick_snare, "Two Step", DROP_1, BREAK, two_step),
        (&hat_track, "Hats", DROP_1, BREAK, hats),
        (&clap_track, "Claps", DROP_1 + 8, BREAK, claps),
        (&crash, "Impact", DROP_1, BREAK, impact),
        (&sub, "Sub", DROP_1, BREAK, sub_a),
        (&bounce, "Bounce", DROP_1, BREAK, bounce_a),
        (&talk, "Talk", DROP_1, BREAK, talk_a),
        (&wide, "Reese", DROP_1 + 8, BREAK, reese),
        (&hook, "Hook", DROP_1 + 16, BREAK, lead),
        (&pad, "Strings", BREAK, DROP_2, strings),
        (&piano, "Theme", BREAK, BREAK + 8, keys),
        (&hook, "Hook", BREAK + 8, DROP_2, lead),
        (&sequence, "Sequence", BREAK + 8, DROP_2, arp),
        (&crash, "Impact", BREAK, BREAK + 1, impact),
        (&kick_snare, "Roll", REBUILD, DROP_2, roll),
        (&riser, "Rise", REBUILD, DROP_2, rise),
        (&kick_snare, "Two Step", DROP_2, OUTRO, two_step),
        (&hat_track, "Hats", DROP_2, OUTRO + 8, hats),
        (&clap_track, "Claps", DROP_2, OUTRO, claps),
        (&ride_track, "Ride", DROP_2, OUTRO, ride),
        (&crash, "Impact", DROP_2, OUTRO + 1, impact),
        (&sub, "Sub", DROP_2, OUTRO, sub_b),
        (&bounce, "Bounce", DROP_2, OUTRO, bounce_b),
        (&talk, "Talk", DROP_2, OUTRO, talk_b),
        (&wide, "Reese", DROP_2, OUTRO, reese),
        (&hook, "Hook", DROP_2, OUTRO, lead),
        (&sequence, "Sequence", DROP_2 + 16, OUTRO, arp),
        (&pad, "Strings", DROP_2, END, strings),
        (&piano, "Theme", OUTRO, END, keys),
        (&sequence, "Sequence", OUTRO, OUTRO + 8, arp),
    ];
    let note_clips: Vec<NoteClipInfo> = parts
        .iter()
        .map(|&(track, name, from, to, bar)| clip(track, name, from, to, bar))
        .collect();

    // The strings and the sequence open towards each drop.
    // A cutoff lane runs linearly from 20 Hz to 20 kHz.
    let hz = |hz: f32| (hz - 20.0) / 19_980.0;
    let automation = vec![
        TimelineAutomationInfo {
            track_id: pad.id,
            lanes: vec![lane(
                AutomationTarget::InstrumentParam {
                    param_index: wave::CUTOFF,
                },
                &[
                    (INTRO, hz(700.0)),
                    (DROP_1, hz(5000.0)),
                    (BREAK, hz(1200.0)),
                    (DROP_2, hz(5500.0)),
                    (END, hz(500.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: sequence.id,
            lanes: vec![lane(
                AutomationTarget::InstrumentParam {
                    param_index: synth::CUTOFF,
                },
                &[
                    (INTRO + 8, hz(500.0)),
                    (DROP_1, hz(5200.0)),
                    (BREAK + 8, hz(900.0)),
                    (DROP_2, hz(6000.0)),
                    (END, hz(400.0)),
                ],
            )],
        },
    ];

    basses.effects = vec![
        effect(EffectType::MultibandDynamics, &[(7, 5.0)]),
        effect(EffectType::Saturator, &[(0, 4.0), (2, -2.5), (11, 0.0)]),
        // Weight under the whole group.
        effect(EffectType::Eq, &[(0, 4.0), (1, 90.0)]),
    ];

    let mut master = channel("Master", 0, 1.0);
    master.id = TrackId::MASTER;
    master.effects = vec![
        effect(
            EffectType::Compressor,
            &[
                (0, -13.0),
                (1, 2.2),
                (2, 28.0),
                (3, 100.0),
                (4, 1.0),
                (7, 1.0),
            ],
        ),
        effect(EffectType::Maximizer, &[(0, -9.5), (1, -1.0)]),
    ];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (BUILD, "Build"),
        (DROP_1, "Drop I"),
        (BREAK, "Breakdown"),
        (REBUILD, "Rebuild"),
        (DROP_2, "Drop II"),
        (OUTRO, "Outro"),
    ] {
        let id = cue_markers.add(beat(bar)).expect("room for a marker");
        cue_markers.rename(id, name);
    }

    Project {
        removed_channel_eqs: Default::default(),
        armed_midi_track: None,
        pitch_view: Vec::new(),
        demonstration: true,
        time_signatures: Default::default(),
        midi_mappings: Vec::new(),
        folded_devices: Vec::new(),
        cue_markers,
        key: Some(Scale {
            root: 6,
            kind: ScaleKind::Minor,
        }),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: "Northern Signal".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![
            kick_snare, hat_track, clap_track, ride_track, crash, sub, bounce, talk, wide, hook,
            piano, sequence, pad, riser,
        ],
        buses: vec![drums, basses, hall, echo],
        arrange: TimelineInfo {
            note_clips,
            automation,
            ..TimelineInfo::default()
        },
        sections: Vec::new(),
        perform_layout: Default::default(),
        view: None,
        launcher_clips: Vec::new(),
        launcher_tracks: Vec::new(),
        launcher_scenes: Vec::new(),
        track_heights: Vec::new(),
    }
}

fn main() {
    let path = std::path::Path::new("assets/demo-anthem.foniq");
    demo().save_to_file(path).expect("save demo project");
    println!("wrote {}", path.display());
}
