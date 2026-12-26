#![allow(clippy::expect_used)]
//! Generate the two dark jump-up Drum and Bass demos shipped in `assets/`: an
//! original piece played by the built-in instruments only, once as an
//! arranged song and once as Clips and scenes to play in Perform.
//! Run: cargo run -p foniq-ui --example make_jump_up_demo

mod demo_kit;

use demo_kit::*;
use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo};
use foniq_core::modulation::{ModDivision, ModShape};
use foniq_core::scale::{Scale, ScaleKind};
use foniq_core::track::InstrumentStateInfo;
use foniq_core::track::TrackInfo;
use foniq_instruments::analog_drums::param as drum;
use foniq_instruments::fm_params::param as fm;
use foniq_instruments::synth_params::{self, param as synth};
use foniq_instruments::wavetable_params::{dest, param as wave};
use foniq_instruments::wavetables::table;
use foniq_project::{
    LauncherClipInfo, LauncherSceneInfo, PerformLayout, Project, TimelineAutomationInfo,
    TimelineInfo,
};

const BPM: f64 = 174.0;

// The form of the song, in bars.
const INTRO: u32 = 0;
const BUILD: u32 = 16;
const DROP_1: u32 = 24;
const BREAK: u32 = 56;
const REBUILD: u32 = 64;
const DROP_2: u32 = 72;
const OUTRO: u32 = 104;
const END: u32 = 112;

// MIDI pitches of E Phrygian around the bass register. The half step from E
// to F is what darkens it.
const C1: u8 = 24;
const D1: u8 = 26;
const E1: u8 = 28;
const F1: u8 = 29;
const G1: u8 = 31;

type Bar = fn(u32) -> Vec<MidiNote>;

/// A kick that shoves ahead of the beat, and a snare on two and four.
fn two_step(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(KICK, 127, 0.0, 0.25),
        note(SNARE, 127, 1.0, 0.25),
        note(KICK, 122, 2.5, 0.2),
        note(SNARE, 127, 3.0, 0.25),
    ];
    match bar % 4 {
        0 => notes.push(note(KICK, 104, 0.75, 0.15)),
        1 => notes.extend([note(KICK, 110, 2.25, 0.15), note(SNARE, 66, 3.75, 0.1)]),
        2 => notes.push(note(KICK, 112, 1.75, 0.15)),
        // Every fourth bar breaks the step and drives into the next.
        _ => {
            notes.retain(|note| note.start_beat < 3.0);
            notes.extend([
                note(SNARE, 127, 3.0, 0.2),
                note(KICK, 118, 3.25, 0.12),
                note(SNARE, 96, 3.5, 0.12),
                note(SNARE, 112, 3.75, 0.12),
            ]);
        }
    }
    notes
}

/// Driving sixteenths, hardest off the beat.
fn hats(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .map(|step| {
            let velocity = match step % 4 {
                2 => 112,
                0 => 58,
                _ => 34,
            };
            note(HAT, velocity, f64::from(step) * 0.25, 0.1)
        })
        .collect();
    if bar % 2 == 1 {
        notes.retain(|note| note.start_beat != 3.5);
        notes.push(note(OPEN_HAT, 92, 3.5, 0.4));
    }
    notes
}

/// The clap doubling the snare, with ghost hits scuttling between.
fn shuffle(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(CLAP, 104, 1.0, 0.2),
        note(CLAP, 110, 3.0, 0.2),
        note(SNARE, 46, 0.5, 0.08),
        note(SNARE, 30, 1.75, 0.08),
        note(SNARE, 52, 2.25, 0.08),
    ];
    if bar % 2 == 1 {
        notes.extend(
            (0..4).map(|hit| note(SNARE, 40 + hit * 18, 3.5 + f64::from(hit) * 0.125, 0.08)),
        );
    }
    notes
}

/// A kick and snare roll closing in over eight bars, then a held breath.
fn roll(bar: u32) -> Vec<MidiNote> {
    let step = match bar % 8 {
        0..=3 => 1.0,
        4 | 5 => 0.5,
        6 => 0.25,
        _ => 0.125,
    };
    let end = if bar % 8 == 7 { 2.0 } else { BAR };
    let mut notes: Vec<MidiNote> = (0..(end / step) as u32)
        .map(|hit| {
            let velocity = (56 + bar % 8 * 9 + hit / 2).min(127) as u8;
            note(SNARE, velocity, f64::from(hit) * step, step * 0.5)
        })
        .collect();
    if bar % 8 < 6 {
        notes.extend([note(KICK, 110, 0.0, 0.2), note(KICK, 100, 2.0, 0.2)]);
    }
    notes
}

/// The first drop's bursts, as `(pitch, start, length)`: short, broken by
/// silence, falling on the half step.
fn riff_a(bar: u32) -> &'static [(u8, f64, f64)] {
    match bar % 4 {
        0 => &[
            (E1, 0.0, 0.5),
            (E1, 0.75, 0.2),
            (E1, 1.5, 0.2),
            (F1, 1.75, 0.6),
        ],
        1 => &[
            (E1, 0.0, 0.2),
            (E1, 0.25, 0.2),
            (G1, 1.25, 0.2),
            (F1, 2.5, 0.2),
            (E1, 2.75, 0.9),
        ],
        2 => &[
            (E1, 0.0, 0.5),
            (E1, 0.75, 0.2),
            (D1, 1.5, 0.2),
            (F1, 1.75, 0.6),
        ],
        _ => &[
            (C1, 0.0, 0.2),
            (C1, 0.25, 0.2),
            (C1, 0.75, 0.2),
            (D1, 1.5, 0.2),
            (F1, 2.5, 0.2),
            (F1, 2.75, 0.2),
            (F1, 3.25, 0.2),
            (F1, 3.5, 0.4),
        ],
    }
}

/// The second drop stutters: sixteenths thrown in pairs and threes.
fn riff_b(bar: u32) -> &'static [(u8, f64, f64)] {
    match bar % 4 {
        0 => &[
            (E1, 0.0, 0.2),
            (E1, 0.25, 0.2),
            (E1, 0.75, 0.2),
            (F1, 1.25, 0.2),
            (E1, 2.0, 0.2),
            (E1, 2.25, 0.2),
            (F1, 2.75, 0.2),
            (G1, 3.5, 0.4),
        ],
        1 => &[
            (E1, 0.0, 0.7),
            (F1, 1.5, 0.2),
            (F1, 1.75, 0.2),
            (E1, 2.5, 0.2),
            (E1, 3.25, 0.2),
        ],
        2 => &[
            (D1, 0.0, 0.2),
            (D1, 0.25, 0.2),
            (D1, 0.75, 0.2),
            (E1, 1.25, 0.2),
            (F1, 2.0, 0.2),
            (F1, 2.25, 0.2),
            (E1, 2.75, 0.2),
            (D1, 3.5, 0.4),
        ],
        _ => &[
            (C1, 0.0, 0.45),
            (C1, 0.5, 0.2),
            (F1, 1.5, 0.2),
            (F1, 1.75, 0.2),
            (F1, 2.0, 0.2),
            (G1, 2.5, 0.2),
            (F1, 3.0, 0.2),
            (F1, 3.25, 0.2),
            (F1, 3.5, 0.2),
            (F1, 3.75, 0.2),
        ],
    }
}

fn played(riff: &[(u8, f64, f64)], up: u8, velocity: u8, length: f64) -> Vec<MidiNote> {
    riff.iter()
        .map(|&(pitch, start, held)| note(pitch + up, velocity, start, held * length))
        .collect()
}

fn sub_a(bar: u32) -> Vec<MidiNote> {
    played(riff_a(bar), 12, 118, 1.0)
}

fn sub_b(bar: u32) -> Vec<MidiNote> {
    played(riff_b(bar), 12, 118, 1.0)
}

/// The metallic hits that carry the riff.
fn stab_bass_a(bar: u32) -> Vec<MidiNote> {
    played(riff_a(bar), 24, 120, 0.75)
}

/// In the second drop they take the first half of each bar.
fn stab_bass_b(bar: u32) -> Vec<MidiNote> {
    let mut notes = played(riff_b(bar), 24, 118, 0.7);
    notes.retain(|note| note.start_beat < 2.0);
    notes
}

/// The growl answering in the gaps.
fn growl_a(bar: u32) -> Vec<MidiNote> {
    match bar % 4 {
        0 => vec![note(40, 112, 2.75, 1.0)],
        1 => vec![note(41, 104, 1.5, 0.75)],
        2 => vec![note(40, 116, 2.5, 0.5), note(41, 120, 3.25, 0.7)],
        _ => vec![note(36, 110, 1.0, 0.4)],
    }
}

/// And in the second drop, the other half of the bar.
fn growl_b(bar: u32) -> Vec<MidiNote> {
    let mut notes = played(riff_b(bar), 12, 118, 0.95);
    notes.retain(|note| note.start_beat >= 2.0);
    notes
}

/// A detuned low drone moving by half steps under the drops.
fn reese(bar: u32) -> Vec<MidiNote> {
    let pitch = match bar % 8 {
        0..=3 => E1 + 12,
        4 | 5 => F1 + 12,
        6 => D1 + 12,
        _ => F1 + 12,
    };
    vec![note(pitch, 96, 0.0, BAR - 0.05)]
}

/// Cluster shots: the root against the half step and the tritone.
fn shots(bar: u32) -> Vec<MidiNote> {
    let (chord, starts): (&[u8], &[f64]) = match bar % 8 {
        1 => (&[52, 53, 58], &[3.5]),
        3 => (&[52, 53, 58], &[1.5, 1.75]),
        5 => (&[53, 54, 59], &[3.5]),
        7 => (&[52, 53, 58], &[0.5, 1.5, 2.5, 2.75, 3.0]),
        _ => return Vec::new(),
    };
    starts
        .iter()
        .flat_map(|&start| {
            chord
                .iter()
                .map(move |&pitch| note(pitch, 112, start, 0.15))
        })
        .collect()
}

/// A two-tone alarm falling by a half step.
fn alarm(bar: u32) -> Vec<MidiNote> {
    match bar % 4 {
        0 => vec![note(77, 100, 0.0, 0.5), note(76, 96, 0.75, 0.75)],
        1 => vec![note(77, 76, 2.5, 0.25), note(76, 80, 3.0, 0.5)],
        2 => vec![note(83, 90, 0.0, 0.25), note(77, 96, 0.5, 1.0)],
        _ => Vec::new(),
    }
}

/// Four-bar dark chords: Em with its flat second, F over E, Dm, and the
/// diminished chord on B.
fn chords(bar: u32) -> Vec<MidiNote> {
    if !bar.is_multiple_of(2) {
        return Vec::new();
    }
    let chord: &[u8] = match bar / 2 % 4 {
        0 => &[40, 47, 52, 53],
        1 => &[40, 48, 53, 57],
        2 => &[38, 45, 50, 53],
        _ => &[35, 47, 50, 53],
    };
    chord
        .iter()
        .map(|&pitch| note(pitch, 90, 0.0, 2.0 * BAR - 0.1))
        .collect()
}

/// One note rising through eight bars.
fn rise(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(8) {
        vec![note(52, 110, 0.0, 8.0 * BAR - 2.0)]
    } else {
        Vec::new()
    }
}

/// A crash over a long low boom at the head of each eight bars.
fn impact(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(8) {
        vec![note(CYMBAL, 124, 0.0, 4.0), note(KICK, 127, 0.0, 1.0)]
    } else {
        Vec::new()
    }
}

/// The instruments, their effects and where they go.
struct Band {
    /// Kick & snare, hats, shuffle, impact, sub, stab bass, growl, shots,
    /// alarm, pad, reese and riser.
    tracks: Vec<TrackInfo>,
    buses: Vec<TrackInfo>,
    master: TrackInfo,
}

const DRUMS: usize = 0;
const HATS: usize = 1;
const SHUFFLE: usize = 2;
const IMPACT: usize = 3;
const SUB: usize = 4;
const STAB_BASS: usize = 5;
const GROWL: usize = 6;
const SHOTS: usize = 7;
const ALARM: usize = 8;
const PAD: usize = 9;
const REESE: usize = 10;
const RISER: usize = 11;

fn band() -> Band {
    let mut hall = channel("Dark Hall", 5, 0.7);
    hall.effects.push(effect(
        EffectType::Reverb,
        &[
            (0, 0.88),
            (1, 0.7),
            (2, 1.0),
            (3, 34.0),
            (7, 320.0),
            (8, 4200.0),
        ],
    ));
    let mut echo = channel("Dub Echo", 6, 0.6);
    echo.effects.push(effect(
        EffectType::Echo,
        &[(3, 0.58), (4, 1.0), (15, 600.0), (16, 2800.0)],
    ));

    let mut kick_snare = drum_machine(
        "Kick & Snare",
        0,
        1.0,
        &[
            (drum::TUNE, -1.0),
            (drum::KICK_DECAY, 0.26),
            (drum::KICK_SWEEP, 0.85),
            (drum::SNARE_DECAY, 0.2),
            (drum::SNARE_SNAP, 0.82),
            (drum::DRIVE, 0.8),
            (drum::VOLUME_DB, -3.0),
        ],
    );
    kick_snare.effects = vec![
        effect(
            EffectType::Eq,
            &[
                (0, 4.0),
                (1, 52.0),
                (3, -4.0),
                (4, 400.0),
                (6, 5.0),
                (7, 3800.0),
            ],
        ),
        effect(
            EffectType::Compressor,
            &[(0, -18.0), (1, 4.5), (2, 22.0), (3, 50.0), (4, 5.0)],
        ),
        effect(EffectType::Saturator, &[(0, 6.0), (2, -4.0), (11, 0.0)]),
    ];
    let mut hats = drum_machine(
        "Hats",
        1,
        1.1,
        &[
            (drum::TUNE, 2.0),
            (drum::HAT_DECAY, 0.04),
            (drum::DRIVE, 0.45),
            (drum::VOLUME_DB, 1.0),
        ],
    );
    hats.pan = 0.58;
    hats.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 900.0), (9, 3.0)])];
    let mut shuffle = drum_machine(
        "Clap & Ghosts",
        7,
        0.8,
        &[
            (drum::TUNE, 3.0),
            (drum::SNARE_DECAY, 0.09),
            (drum::SNARE_SNAP, 0.95),
            (drum::DRIVE, 0.65),
            (drum::VOLUME_DB, -2.0),
        ],
    );
    shuffle.pan = 0.4;
    shuffle.sends = vec![(hall.id, 0.16)];
    let mut boom = drum_machine(
        "Impact",
        8,
        0.5,
        &[
            (drum::TUNE, -7.0),
            (drum::KICK_DECAY, 1.2),
            (drum::CYMBAL_DECAY, 3.0),
            (drum::VOLUME_DB, -5.0),
        ],
    );
    boom.sends = vec![(hall.id, 0.45)];

    let mut sub = midi_track("Sub", InstrumentKind::SubtractiveSynth, 2, 0.64);
    sub.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: values(
            synth_params::SYNTH_PARAMS,
            &[
                (synth::WAVEFORM, 0.0),
                (synth::ATTACK, 0.002),
                (synth::SUSTAIN, 1.0),
                (synth::RELEASE, 0.025),
                (synth::CUTOFF, 320.0),
                (synth::VOICE_MODE, 2.0),
                (synth::GLIDE, 18.0),
                (synth::VOLUME, 0.8),
            ],
        ),
    });
    sub.effects = vec![ducked_by(&kick_snare, 0.95, 85.0)];

    let mut stab_bass = midi_track("Stab Bass", InstrumentKind::FmSynth, 3, 1.05);
    stab_bass.native_instrument = Some(InstrumentStateInfo::FmSynth {
        params: instrument_values(
            InstrumentKind::FmSynth,
            &[
                (0, 1.0),
                (3, 0.7),
                (7, 0.85),
                (8, 0.06),
                (9, 3.5),
                (11, -5.0),
                (15, 0.12),
                (16, 0.35),
                (18, 5.0),
                (20, -10.0),
                (24, 0.07),
                (25, 0.2),
                (fm::BRIGHTNESS, 0.78),
                (44, 2.0),
                (45, -9.0),
            ],
        ),
    });
    stab_bass.effects = vec![
        effect(EffectType::Drive, &[(0, 0.7), (1, 0.5), (2, 0.75)]),
        effect(EffectType::Saturator, &[(0, 10.0), (2, -6.0), (11, 0.0)]),
        effect(
            EffectType::Eq,
            &[
                (17, 1.0),
                (18, 120.0),
                (3, -3.0),
                (4, 500.0),
                (6, 3.0),
                (7, 1800.0),
            ],
        ),
        ducked_by(&kick_snare, 0.7, 90.0),
    ];

    let mut growl = midi_track("Growl", InstrumentKind::WavetableSynth, 4, 0.68);
    growl.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(
            InstrumentKind::WavetableSynth,
            &[
                (wave::OSC_A, table::FORMANT as f32),
                (1, 0.2),
                (3, 28.0),
                (4, 3.0),
                (5, 0.9),
                (7, table::BASIC_SHAPES as f32),
                (8, 0.95),
                (10, 22.0),
                (11, 1.0),
                (12, 0.75),
                (wave::FILTER_TYPE, 1.0),
                (wave::CUTOFF, 700.0),
                (wave::RESONANCE, 0.72),
                (wave::DRIVE, 0.85),
                (wave::ATTACK, 0.002),
                (wave::SUSTAIN, 1.0),
                (wave::RELEASE, 0.02),
                (wave::VOICES, 1.0),
                (wave::OUTPUT_DB, -7.0),
            ],
        ),
    });
    growl.modulators = vec![
        lfo(
            ModShape::SawDown,
            ModDivision::Sixteenth,
            &[(wave::CUTOFF, 0.14)],
        ),
        lfo(ModShape::Triangle, ModDivision::Quarter, &[(1, 0.55)]),
    ];
    growl.effects = vec![
        effect(EffectType::Drive, &[(0, 0.8), (1, 0.45), (2, 0.8)]),
        effect(
            EffectType::Eq,
            &[(17, 1.0), (18, 130.0), (6, 2.0), (7, 900.0)],
        ),
        effect(EffectType::StereoWidener, &[(0, 1.35), (1, 190.0)]),
        ducked_by(&kick_snare, 0.7, 100.0),
    ];

    let mut shots = midi_track("Cluster Shots", InstrumentKind::WavetableSynth, 6, 0.85);
    shots.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(
            InstrumentKind::WavetableSynth,
            &[
                (wave::OSC_A, table::BASIC_SHAPES as f32),
                (1, 0.95),
                (3, 34.0),
                (4, 5.0),
                (wave::FILTER_TYPE, 1.0),
                (wave::CUTOFF, 1900.0),
                (wave::RESONANCE, 0.35),
                (wave::DRIVE, 0.5),
                (wave::ATTACK, 0.001),
                (wave::SUSTAIN, 0.4),
                (wave::RELEASE, 0.05),
                (wave::VOICES, 6.0),
                (wave::OUTPUT_DB, -9.0),
            ],
        ),
    });
    shots.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 220.0)]),
        ducked_by(&kick_snare, 0.5, 110.0),
    ];
    shots.sends = vec![(hall.id, 0.2), (echo.id, 0.3)];

    let mut alarm = midi_track("Alarm", InstrumentKind::FmSynth, 9, 0.34);
    alarm.native_instrument = Some(InstrumentStateInfo::FmSynth {
        params: instrument_values(
            InstrumentKind::FmSynth,
            &[
                (6, 0.5),
                (7, 0.4),
                (8, 0.3),
                (9, 3.5),
                (11, -8.0),
                (15, 0.14),
                (16, 0.2),
                (fm::BRIGHTNESS, 0.65),
                (45, -6.0),
            ],
        ),
    });
    alarm.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 400.0)])];
    alarm.sends = vec![(hall.id, 0.4), (echo.id, 0.55)];

    let mut pad = midi_track("Abyss Pad", InstrumentKind::WavetableSynth, 5, 0.5);
    pad.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(
            InstrumentKind::WavetableSynth,
            &[
                (wave::OSC_A, table::FORMANT as f32),
                (1, 0.1),
                (3, 20.0),
                (4, 3.0),
                (7, table::BASIC_SHAPES as f32),
                (8, 0.66),
                (10, 26.0),
                (11, 2.0),
                (12, 0.5),
                (wave::FILTER_TYPE, 1.0),
                (wave::CUTOFF, 900.0),
                (wave::ATTACK, 1.2),
                (wave::SUSTAIN, 0.9),
                (wave::RELEASE, 2.0),
                (wave::LFO_RATE, 0.11),
                (wave::LFO_AMOUNT, 0.35),
                (wave::LFO_DEST, dest::OSC_A_POSITION as f32),
                (wave::VOICES, 5.0),
                (wave::OUTPUT_DB, -11.0),
            ],
        ),
    });
    pad.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 140.0)])];
    pad.sends = vec![(hall.id, 0.6)];

    let mut reese = midi_track("Reese", InstrumentKind::WavetableSynth, 10, 0.55);
    reese.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(
            InstrumentKind::WavetableSynth,
            &[
                (wave::OSC_A, table::BASIC_SHAPES as f32),
                (1, 0.66),
                (3, 36.0),
                (4, 3.0),
                (5, 0.85),
                (7, table::BASIC_SHAPES as f32),
                (8, 0.66),
                (10, 44.0),
                (11, 2.0),
                (12, 0.8),
                (wave::FILTER_TYPE, 1.0),
                (wave::CUTOFF, 520.0),
                (wave::RESONANCE, 0.4),
                (wave::DRIVE, 0.7),
                (wave::ATTACK, 0.006),
                (wave::SUSTAIN, 1.0),
                (wave::RELEASE, 0.05),
                (wave::VOICES, 1.0),
                (wave::OUTPUT_DB, -6.0),
            ],
        ),
    });
    reese.modulators = vec![lfo(
        ModShape::Triangle,
        ModDivision::TwoBars,
        &[(wave::CUTOFF, 0.05)],
    )];
    reese.effects = vec![
        effect(EffectType::Saturator, &[(0, 9.0), (2, -6.0), (11, 0.0)]),
        effect(EffectType::Eq, &[(17, 1.0), (18, 110.0)]),
        effect(EffectType::StereoWidener, &[(0, 1.5), (1, 170.0)]),
        ducked_by(&kick_snare, 0.85, 120.0),
    ];

    let mut riser = midi_track("Riser", InstrumentKind::SubtractiveSynth, 11, 0.5);
    riser.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: values(
            synth_params::SYNTH_PARAMS,
            &[
                (synth::WAVEFORM, 1.0),
                (synth::ATTACK, 2.0),
                (synth::SUSTAIN, 1.0),
                (synth::RELEASE, 0.02),
                (synth::CUTOFF, 1500.0),
                (synth::RESONANCE, 5.0),
                (synth::VOLUME, 0.35),
                (synth::NOISE, 1.0),
                (synth::FILTER_TYPE, 3.0),
            ],
        ),
    });
    riser.sends = vec![(hall.id, 0.35)];

    let mut master = channel("Master", 0, 1.0);
    master.id = TrackId::MASTER;
    master.effects = vec![
        effect(
            EffectType::Compressor,
            &[
                (0, -14.0),
                (1, 2.5),
                (2, 20.0),
                (3, 80.0),
                (4, 1.5),
                (7, 1.0),
            ],
        ),
        effect(EffectType::Maximizer, &[(0, -9.5), (1, -1.0)]),
    ];

    Band {
        tracks: vec![
            kick_snare, hats, shuffle, boom, sub, stab_bass, growl, shots, alarm, pad, reese, riser,
        ],
        buses: vec![hall, echo],
        master,
    }
}

fn project(band: Band, name: &str) -> Project {
    Project {
        removed_channel_eqs: Default::default(),
        armed_midi_track: None,
        pitch_view: Vec::new(),
        demonstration: true,
        time_signatures: Default::default(),
        midi_mappings: Vec::new(),
        folded_devices: Vec::new(),
        cue_markers: Default::default(),
        key: Some(Scale {
            root: 4,
            kind: ScaleKind::Phrygian,
        }),
        reduced_latency_monitoring: false,
        master: Some(band.master),
        name: name.to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: band.tracks,
        buses: band.buses,
        arrange: TimelineInfo::default(),
        sections: Vec::new(),
        perform_layout: Default::default(),
        view: None,
        launcher_clips: Vec::new(),
        launcher_tracks: Vec::new(),
        launcher_scenes: Vec::new(),
        track_heights: Vec::new(),
    }
}

/// The song laid out in Arrange.
fn song() -> Project {
    let band = band();
    let parts: &[(usize, &str, u32, u32, Bar)] = &[
        (PAD, "Abyss", INTRO, DROP_1, chords),
        (ALARM, "Alarm", INTRO + 4, BUILD, alarm),
        (IMPACT, "Boom", INTRO, INTRO + 1, impact),
        (HATS, "Ticks", INTRO + 8, BUILD, hats),
        (DRUMS, "Roll", BUILD, DROP_1, roll),
        (RISER, "Rise", BUILD, DROP_1, rise),
        (DRUMS, "Two Step", DROP_1, BREAK, two_step),
        (HATS, "Hats", DROP_1, BREAK, hats),
        (SHUFFLE, "Claps", DROP_1 + 8, BREAK, shuffle),
        (IMPACT, "Impact", DROP_1, BREAK, impact),
        (SUB, "Sub I", DROP_1, BREAK, sub_a),
        (STAB_BASS, "Stabs I", DROP_1, BREAK, stab_bass_a),
        (GROWL, "Growl I", DROP_1 + 8, BREAK, growl_a),
        (SHOTS, "Clusters", DROP_1 + 16, BREAK, shots),
        (REESE, "Reese", DROP_1 + 16, BREAK, reese),
        (PAD, "Abyss", BREAK, DROP_2, chords),
        (ALARM, "Alarm", BREAK, REBUILD, alarm),
        (IMPACT, "Boom", BREAK, BREAK + 1, impact),
        (DRUMS, "Roll", REBUILD, DROP_2, roll),
        (RISER, "Rise", REBUILD, DROP_2, rise),
        (DRUMS, "Two Step", DROP_2, OUTRO, two_step),
        (HATS, "Hats", DROP_2, END, hats),
        (SHUFFLE, "Claps", DROP_2, OUTRO, shuffle),
        (IMPACT, "Impact", DROP_2, END, impact),
        (SUB, "Sub II", DROP_2, OUTRO, sub_b),
        (STAB_BASS, "Stabs II", DROP_2, OUTRO, stab_bass_b),
        (GROWL, "Growl II", DROP_2, OUTRO, growl_b),
        (SHOTS, "Clusters", DROP_2, OUTRO, shots),
        (REESE, "Reese", DROP_2, OUTRO, reese),
        (PAD, "Abyss", OUTRO, END, chords),
    ];
    let note_clips: Vec<NoteClipInfo> = parts
        .iter()
        .map(|&(track, name, from, to, bar)| clip(&band.tracks[track], name, from, to, bar))
        .collect();

    // The pad stays shut in the dark and cracks open towards each drop.
    let cutoff = AutomationTarget::InstrumentParam {
        param_index: wave::CUTOFF,
    };
    // A cutoff lane runs linearly from 20 Hz to 20 kHz.
    let hz = |hz: f32| (hz - 20.0) / 19_980.0;
    let automation = vec![TimelineAutomationInfo {
        track_id: band.tracks[PAD].id,
        lanes: vec![lane(
            cutoff,
            &[
                (INTRO, hz(280.0)),
                (BUILD, hz(700.0)),
                (DROP_1, hz(2600.0)),
                (BREAK, hz(350.0)),
                (DROP_2, hz(2800.0)),
                (END, hz(220.0)),
            ],
        )],
    }];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (BUILD, "Build"),
        (DROP_1, "Drop I"),
        (BREAK, "Void"),
        (REBUILD, "Rebuild"),
        (DROP_2, "Drop II"),
        (OUTRO, "Outro"),
    ] {
        let id = cue_markers.add(beat(bar)).expect("room for a marker");
        cue_markers.rename(id, name);
    }

    let mut project = project(band, "Black Furnace");
    project.cue_markers = cue_markers;
    project.arrange = TimelineInfo {
        note_clips,
        automation,
        ..TimelineInfo::default()
    };
    project
}

/// A looping Clip of `bars` bars in a track's slot.
fn slot(track: &TrackInfo, row: u32, name: &str, bars: u32, bar: Bar) -> LauncherClipInfo {
    let mut part = clip(track, name, 0, bars, bar);
    part.loop_enabled = true;
    part.loop_end_beats = beat(bars);
    LauncherClipInfo {
        id: ClipId::new(),
        track_id: track.id,
        row,
        timeline: TimelineInfo {
            note_clips: vec![part],
            ..TimelineInfo::default()
        },
        launch: Default::default(),
    }
}

/// The same material as Clips, a scene for each part of the song.
fn live_set() -> Project {
    let band = band();
    // `(name, colour, what each track plays)`, from the top scene down.
    type Part = (usize, &'static str, u32, Bar);
    let scenes: [(&str, u8, &[Part]); 7] = [
        (
            "Intro",
            5,
            &[(PAD, "Abyss", 8, chords), (IMPACT, "Boom", 8, impact)],
        ),
        (
            "Threat",
            6,
            &[
                (PAD, "Abyss", 8, chords),
                (ALARM, "Alarm", 4, alarm),
                (HATS, "Ticks", 2, hats),
            ],
        ),
        (
            "Build",
            1,
            &[
                (DRUMS, "Roll", 8, roll),
                (RISER, "Rise", 8, rise),
                (PAD, "Abyss", 8, chords),
            ],
        ),
        (
            "Drop I",
            0,
            &[
                (DRUMS, "Two Step", 4, two_step),
                (HATS, "Hats", 2, hats),
                (IMPACT, "Impact", 8, impact),
                (SUB, "Sub I", 4, sub_a),
                (STAB_BASS, "Stabs I", 4, stab_bass_a),
            ],
        ),
        (
            "Drop I+",
            0,
            &[
                (DRUMS, "Two Step", 4, two_step),
                (HATS, "Hats", 2, hats),
                (SHUFFLE, "Claps", 2, shuffle),
                (SUB, "Sub I", 4, sub_a),
                (STAB_BASS, "Stabs I", 4, stab_bass_a),
                (GROWL, "Growl I", 4, growl_a),
                (SHOTS, "Clusters", 8, shots),
                (REESE, "Reese", 8, reese),
            ],
        ),
        (
            "Void",
            5,
            &[
                (PAD, "Abyss", 8, chords),
                (ALARM, "Alarm", 4, alarm),
                (SHUFFLE, "Claps", 2, shuffle),
            ],
        ),
        (
            "Drop II",
            7,
            &[
                (DRUMS, "Two Step", 4, two_step),
                (HATS, "Hats", 2, hats),
                (SHUFFLE, "Claps", 2, shuffle),
                (IMPACT, "Impact", 8, impact),
                (SUB, "Sub II", 4, sub_b),
                (STAB_BASS, "Stabs II", 4, stab_bass_b),
                (GROWL, "Growl II", 4, growl_b),
                (SHOTS, "Clusters", 8, shots),
                (REESE, "Reese", 8, reese),
            ],
        ),
    ];
    let mut clips = Vec::new();
    let mut named = Vec::new();
    for (row, (name, color, parts)) in (0u32..).zip(scenes) {
        for &(track, clip_name, bars, bar) in parts {
            clips.push(slot(&band.tracks[track], row, clip_name, bars, bar));
        }
        named.push(LauncherSceneInfo {
            row,
            name: name.to_string(),
            color_index: Some(color),
            // The first scene sets the tempo the set is played at.
            tempo: (row == 0).then_some(BPM),
            signature: None,
        });
    }
    let mut project = project(band, "Black Furnace Live");
    project.perform_layout = PerformLayout::Clips;
    project.launcher_clips = clips;
    project.launcher_scenes = named;
    project
}

fn main() {
    let arranged = std::path::Path::new("assets/demo-jumpup.foniq");
    song().save_to_file(arranged).expect("save demo project");
    println!("wrote {}", arranged.display());
    // A Clip project is kept in a container, written anew each time.
    let live = std::path::Path::new("assets/demo-perform.foniq");
    if live.exists() {
        std::fs::remove_file(live).expect("replace the earlier demo");
    }
    foniq_project_file::project_format_v1::save_project_v1(live, None, live_set())
        .expect("save demo project");
    println!("wrote {}", live.display());
}
