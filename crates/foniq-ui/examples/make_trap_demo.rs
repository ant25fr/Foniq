#![allow(clippy::expect_used, clippy::panic)]
//! Generate the two Exotic Trap demos shipped in `assets/`: half-time trap
//! beats under an oud-like plucked lead, a breathy flute and a choir cloud, on
//! the Phrygian dominant scale (a flat second and a major third), with sliding
//! 808s and rolling hats. Played by the built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_trap_demo

mod demo_kit;

use demo_kit::*;
use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo};
use foniq_core::modulation::{ModDivision, ModShape};
use foniq_core::scale::{Scale, ScaleKind};
use foniq_core::track::{InstrumentStateInfo, TrackInfo};
use foniq_dsp::eq::param as eq;
use foniq_instruments::analog_drums::param as drum;
use foniq_instruments::granular::param as granular;
use foniq_instruments::mallets::param as mallet;
use foniq_instruments::plucked::param as pluck;
use foniq_instruments::synth_params::param as synth;
use foniq_project::{Project, TimelineAutomationInfo, TimelineInfo};

// The form, in bars.
const INTRO: u32 = 0;
const VERSE: u32 = 8;
const HOOK: u32 = 24;
const BREAK: u32 = 40;
const DROP: u32 = 48;
const OUTRO: u32 = 64;
const END: u32 = 72;

/// A phrase: pitch, start in the bar and length, in beats.
type Phrase = &'static [(u8, f64, f64)];
/// What one bar of a part plays, from its number in the song.
type Bar = Box<dyn Fn(u32) -> Vec<MidiNote>>;
/// A part: its track, the clip's name, its first and last bar, and its bars.
type Part<'a> = (&'a TrackInfo, &'a str, u32, u32, Bar);

/// How the hats and the 808 move: heavy and rolling, or bouncing on triplets.
#[derive(Clone, Copy, PartialEq)]
enum Feel {
    Heavy,
    Bounce,
}

/// Everything that tells the two songs apart.
struct Song {
    file: &'static str,
    name: &'static str,
    bpm: f64,
    key: Scale,
    feel: Feel,
    /// The 808's root in each bar of the four-bar loop.
    roots: [u8; 4],
    /// The chord the pad holds in each bar of the loop.
    chords: [[u8; 3]; 4],
    /// The oud's eight bars.
    lead: [Phrase; 8],
    /// The flute's four bars.
    flute: [Phrase; 4],
    oud: &'static [(usize, f32)],
    bells: &'static [(usize, f32)],
    cloud: &'static [(usize, f32)],
    breath: &'static [(usize, f32)],
}

const BAZAAR: Song = Song {
    file: "assets/demo-trap-bazaar.foniq",
    name: "Midnight Bazaar",
    bpm: 140.0,
    key: Scale {
        root: 2,
        kind: ScaleKind::Phrygian,
    },
    feel: Feel::Heavy,
    // D, Eb, D, G: the flat second leans on the root, the fourth lets go.
    roots: [26, 27, 26, 31],
    chords: [[62, 66, 69], [63, 67, 70], [62, 66, 69], [67, 70, 74]],
    lead: [
        &[
            (74, 0.0, 0.5),
            (75, 0.5, 0.25),
            (78, 0.75, 0.75),
            (75, 1.5, 0.5),
            (74, 2.0, 1.0),
            (69, 3.0, 0.5),
            (70, 3.5, 0.5),
        ],
        &[
            (75, 0.0, 0.5),
            (74, 0.5, 0.25),
            (75, 0.75, 0.75),
            (79, 1.5, 0.5),
            (78, 2.0, 1.0),
            (75, 3.0, 1.0),
        ],
        &[
            (74, 0.0, 0.5),
            (78, 0.5, 0.5),
            (81, 1.0, 1.0),
            (79, 2.0, 0.5),
            (78, 2.5, 0.5),
            (75, 3.0, 0.5),
            (74, 3.5, 0.5),
        ],
        &[
            (79, 0.0, 0.5),
            (78, 0.5, 0.5),
            (75, 1.0, 0.5),
            (74, 1.5, 1.5),
            (70, 3.0, 1.0),
        ],
        &[
            (69, 0.0, 0.5),
            (70, 0.5, 0.25),
            (74, 0.75, 0.75),
            (70, 1.5, 0.5),
            (69, 2.0, 1.5),
            (66, 3.5, 0.5),
        ],
        &[
            (70, 0.0, 0.5),
            (69, 0.5, 0.25),
            (70, 0.75, 0.75),
            (74, 1.5, 0.5),
            (75, 2.0, 1.0),
            (74, 3.0, 0.5),
            (70, 3.5, 0.5),
        ],
        &[
            (74, 0.0, 0.5),
            (75, 0.5, 0.25),
            (78, 0.75, 0.5),
            (81, 1.5, 0.5),
            (82, 2.0, 0.5),
            (81, 2.5, 0.5),
            (78, 3.0, 0.5),
            (75, 3.5, 0.5),
        ],
        &[
            (79, 0.0, 1.0),
            (78, 1.0, 0.5),
            (75, 1.5, 0.5),
            (74, 2.0, 1.0),
            (70, 3.0, 1.0),
        ],
    ],
    flute: [
        &[(81, 0.0, 3.6)],
        &[(82, 0.0, 1.6), (79, 1.6, 2.2)],
        &[(78, 0.0, 2.0), (81, 2.0, 1.8)],
        &[(79, 0.0, 2.0), (74, 2.0, 1.8)],
    ],
    oud: &[
        (pluck::DECAY, 1.4),
        (pluck::SUSTAIN, 0.25),
        (pluck::DAMPING, 0.45),
        (pluck::BRIGHTNESS, 0.7),
        (pluck::POSITION, 0.25),
        (pluck::VOLUME_DB, -2.0),
    ],
    bells: &[
        (mallet::TYPE, 3.0),
        (mallet::HARDNESS, 0.6),
        (mallet::DECAY, 1.6),
        (mallet::WIDTH, 0.6),
        (mallet::VOLUME_DB, -4.0),
    ],
    // A choir, slow and wide.
    cloud: &[
        (granular::SOURCE, 0.0),
        (granular::SIZE, 180.0),
        (granular::DENSITY, 30.0),
        (granular::SPRAY, 0.3),
        (granular::ATTACK, 0.8),
        (granular::RELEASE, 1.8),
    ],
    breath: &[
        (synth::WAVEFORM, 1.0),
        (synth::CUTOFF, 3200.0),
        (synth::NOISE, 0.06),
    ],
};

const MINARET: Song = Song {
    file: "assets/demo-trap-minaret.foniq",
    name: "Golden Minaret",
    bpm: 132.0,
    key: Scale {
        root: 4,
        kind: ScaleKind::Phrygian,
    },
    feel: Feel::Bounce,
    // E, F, E, D.
    roots: [28, 29, 28, 26],
    chords: [[64, 68, 71], [65, 69, 72], [64, 68, 71], [62, 65, 69]],
    lead: [
        &[
            (83, 0.0, 0.5),
            (84, 0.5, 0.25),
            (83, 0.75, 0.25),
            (80, 1.0, 0.5),
            (77, 1.5, 0.5),
            (76, 2.0, 1.0),
            (80, 3.0, 0.5),
            (83, 3.5, 0.5),
        ],
        &[
            (84, 0.0, 0.5),
            (83, 0.5, 0.25),
            (81, 0.75, 0.25),
            (77, 1.0, 0.5),
            (81, 1.5, 0.5),
            (84, 2.0, 1.0),
            (83, 3.0, 0.5),
            (80, 3.5, 0.5),
        ],
        &[
            (83, 0.0, 0.5),
            (84, 0.5, 0.25),
            (83, 0.75, 0.25),
            (80, 1.0, 0.5),
            (77, 1.5, 0.5),
            (80, 2.0, 0.5),
            (83, 2.5, 0.5),
            (88, 3.0, 1.0),
        ],
        &[
            (86, 0.0, 0.5),
            (84, 0.5, 0.5),
            (81, 1.0, 0.5),
            (77, 1.5, 0.5),
            (76, 2.0, 0.5),
            (77, 2.5, 0.5),
            (81, 3.0, 1.0),
        ],
        &[
            (71, 0.0, 0.5),
            (72, 0.5, 0.25),
            (71, 0.75, 0.25),
            (68, 1.0, 0.5),
            (65, 1.5, 0.5),
            (64, 2.0, 1.5),
            (68, 3.5, 0.5),
        ],
        &[
            (72, 0.0, 0.5),
            (71, 0.5, 0.25),
            (69, 0.75, 0.25),
            (65, 1.0, 0.5),
            (69, 1.5, 0.5),
            (72, 2.0, 1.0),
            (71, 3.0, 0.5),
            (68, 3.5, 0.5),
        ],
        &[
            (71, 0.0, 0.5),
            (72, 0.5, 0.25),
            (71, 0.75, 0.25),
            (68, 1.0, 0.5),
            (65, 1.5, 0.5),
            (68, 2.0, 0.5),
            (71, 2.5, 0.5),
            (76, 3.0, 1.0),
        ],
        &[
            (74, 0.0, 0.5),
            (72, 0.5, 0.5),
            (69, 1.0, 0.5),
            (65, 1.5, 0.5),
            (64, 2.0, 1.0),
            (65, 3.0, 1.0),
        ],
    ],
    flute: [
        &[(80, 0.0, 3.6)],
        &[(81, 0.0, 1.8), (84, 1.8, 2.0)],
        &[(80, 0.0, 1.8), (83, 1.8, 2.0)],
        &[(81, 0.0, 3.6)],
    ],
    // A plucked string, drier and brighter.
    oud: &[
        (pluck::DECAY, 0.9),
        (pluck::SUSTAIN, 0.15),
        (pluck::DAMPING, 0.6),
        (pluck::BRIGHTNESS, 0.85),
        (pluck::POSITION, 0.15),
        (pluck::VOLUME_DB, -2.0),
    ],
    bells: &[
        (mallet::TYPE, 2.0),
        (mallet::HARDNESS, 0.75),
        (mallet::DECAY, 1.2),
        (mallet::WIDTH, 0.7),
        (mallet::VOLUME_DB, -3.0),
    ],
    // Strings, frozen.
    cloud: &[
        (granular::SOURCE, 1.0),
        (granular::POSITION, 0.4),
        (granular::SPRAY, 0.05),
        (granular::SIZE, 300.0),
        (granular::DENSITY, 25.0),
        (granular::WINDOW, 0.3),
        (granular::ATTACK, 1.0),
        (granular::RELEASE, 2.5),
    ],
    breath: &[
        (synth::WAVEFORM, 3.0),
        (synth::CUTOFF, 1900.0),
        (synth::RESONANCE, 0.3),
        (synth::NOISE, 0.03),
    ],
};

fn phrase(notes: &[(u8, f64, f64)], velocity: u8) -> Vec<MidiNote> {
    notes
        .iter()
        .enumerate()
        .map(|(index, &(pitch, start, length))| {
            // The strongest on the beat, a little less between.
            let push = if start.fract() == 0.0 { 6 } else { 0 };
            note(
                pitch,
                velocity + push - (index as u8 % 3) * 3,
                start,
                length,
            )
        })
        .collect()
}

/// The oud: the phrase of the bar, in eight.
fn lead(song: &Song, bar: u32, velocity: u8) -> Vec<MidiNote> {
    phrase(song.lead[(bar % 8) as usize], velocity)
}

/// The bells play the oud's line an octave up, softer.
fn bells(song: &Song, bar: u32) -> Vec<MidiNote> {
    song.lead[(bar % 8) as usize]
        .iter()
        .map(|&(pitch, start, length)| note((pitch + 12).min(100), 70, start, length.min(0.75)))
        .collect()
}

/// The flute holds the long notes over the hook, one phrase in four bars.
fn flute(song: &Song, bar: u32) -> Vec<MidiNote> {
    phrase(song.flute[(bar % 4) as usize], 84)
}

/// The pad holds the bar's chord.
fn pad(song: &Song, bar: u32) -> Vec<MidiNote> {
    song.chords[(bar % 4) as usize]
        .iter()
        .enumerate()
        .map(|(index, &pitch)| note(pitch, 78, index as f64 * 0.03, BAR - 0.1))
        .collect()
}

/// The 808 in each bar of the loop: the pitch above the root, the start, the
/// length and the velocity. The last note of a bar overlaps the next bar, so
/// the synth glides into the next root.
fn bass_figure(feel: Feel, bar: u32) -> &'static [(u8, f64, f64, u8)] {
    match (feel, bar % 4) {
        (Feel::Heavy, 0) => &[
            (0, 0.0, 0.7, 115),
            (0, 0.75, 0.25, 92),
            (0, 2.5, 0.5, 108),
            (0, 3.25, 0.85, 100),
        ],
        (Feel::Heavy, 1) => &[
            (0, 0.0, 1.4, 115),
            (7, 1.5, 0.4, 95),
            (0, 2.5, 0.5, 105),
            (12, 3.25, 0.85, 96),
        ],
        (Feel::Heavy, 2) => &[
            (0, 0.0, 0.7, 115),
            (0, 0.75, 0.25, 92),
            (0, 1.5, 0.25, 88),
            (0, 2.5, 0.5, 108),
            (0, 3.25, 0.85, 100),
        ],
        (Feel::Heavy, _) => &[
            (0, 0.0, 0.7, 115),
            (0, 0.75, 0.25, 92),
            (0, 1.75, 0.25, 88),
            (0, 2.5, 1.0, 108),
            (0, 3.5, 0.6, 100),
        ],
        (Feel::Bounce, 0 | 2) => &[
            (0, 0.0, 0.5, 115),
            (0, 0.5, 0.25, 90),
            (0, 1.25, 0.5, 100),
            (0, 2.0, 0.75, 110),
            (0, 3.0, 0.4, 95),
            (7, 3.5, 0.65, 100),
        ],
        (Feel::Bounce, 1) => &[
            (0, 0.0, 0.5, 115),
            (0, 0.75, 0.5, 100),
            (0, 1.5, 0.25, 90),
            (0, 2.0, 0.75, 110),
            (12, 3.25, 0.85, 98),
        ],
        (Feel::Bounce, _) => &[
            (0, 0.0, 0.5, 115),
            (0, 0.5, 0.25, 90),
            (0, 1.0, 0.5, 100),
            (0, 2.0, 1.0, 110),
            (0, 3.5, 0.6, 98),
        ],
    }
}

fn bass(song: &Song, bar: u32) -> Vec<MidiNote> {
    let root = song.roots[(bar % 4) as usize];
    bass_figure(song.feel, bar)
        .iter()
        .map(|&(above, start, length, velocity)| note(root + above, velocity, start, length))
        .collect()
}

/// The break leaves the root, held, to bring the drop back.
fn bass_held(song: &Song, bar: u32) -> Vec<MidiNote> {
    // Soft and short, so the break is quieter than the hook it leads to.
    vec![note(song.roots[(bar % 4) as usize], 60, 0.0, BAR / 2.0)]
}

/// The kick lands with each long 808 note, so the two speak as one.
fn kick(song: &Song, bar: u32) -> Vec<MidiNote> {
    bass_figure(song.feel, bar)
        .iter()
        .filter(|&&(_, start, length, _)| length >= 0.5 && start < 3.2)
        .map(|&(_, start, _, velocity)| note(KICK, velocity + 6, start, 0.3))
        .collect()
}

/// Half-time: the snare and the clap on the third beat only, with a roll
/// closing every eight bars.
fn backbeat(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![note(SNARE, 112, 2.0, 0.25), note(CLAP, 96, 2.0, 0.25)];
    if bar % 8 == 7 {
        notes.extend((0..8).map(|step| {
            note(
                SNARE,
                56 + step as u8 * 7,
                3.0 + f64::from(step) * 0.125,
                0.1,
            )
        }));
    }
    notes
}

/// The verse keeps the hats to the eighths, open on the last off-beat.
fn hats_light(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..8)
        .map(|step| {
            note(
                HAT,
                if step % 2 == 0 { 90 } else { 58 },
                f64::from(step) * 0.5,
                0.08,
            )
        })
        .collect();
    if bar % 2 == 1 {
        notes.push(note(OPEN_HAT, 70, 3.5, 0.4));
    }
    notes
}

/// The hook rolls: sixteenths in the heavy song, triplets in the bouncing
/// one, a burst of thirty-seconds or a rising triplet roll to close a phrase.
fn hats_rolling(feel: Feel, bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = match feel {
        Feel::Heavy => (0..16)
            .filter(|step| !(bar % 4 == 2 && matches!(step, 7 | 11)))
            .map(|step| {
                let velocity = [96, 46, 70, 46][(step % 4) as usize];
                note(HAT, velocity, f64::from(step) * 0.25, 0.07)
            })
            .collect(),
        Feel::Bounce => (0..12)
            .map(|step| {
                let velocity = [100, 52, 74][(step % 3) as usize];
                note(HAT, velocity, f64::from(step) / 3.0, 0.07)
            })
            .collect(),
    };
    match bar % 4 {
        1 => {
            notes.retain(|note| note.start_beat < 3.5);
            notes.extend((0..4).map(|step| {
                note(
                    HAT,
                    60 + step as u8 * 14,
                    3.5 + f64::from(step) * 0.125,
                    0.05,
                )
            }));
        }
        3 => {
            notes.retain(|note| note.start_beat < 3.0);
            notes
                .extend((0..6).map(|step| {
                    note(HAT, 48 + step as u8 * 12, 3.0 + f64::from(step) / 6.0, 0.05)
                }));
        }
        _ => {}
    }
    notes
}

/// A crash on the first bar of a section, an open hat on the off-beat of
/// the odd bars.
fn accents(bar: u32) -> Vec<MidiNote> {
    let mut notes = Vec::new();
    if matches!(bar, VERSE | HOOK | DROP) {
        notes.push(note(CYMBAL, 80, 0.0, 2.0));
    } else {
        notes.push(note(CYMBAL, 30, 0.0, 1.0));
    }
    if bar % 2 == 1 {
        notes.push(note(OPEN_HAT, 64, 1.5, 0.4));
    }
    notes
}

fn instrument(
    name: &str,
    kind: InstrumentKind,
    color: u8,
    gain: f32,
    edits: &[(usize, f32)],
) -> TrackInfo {
    let mut track = midi_track(name, kind, color, gain);
    let params = instrument_values(kind, edits);
    track.native_instrument = Some(match kind {
        InstrumentKind::SubtractiveSynth => InstrumentStateInfo::SubtractiveSynth { params },
        InstrumentKind::PluckedString => InstrumentStateInfo::PluckedString { params },
        InstrumentKind::Mallets => InstrumentStateInfo::Mallets { params },
        InstrumentKind::GranularSynth => InstrumentStateInfo::GranularSynth { params },
        other => panic!("no {other:?} in this demo"),
    });
    track
}

fn demo(song: &'static Song) -> Project {
    let mut room = channel("Room", 5, 0.7);
    room.effects.push(effect(
        EffectType::Convolution,
        &[
            (0, 1.0),
            (1, 1.4),
            (2, 0.6),
            (3, 22.0),
            (12, 8000.0),
            (13, -9.0),
            (14, 1.0),
        ],
    ));
    let mut echo = channel("Echo", 6, 0.5);
    echo.effects.push(effect(
        EffectType::Echo,
        &[
            (3, 0.4),
            (4, 1.0),
            (9, 0.5),
            (10, 0.3),
            (15, 300.0),
            (16, 3500.0),
        ],
    ));

    let mut drums = channel("Drums", 0, 0.9);
    drums.is_group = true;
    drums.effects = vec![
        effect(
            EffectType::Eq,
            &[(eq::HP_ENABLED, 1.0), (eq::HP_FREQUENCY, 28.0)],
        ),
        effect(
            EffectType::Compressor,
            &[(0, -18.0), (1, 3.0), (2, 14.0), (3, 110.0), (4, 3.0)],
        ),
    ];

    let mut kit = drum_machine(
        "Kick & Snare",
        0,
        1.0,
        &[
            (drum::TUNE, -2.0),
            (drum::KICK_DECAY, 0.3),
            (drum::KICK_SWEEP, 0.5),
            (drum::KICK_PITCH, 52.0),
            (drum::KICK_CLICK, 0.5),
            (drum::SNARE_DECAY, 0.3),
            (drum::SNARE_SNAP, 0.6),
            (drum::SNARE_TONE, 190.0),
            (drum::DRIVE, 0.25),
            (drum::VOLUME_DB, -3.0),
        ],
    );
    kit.sends = vec![(room.id, 0.1)];
    let mut hat_track = drum_machine(
        "Hats",
        1,
        1.0,
        &[
            (drum::HAT_DECAY, 0.035),
            (drum::HAT_TONE, 7500.0),
            (drum::VOLUME_DB, 2.0),
        ],
    );
    hat_track.pan = 0.55;
    let mut perc = drum_machine(
        "Crash & Open Hat",
        7,
        0.5,
        &[
            (drum::TUNE, 3.0),
            (drum::CYMBAL_DECAY, 2.2),
            (drum::HAT_DECAY, 0.2),
            (drum::VOLUME_DB, -2.0),
        ],
    );
    perc.pan = 0.4;
    perc.sends = vec![(room.id, 0.25)];
    for track in [&mut kit, &mut hat_track, &mut perc] {
        track.output = Some(drums.id);
    }

    // The 808: a sine that glides between overlapping notes, pushed into a
    // saturator and pulled down by the kick.
    let mut sub = instrument(
        "808",
        InstrumentKind::SubtractiveSynth,
        3,
        1.0,
        &[
            (synth::WAVEFORM, 0.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 1.4),
            (synth::SUSTAIN, 0.9),
            (synth::RELEASE, 0.4),
            (synth::CUTOFF, 6000.0),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 70.0),
            (synth::VOLUME, 1.0),
        ],
    );
    sub.effects = vec![
        effect(EffectType::Saturator, &[(0, 20.0), (2, -6.0), (11, 0.0)]),
        effect(
            EffectType::Compressor,
            &[(0, -20.0), (1, 4.0), (2, 8.0), (3, 160.0), (4, 6.0)],
        ),
        effect(
            EffectType::Eq,
            &[(eq::HP_ENABLED, 1.0), (eq::HP_FREQUENCY, 24.0)],
        ),
        ducked_by(&kit, 0.45, 90.0),
    ];

    let mut oud = instrument("Oud", InstrumentKind::PluckedString, 10, 1.0, song.oud);
    oud.effects = vec![
        effect(
            EffectType::Eq,
            &[(eq::HP_ENABLED, 1.0), (eq::HP_FREQUENCY, 180.0)],
        ),
        ducked_by(&kit, 0.2, 140.0),
    ];
    oud.pan = 0.42;
    oud.sends = vec![(room.id, 0.3), (echo.id, 0.3)];

    let mut bell = instrument("Bells", InstrumentKind::Mallets, 11, 0.9, song.bells);
    bell.pan = 0.62;
    bell.sends = vec![(room.id, 0.4), (echo.id, 0.4)];

    // The flute: one breathy voice that slides between notes and shakes a
    // little, as a wind does.
    let mut wind = instrument(
        "Flute",
        InstrumentKind::SubtractiveSynth,
        8,
        0.8,
        &[
            (synth::ATTACK, 0.08),
            (synth::DECAY, 0.4),
            (synth::SUSTAIN, 0.85),
            (synth::RELEASE, 0.4),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 90.0),
            (synth::LFO_TARGET, 1.0),
            (synth::LFO_RATE, 5.5),
            (synth::LFO_AMOUNT, 0.1),
            (synth::VOLUME, 0.55),
        ]
        .iter()
        .chain(song.breath)
        .copied()
        .collect::<Vec<_>>(),
    );
    wind.sends = vec![(room.id, 0.45), (echo.id, 0.25)];
    wind.effects = vec![ducked_by(&kit, 0.25, 160.0)];

    let mut cloud = instrument("Cloud", InstrumentKind::GranularSynth, 4, 0.9, song.cloud);
    // The grains drift over the source, a long way and slowly.
    cloud.modulators = vec![lfo(
        ModShape::Sine,
        ModDivision::FourBars,
        &[(granular::POSITION, 0.25)],
    )];
    cloud.sends = vec![(room.id, 0.5)];
    cloud.effects = vec![ducked_by(&kit, 0.3, 200.0)];

    let rolling = song.feel;
    let parts: Vec<Part> = vec![
        // Intro: the cloud, the oud alone, the hats coming.
        (&cloud, "Cloud", INTRO, END, Box::new(|bar| pad(song, bar))),
        (
            &oud,
            "Oud",
            INTRO,
            VERSE,
            Box::new(|bar| lead(song, bar, 70)),
        ),
        (&hat_track, "Hats", INTRO + 4, VERSE, Box::new(hats_light)),
        // Verse: the beat and the 808 come in under the oud.
        (
            &kit,
            "Beat",
            VERSE,
            BREAK,
            Box::new(|bar| {
                let mut notes = kick(song, bar);
                notes.extend(backbeat(bar));
                notes
            }),
        ),
        (&hat_track, "Hats", VERSE, HOOK, Box::new(hats_light)),
        (&sub, "808", VERSE, BREAK, Box::new(|bar| bass(song, bar))),
        (
            &oud,
            "Oud",
            VERSE,
            BREAK,
            Box::new(|bar| lead(song, bar, 88)),
        ),
        (&perc, "Accents", VERSE, BREAK, Box::new(accents)),
        // Hook: the hats roll, the flute and the bells sing over it.
        (
            &hat_track,
            "Hats",
            HOOK,
            BREAK,
            Box::new(move |bar| hats_rolling(rolling, bar)),
        ),
        (
            &wind,
            "Flute",
            HOOK,
            BREAK,
            Box::new(|bar| flute(song, bar)),
        ),
        (
            &bell,
            "Bells",
            HOOK,
            BREAK,
            Box::new(|bar| bells(song, bar)),
        ),
        // Break: no drums, the flute and the oud bare, the 808 back for the
        // last two bars to lead into the drop.
        (
            &sub,
            "808",
            DROP - 2,
            DROP,
            Box::new(|bar| bass_held(song, bar)),
        ),
        (
            &wind,
            "Flute",
            BREAK,
            DROP,
            Box::new(|bar| flute(song, bar)),
        ),
        (
            &oud,
            "Oud",
            BREAK,
            DROP,
            Box::new(|bar| lead(song, bar, 74)),
        ),
        // Drop: everything.
        (
            &kit,
            "Beat",
            DROP,
            OUTRO,
            Box::new(|bar| {
                let mut notes = kick(song, bar);
                notes.extend(backbeat(bar));
                notes
            }),
        ),
        (
            &hat_track,
            "Hats",
            DROP,
            OUTRO,
            Box::new(move |bar| hats_rolling(rolling, bar)),
        ),
        (&sub, "808", DROP, OUTRO, Box::new(|bar| bass(song, bar))),
        (
            &oud,
            "Oud",
            DROP,
            OUTRO,
            Box::new(|bar| lead(song, bar, 92)),
        ),
        (
            &wind,
            "Flute",
            DROP,
            OUTRO,
            Box::new(|bar| flute(song, bar)),
        ),
        (
            &bell,
            "Bells",
            DROP,
            OUTRO,
            Box::new(|bar| bells(song, bar)),
        ),
        (&perc, "Accents", DROP, OUTRO, Box::new(accents)),
        // Outro: the oud alone again, the 808 let ring on its root.
        (
            &oud,
            "Oud",
            OUTRO,
            END - 2,
            Box::new(|bar| lead(song, bar, 66)),
        ),
        (
            &sub,
            "808",
            OUTRO,
            END - 7,
            Box::new(|bar| bass_held(song, bar)),
        ),
    ];
    let note_clips: Vec<NoteClipInfo> = parts
        .iter()
        .map(|(track, name, from, to, bar)| clip(track, name, *from, *to, bar))
        .collect();

    // The cloud opens as the hook arrives, closes in the break and opens
    // wide for the drop.
    let automation = vec![TimelineAutomationInfo {
        track_id: cloud.id,
        lanes: vec![lane(
            AutomationTarget::InstrumentParam {
                param_index: granular::CUTOFF,
            },
            &[
                (INTRO, 0.45),
                (HOOK, 0.7),
                (BREAK, 0.4),
                (DROP, 0.9),
                (END, 0.3),
            ],
        )],
    }];

    let mut master = channel("Master", 0, 1.0);
    master.id = TrackId::MASTER;
    master.effects = vec![
        effect(
            EffectType::Eq,
            &[(eq::HP_ENABLED, 1.0), (eq::HP_FREQUENCY, 22.0)],
        ),
        effect(
            EffectType::Compressor,
            &[(0, -14.0), (1, 2.0), (2, 25.0), (3, 180.0), (4, 2.0)],
        ),
        effect(EffectType::Maximizer, &[(0, -6.0), (1, -1.0)]),
    ];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (VERSE, "Verse"),
        (HOOK, "Hook"),
        (BREAK, "Break"),
        (DROP, "Drop"),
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
        key: Some(song.key),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: song.name.to_string(),
        bpm: song.bpm,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![kit, hat_track, perc, sub, oud, bell, wind, cloud],
        buses: vec![drums, room, echo],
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
    for song in [&BAZAAR, &MINARET] {
        let path = std::path::Path::new(song.file);
        demo(song).save_to_file(path).expect("save demo project");
        println!("wrote {}", path.display());
    }
}
