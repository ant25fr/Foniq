#![allow(clippy::expect_used)]
//! Generate the second melodic Drum and Bass demo shipped in `assets/`: an
//! original piece in C minor, a sung lead line over rolling basses, played by
//! the built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_meridian_demo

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
use foniq_instruments::fm_params::{op, param as fm};
use foniq_instruments::synth_params::{self, param as synth};
use foniq_instruments::wavetable_params::param as wave;
use foniq_instruments::wavetables::table;
use foniq_project::{Project, TimelineAutomationInfo, TimelineInfo};

const BPM: f64 = 172.0;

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

/// The eight-bar progression in C minor, two bars a chord: i, VI, iv, v.
/// Each is the bass root and the notes held above it.
const CHORDS: [(u8, [u8; 4]); 4] = [
    (24, [55, 60, 63, 67]),
    (32, [56, 60, 63, 67]),
    (29, [53, 60, 65, 68]),
    (31, [55, 58, 62, 65]),
];

fn chord(bar: u32) -> (u8, [u8; 4]) {
    CHORDS[(bar / 2 % 4) as usize]
}

/// The melody, `(pitch, start, length)` for each of its eight bars: a phrase
/// that climbs over each chord and falls back, left open on the dominant.
fn melody(bar: u32) -> &'static [(u8, f64, f64)] {
    match bar % 8 {
        0 => &[
            (75, 0.0, 0.5),
            (79, 0.5, 0.5),
            (84, 1.0, 1.25),
            (82, 2.5, 0.5),
            (79, 3.0, 1.0),
        ],
        1 => &[(80, 0.0, 0.75), (79, 0.75, 0.75), (75, 1.5, 2.25)],
        2 => &[
            (72, 0.0, 0.5),
            (75, 0.5, 0.5),
            (79, 1.0, 1.25),
            (80, 2.5, 0.5),
            (84, 3.0, 1.0),
        ],
        3 => &[(82, 0.0, 0.75), (80, 0.75, 0.75), (79, 1.5, 2.25)],
        4 => &[
            (77, 0.0, 0.5),
            (80, 0.5, 0.5),
            (84, 1.0, 1.25),
            (87, 2.5, 0.5),
            (86, 3.0, 1.0),
        ],
        5 => &[(84, 0.0, 0.75), (80, 0.75, 0.75), (77, 1.5, 2.25)],
        6 => &[
            (79, 0.0, 0.5),
            (82, 0.5, 0.5),
            (86, 1.0, 1.25),
            (84, 2.5, 0.5),
            (82, 3.0, 0.5),
            (79, 3.5, 0.5),
        ],
        _ => &[
            (74, 0.0, 1.0),
            (75, 1.0, 0.5),
            (77, 1.5, 0.5),
            (79, 2.0, 1.9),
        ],
    }
}

fn lead(bar: u32) -> Vec<MidiNote> {
    melody(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch, 110, start, length * 0.95))
        .collect()
}

/// The melody an octave lower and softer, as an electric piano.
fn keys(bar: u32) -> Vec<MidiNote> {
    melody(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch - 12, 80, start, length))
        .collect()
}

/// The melody an octave up, on a bell, doubling the lead in the last drop.
fn bells(bar: u32) -> Vec<MidiNote> {
    melody(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch + 12, 72, start, length.min(1.0)))
        .collect()
}

/// A pluck every third sixteenth, three against the four of the beat.
fn pluck(bar: u32) -> Vec<MidiNote> {
    let [a, b, c, d] = chord(bar).1;
    let line = [a, c, b, d, c, b];
    (0..16)
        .filter(|step| step % 3 == (bar % 3) as usize)
        .enumerate()
        .map(|(index, step)| {
            let velocity = if index == 0 { 100 } else { 72 };
            note(
                line[index % line.len()] + 12,
                velocity,
                step as f64 * 0.25,
                0.22,
            )
        })
        .collect()
}

fn pads(bar: u32) -> Vec<MidiNote> {
    if !bar.is_multiple_of(2) {
        return Vec::new();
    }
    chord(bar)
        .1
        .iter()
        .map(|&pitch| note(pitch, 82, 0.0, 2.0 * BAR - 0.1))
        .collect()
}

/// The rolling bass phrase over two bars, as `(above the root, start, length)`.
fn roll_a(bar: u32) -> &'static [(u8, f64, f64)] {
    if bar.is_multiple_of(2) {
        &[
            (0, 0.0, 0.45),
            (0, 0.75, 0.2),
            (12, 1.0, 0.45),
            (0, 1.5, 0.45),
            (0, 2.5, 0.45),
            (7, 3.0, 0.2),
            (0, 3.25, 0.2),
            (12, 3.5, 0.45),
        ]
    } else {
        &[
            (0, 0.0, 1.2),
            (0, 1.5, 0.2),
            (0, 1.75, 0.45),
            (12, 2.5, 0.45),
            (7, 3.0, 0.45),
            (0, 3.5, 0.45),
        ]
    }
}

/// The second drop rolls in straight eighths.
fn roll_b(bar: u32) -> &'static [(u8, f64, f64)] {
    if bar.is_multiple_of(2) {
        &[
            (0, 0.0, 0.45),
            (0, 0.5, 0.45),
            (12, 1.0, 0.45),
            (0, 1.5, 0.45),
            (0, 2.0, 0.2),
            (7, 2.5, 0.45),
            (0, 3.0, 0.45),
            (12, 3.5, 0.45),
        ]
    } else {
        &[
            (0, 0.0, 0.95),
            (7, 1.0, 0.45),
            (0, 1.5, 0.45),
            (12, 2.0, 0.45),
            (0, 2.5, 0.45),
            (7, 3.0, 0.2),
            (0, 3.25, 0.2),
            (12, 3.5, 0.45),
        ]
    }
}

fn bass(phrase: &[(u8, f64, f64)], root: u8, length: f64) -> Vec<MidiNote> {
    phrase
        .iter()
        .map(|&(above, start, held)| note(root + above, 116, start, held * length))
        .collect()
}

/// The sub keeps between 50 and 100 Hz.
fn sub_root(bar: u32) -> u8 {
    let root = chord(bar).0;
    if root < 32 {
        root + 12
    } else {
        root
    }
}

/// The sub plays the phrase's rhythm on the root only, leaving the fifths
/// and octaves to the bass above.
fn sub_a(bar: u32) -> Vec<MidiNote> {
    let mut notes = bass(roll_a(bar), sub_root(bar), 1.0);
    notes.iter_mut().for_each(|note| note.pitch = sub_root(bar));
    notes
}

fn sub_b(bar: u32) -> Vec<MidiNote> {
    let mut notes = bass(roll_b(bar), sub_root(bar), 1.0);
    notes.iter_mut().for_each(|note| note.pitch = sub_root(bar));
    notes
}

fn growl_a(bar: u32) -> Vec<MidiNote> {
    bass(roll_a(bar), chord(bar).0 + 12, 0.8)
}

fn growl_b(bar: u32) -> Vec<MidiNote> {
    bass(roll_b(bar), chord(bar).0 + 12, 0.8)
}

/// A held reese an octave above the root, under the second drop.
fn reese(bar: u32) -> Vec<MidiNote> {
    vec![note(chord(bar).0 + 12, 96, 0.0, BAR - 0.05)]
}

fn beat_pattern(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(KICK, 127, 0.0, 0.25),
        note(SNARE, 127, 1.0, 0.25),
        note(KICK, 118, 2.5, 0.2),
        note(SNARE, 127, 3.0, 0.25),
    ];
    if bar % 2 == 1 {
        notes.push(note(KICK, 96, 1.75, 0.15));
    }
    match bar % 8 {
        3 => notes.push(note(KICK, 100, 2.25, 0.15)),
        7 => notes.extend([
            note(SNARE, 70, 3.25, 0.1),
            note(SNARE, 90, 3.5, 0.1),
            note(SNARE, 112, 3.75, 0.1),
        ]),
        _ => {}
    }
    notes
}

fn hats(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .map(|step| {
            let velocity = match step % 4 {
                2 => 100,
                0 => 64,
                3 => 48,
                _ => 30,
            };
            note(HAT, velocity, f64::from(step) * 0.25, 0.1)
        })
        .collect();
    if bar % 4 == 3 {
        notes.retain(|note| note.start_beat != 1.5);
        notes.push(note(OPEN_HAT, 80, 1.5, 0.4));
    }
    notes
}

/// A clap under the backbeats, ghost snares between them.
fn ghosts(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(CLAP, 84, 1.0, 0.2),
        note(CLAP, 90, 3.0, 0.2),
        note(SNARE, 38, 0.75, 0.08),
        note(SNARE, 30, 1.75, 0.08),
        note(SNARE, 44, 2.25, 0.08),
    ];
    if bar.is_multiple_of(2) {
        notes.push(note(SNARE, 36, 3.5, 0.08));
    }
    notes
}

fn ride(_bar: u32) -> Vec<MidiNote> {
    (0..4)
        .map(|beat| note(CYMBAL, 58, f64::from(beat) + 0.5, 0.3))
        .collect()
}

/// A snare roll doubling over eight bars, the last beat left open.
fn snare_roll(bar: u32) -> Vec<MidiNote> {
    let step = match bar % 8 {
        0..=3 => 1.0,
        4 | 5 => 0.5,
        6 => 0.25,
        _ => 0.125,
    };
    let end = if bar % 8 == 7 { 3.0 } else { BAR };
    (0..(end / step) as u32)
        .map(|hit| {
            let velocity = (46 + bar % 8 * 11 + hit / 2).min(127) as u8;
            note(SNARE, velocity, f64::from(hit) * step, step * 0.5)
        })
        .collect()
}

fn rise(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(8) {
        vec![note(60, 104, 0.0, 8.0 * BAR - 1.0)]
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
            (0, 0.78),
            (1, 0.5),
            (2, 1.0),
            (3, 24.0),
            (7, 250.0),
            (8, 9000.0),
        ],
    ));
    let mut echo = channel("Echo", 6, 0.6);
    echo.effects.push(effect(
        EffectType::Echo,
        &[(3, 0.4), (4, 1.0), (15, 400.0), (16, 6000.0)],
    ));

    let mut drums = channel("Drums", 0, 0.95);
    drums.is_group = true;
    drums.effects = vec![
        effect(
            EffectType::Compressor,
            &[(0, -15.0), (1, 3.0), (2, 18.0), (3, 70.0), (4, 3.0)],
        ),
        effect(EffectType::Saturator, &[(0, 3.0), (2, -2.0), (11, 0.0)]),
    ];
    let mut basses = channel("Bass", 3, 1.25);
    basses.is_group = true;

    let mut kick_snare = drum_machine(
        "Kick & Snare",
        0,
        1.0,
        &[
            (drum::TUNE, 0.0),
            (drum::KICK_DECAY, 0.3),
            (drum::KICK_SWEEP, 0.7),
            (drum::SNARE_DECAY, 0.26),
            (drum::SNARE_SNAP, 0.7),
            (drum::DRIVE, 0.45),
            (drum::VOLUME_DB, -3.0),
        ],
    );
    kick_snare.effects = vec![effect(
        EffectType::Eq,
        &[
            (0, 3.5),
            (1, 60.0),
            (3, -3.0),
            (4, 400.0),
            (6, 4.0),
            (7, 4200.0),
        ],
    )];
    let mut hat_track = drum_machine(
        "Hats",
        1,
        1.05,
        &[
            (drum::TUNE, 3.0),
            (drum::HAT_DECAY, 0.06),
            (drum::VOLUME_DB, 1.0),
        ],
    );
    hat_track.pan = 0.58;
    hat_track.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 900.0), (9, 3.0)])];
    let mut ghost_track = drum_machine(
        "Ghosts",
        7,
        0.7,
        &[
            (drum::TUNE, 6.0),
            (drum::SNARE_DECAY, 0.08),
            (drum::SNARE_SNAP, 0.85),
        ],
    );
    ghost_track.pan = 0.42;
    ghost_track.sends = vec![(hall.id, 0.15)];
    let mut ride_track = drum_machine(
        "Ride",
        8,
        0.35,
        &[(drum::CYMBAL_DECAY, 0.6), (drum::VOLUME_DB, -4.0)],
    );
    ride_track.pan = 0.38;
    let mut crash = drum_machine(
        "Impact",
        8,
        0.45,
        &[
            (drum::TUNE, -3.0),
            (drum::KICK_DECAY, 1.0),
            (drum::CYMBAL_DECAY, 2.5),
            (drum::VOLUME_DB, -5.0),
        ],
    );
    crash.sends = vec![(hall.id, 0.4)];
    for track in [
        &mut kick_snare,
        &mut hat_track,
        &mut ghost_track,
        &mut ride_track,
    ] {
        track.output = Some(drums.id);
    }

    let mut sub = subtractive(
        "Sub",
        2,
        1.4,
        &[
            (synth::WAVEFORM, 0.0),
            (synth::ATTACK, 0.003),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 0.04),
            (synth::CUTOFF, 340.0),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 18.0),
            (synth::VOLUME, 0.85),
        ],
    );
    sub.effects = vec![
        effect(EffectType::Saturator, &[(0, 4.0), (2, -2.0), (11, 0.0)]),
        ducked_by(&kick_snare, 0.8, 90.0),
    ];

    let mut growl = wavetable(
        "Rolling Bass",
        3,
        0.9,
        &[
            (wave::OSC_A, table::PULSE as f32),
            (1, 0.4),
            (3, 16.0),
            (4, 3.0),
            (5, 0.85),
            (7, table::BASIC_SHAPES as f32),
            (8, 0.66),
            (10, 14.0),
            (11, 2.0),
            (12, 0.7),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 900.0),
            (wave::RESONANCE, 0.45),
            (wave::DRIVE, 0.6),
            (wave::ATTACK, 0.003),
            (wave::SUSTAIN, 1.0),
            (wave::RELEASE, 0.04),
            (wave::VOICES, 1.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    growl.modulators = vec![lfo(
        ModShape::Sine,
        ModDivision::Quarter,
        &[(wave::CUTOFF, 0.12), (1, 0.25)],
    )];
    growl.effects = vec![
        effect(EffectType::Drive, &[(0, 0.55), (1, 0.5), (2, 0.75)]),
        effect(EffectType::Eq, &[(17, 1.0), (18, 130.0)]),
        ducked_by(&kick_snare, 0.7, 100.0),
    ];

    let mut wide = wavetable(
        "Reese",
        9,
        0.95,
        &[
            (wave::OSC_A, table::BASIC_SHAPES as f32),
            (1, 0.66),
            (3, 24.0),
            (4, 5.0),
            (5, 0.85),
            (7, table::BASIC_SHAPES as f32),
            (8, 0.66),
            (10, 32.0),
            (11, 3.0),
            (12, 0.7),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 750.0),
            (wave::RESONANCE, 0.3),
            (wave::DRIVE, 0.5),
            (wave::ATTACK, 0.01),
            (wave::SUSTAIN, 1.0),
            (wave::RELEASE, 0.08),
            (wave::VOICES, 1.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    wide.modulators = vec![lfo(
        ModShape::Triangle,
        ModDivision::TwoBars,
        &[(wave::CUTOFF, 0.1)],
    )];
    wide.effects = vec![
        effect(EffectType::Saturator, &[(0, 6.0), (2, -4.0), (11, 0.0)]),
        effect(EffectType::Eq, &[(17, 1.0), (18, 120.0)]),
        effect(EffectType::StereoWidener, &[(0, 1.5), (1, 180.0)]),
        ducked_by(&kick_snare, 0.85, 130.0),
    ];
    for track in [&mut sub, &mut growl, &mut wide] {
        track.output = Some(basses.id);
    }

    let mut singer = wavetable(
        "Lead",
        6,
        1.05,
        &[
            (wave::OSC_A, table::HARMONIC as f32),
            (1, 0.5),
            (3, 12.0),
            (4, 5.0),
            (5, 0.85),
            (7, table::BASIC_SHAPES as f32),
            (8, 0.33),
            (10, 9.0),
            (11, 2.0),
            (12, 0.5),
            (13, 1.0),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 4200.0),
            (wave::RESONANCE, 0.25),
            (wave::ATTACK, 0.02),
            (wave::DECAY, 0.5),
            (wave::SUSTAIN, 0.75),
            (wave::RELEASE, 0.3),
            (wave::VOICES, 3.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    // A slow vibrato in the wavetable position, so the line sings.
    singer.modulators = vec![lfo(ModShape::Sine, ModDivision::Quarter, &[(1, 0.08)])];
    singer.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 280.0), (9, 2.5)]),
        ducked_by(&kick_snare, 0.4, 120.0),
    ];
    singer.sends = vec![(hall.id, 0.35), (echo.id, 0.3)];

    let mut piano = frequency_modulated(
        "Keys",
        10,
        1.1,
        &[
            (6, 0.1),
            (7, 0.0),
            (8, 0.55),
            (9, 1.0),
            (11, -12.0),
            (15, 0.6),
            (16, 0.25),
            (fm::BRIGHTNESS, 0.35),
            (45, -6.0),
        ],
    );
    piano.sends = vec![(hall.id, 0.5), (echo.id, 0.2)];

    let mut bell = frequency_modulated(
        "Bells",
        10,
        0.6,
        // A carrier that dies away under a modulator off the harmonics.
        &[
            (fm::of(0, op::DECAY), 1.4),
            (fm::of(0, op::SUSTAIN), 0.0),
            (fm::of(0, op::RELEASE), 0.8),
            (fm::of(1, op::RATIO), 3.5),
            (fm::of(1, op::LEVEL), -10.0),
            (fm::of(1, op::DECAY), 0.5),
            (fm::of(1, op::SUSTAIN), 0.0),
            (fm::BRIGHTNESS, 0.6),
            (fm::VOLUME_DB, -8.0),
        ],
    );
    bell.pan = 0.55;
    bell.sends = vec![(hall.id, 0.45), (echo.id, 0.3)];

    let mut plucks = subtractive(
        "Pluck",
        11,
        0.28,
        &[
            (synth::WAVEFORM, 1.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 0.2),
            (synth::SUSTAIN, 0.1),
            (synth::RELEASE, 0.12),
            (synth::CUTOFF, 1800.0),
            (synth::RESONANCE, 2.0),
            (synth::VOLUME, 0.5),
            (synth::WAVEFORM_2, 2.0),
            (synth::DETUNE_2, 0.08),
            (synth::LEVEL_2, 0.6),
            (synth::FILTER_ENV, 2.0),
            (synth::FILTER_DECAY, 0.18),
        ],
    );
    plucks.pan = 0.4;
    plucks.sends = vec![(echo.id, 0.4), (hall.id, 0.25)];

    let mut pad = wavetable(
        "Pads",
        5,
        0.55,
        &[
            (wave::OSC_A, table::HARMONIC as f32),
            (1, 0.4),
            (3, 12.0),
            (4, 5.0),
            (7, table::BASIC_SHAPES as f32),
            (8, 0.66),
            (10, 8.0),
            (11, 2.0),
            (12, 0.5),
            (wave::FILTER_TYPE, 1.0),
            (wave::CUTOFF, 2000.0),
            (wave::ATTACK, 1.1),
            (wave::SUSTAIN, 0.9),
            (wave::RELEASE, 2.0),
            (wave::VOICES, 5.0),
            (wave::OUTPUT_DB, -12.0),
        ],
    );
    pad.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 200.0)]),
        ducked_by(&kick_snare, 0.5, 160.0),
    ];
    pad.sends = vec![(hall.id, 0.6)];

    let mut riser = subtractive(
        "Riser",
        11,
        0.45,
        &[
            (synth::WAVEFORM, 1.0),
            (synth::ATTACK, 2.0),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 0.02),
            (synth::CUTOFF, 2600.0),
            (synth::RESONANCE, 3.5),
            (synth::VOLUME, 0.35),
            (synth::NOISE, 1.0),
            (synth::FILTER_TYPE, 3.0),
        ],
    );
    riser.sends = vec![(hall.id, 0.35)];

    let parts: &[(&TrackInfo, &str, u32, u32, Bar)] = &[
        // Intro: the melody on keys over the pads, then the plucks and hats.
        (&pad, "Pads", INTRO, DROP_1, pads),
        (&piano, "Theme", INTRO, BUILD, keys),
        (&plucks, "Plucks", INTRO + 8, DROP_1, pluck),
        (&hat_track, "Hats", INTRO + 8, BUILD, hats),
        // Build: the lead takes the melody.
        (&singer, "Melody", BUILD, DROP_1, lead),
        (&kick_snare, "Roll", BUILD, DROP_1, snare_roll),
        (&riser, "Rise", BUILD, DROP_1, rise),
        // Drop I.
        (&kick_snare, "Beat", DROP_1, BREAK, beat_pattern),
        (&hat_track, "Hats", DROP_1, BREAK, hats),
        (&ghost_track, "Ghosts", DROP_1 + 8, BREAK, ghosts),
        (&crash, "Impact", DROP_1, BREAK, impact),
        (&sub, "Sub", DROP_1, BREAK, sub_a),
        (&growl, "Roller", DROP_1, BREAK, growl_a),
        (&singer, "Melody", DROP_1 + 8, BREAK, lead),
        (&plucks, "Plucks", DROP_1 + 16, BREAK, pluck),
        // Breakdown: the keys alone, then the lead over the pads.
        (&pad, "Pads", BREAK, DROP_2, pads),
        (&piano, "Theme", BREAK, BREAK + 8, keys),
        (&singer, "Melody", BREAK + 8, DROP_2, lead),
        (&crash, "Impact", BREAK, BREAK + 1, impact),
        (&kick_snare, "Roll", REBUILD, DROP_2, snare_roll),
        (&riser, "Rise", REBUILD, DROP_2, rise),
        // Drop II: everything, the melody doubled on bells.
        (&kick_snare, "Beat", DROP_2, OUTRO, beat_pattern),
        (&hat_track, "Hats", DROP_2, OUTRO + 8, hats),
        (&ghost_track, "Ghosts", DROP_2, OUTRO, ghosts),
        (&ride_track, "Ride", DROP_2, OUTRO, ride),
        (&crash, "Impact", DROP_2, OUTRO + 1, impact),
        (&sub, "Sub", DROP_2, OUTRO, sub_b),
        (&growl, "Roller", DROP_2, OUTRO, growl_b),
        (&wide, "Reese", DROP_2, OUTRO, reese),
        (&singer, "Melody", DROP_2, OUTRO, lead),
        (&bell, "Bells", DROP_2 + 8, OUTRO, bells),
        (&plucks, "Plucks", DROP_2, OUTRO, pluck),
        (&pad, "Pads", DROP_2, END, pads),
        // Outro: the keys close the piece.
        (&piano, "Theme", OUTRO, END, keys),
    ];
    let note_clips: Vec<NoteClipInfo> = parts
        .iter()
        .map(|&(track, name, from, to, bar)| clip(track, name, from, to, bar))
        .collect();

    // The pads and the plucks open towards each drop.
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
                    (INTRO, hz(600.0)),
                    (DROP_1, hz(4800.0)),
                    (BREAK, hz(1000.0)),
                    (DROP_2, hz(5200.0)),
                    (END, hz(450.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: plucks.id,
            lanes: vec![lane(
                AutomationTarget::InstrumentParam {
                    param_index: synth::CUTOFF,
                },
                &[
                    (INTRO + 8, hz(600.0)),
                    (DROP_1, hz(4500.0)),
                    (BREAK, hz(1200.0)),
                    (DROP_2, hz(5500.0)),
                    (OUTRO, hz(800.0)),
                ],
            )],
        },
    ];

    basses.effects = vec![
        effect(EffectType::MultibandDynamics, &[(7, 4.0)]),
        effect(EffectType::Saturator, &[(0, 3.0), (2, -2.0), (11, 0.0)]),
        effect(EffectType::Eq, &[(0, 3.0), (1, 80.0)]),
    ];

    let mut master = channel("Master", 0, 1.0);
    master.id = TrackId::MASTER;
    master.effects = vec![
        effect(
            EffectType::Compressor,
            &[
                (0, -13.0),
                (1, 2.0),
                (2, 25.0),
                (3, 120.0),
                (4, 1.0),
                (7, 1.0),
            ],
        ),
        effect(EffectType::Maximizer, &[(0, -9.0), (1, -1.0)]),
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
            root: 0,
            kind: ScaleKind::Minor,
        }),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: "Amber Meridian".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![
            kick_snare,
            hat_track,
            ghost_track,
            ride_track,
            crash,
            sub,
            growl,
            wide,
            singer,
            bell,
            piano,
            plucks,
            pad,
            riser,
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
    let path = std::path::Path::new("assets/demo-meridian.foniq");
    demo().save_to_file(path).expect("save demo project");
    println!("wrote {}", path.display());
}
