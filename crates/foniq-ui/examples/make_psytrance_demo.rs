#![allow(clippy::expect_used, clippy::panic)]
//! Generate the Psytrance demo shipped in `assets/`: an original piece in E
//! Phrygian at 145 BPM, a rolling bass between the kicks, an acid line that
//! opens over each section and a wide pad in the break, played by the
//! built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_psytrance_demo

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
use foniq_instruments::hybrid::param as hybrid;
use foniq_instruments::synth_params::param as synth;
use foniq_instruments::wavetable_params::param as wave;
use foniq_instruments::wavetables::table;
use foniq_project::{Project, TimelineAutomationInfo, TimelineInfo};

const BPM: f64 = 145.0;

// The form, in bars.
const INTRO: u32 = 0;
const GROOVE: u32 = 16;
const ACID: u32 = 32;
const BREAK: u32 = 64;
const RISE: u32 = 80;
const DROP: u32 = 88;
const OUTRO: u32 = 120;
const END: u32 = 128;

type Bar = fn(u32) -> Vec<MidiNote>;

/// E, the root, with the Phrygian second and minor third above it.
const ROOT: u8 = 40;
const SECOND: u8 = 41;
const THIRD: u8 = 43;

fn four_on_the_floor(bar: u32) -> Vec<MidiNote> {
    // The last beat of every sixteenth bar is left out, for the bass to
    // turn alone.
    let beats = if bar % 16 == 15 { 3 } else { 4 };
    (0..beats)
        .map(|beat| note(KICK, 127, f64::from(beat), 0.25))
        .collect()
}

/// The bass rolls on the three sixteenths after each kick, turning to the
/// Phrygian second and third every fourth bar.
fn rolling(bar: u32) -> Vec<MidiNote> {
    (0..4u32)
        .flat_map(|beat| {
            let turn = bar % 4 == 3 && beat == 3;
            let pitches = if turn {
                [SECOND, SECOND, THIRD]
            } else if bar % 8 == 7 && beat == 2 {
                [ROOT, ROOT + 12, ROOT]
            } else {
                [ROOT; 3]
            };
            pitches.into_iter().enumerate().map(move |(step, pitch)| {
                let velocity = if step == 0 { 112 } else { 100 };
                note(
                    pitch,
                    velocity,
                    f64::from(beat) + 0.25 * (step as f64 + 1.0),
                    0.2,
                )
            })
        })
        .collect()
}

fn hats(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .filter(|step| step % 4 != 0)
        .map(|step| {
            let velocity = if step % 4 == 2 { 56 } else { 40 };
            note(HAT, velocity, f64::from(step) * 0.25, 0.05)
        })
        .collect();
    if bar >= GROOVE {
        notes.retain(|note| note.start_beat.fract() != 0.5);
        notes.extend((0..4).map(|beat| note(OPEN_HAT, 82, f64::from(beat) + 0.5, 0.25)));
    }
    notes
}

fn clap(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![note(CLAP, 104, 1.0, 0.2), note(CLAP, 110, 3.0, 0.2)];
    if bar % 8 == 7 {
        notes.push(note(CLAP, 70, 3.75, 0.1));
    }
    notes
}

/// The snare doubling its speed into the drop.
fn snare_roll(bar: u32) -> Vec<MidiNote> {
    let step = match bar - RISE {
        0..=3 => 0.5,
        4 | 5 => 0.25,
        _ => 0.125,
    };
    (0..(BAR / step) as u32)
        .map(|hit| {
            let velocity = (50 + (bar - RISE) * 9 + hit).min(127) as u8;
            note(SNARE, velocity, f64::from(hit) * step, step * 0.5)
        })
        .collect()
}

/// The acid line: a sixteenth sequence on the Phrygian scale, its accents
/// on the root an octave up.
fn acid(bar: u32) -> Vec<MidiNote> {
    const LINE: [u8; 16] = [
        52, 52, 64, 52, 55, 52, 53, 52, 52, 59, 52, 55, 64, 52, 53, 55,
    ];
    const TURN: [u8; 16] = [
        52, 53, 55, 52, 64, 62, 59, 55, 53, 52, 53, 55, 59, 64, 67, 65,
    ];
    let line = if bar % 4 == 3 { TURN } else { LINE };
    line.iter()
        .enumerate()
        .filter(|(step, _)| !(bar % 2 == 1 && *step == 7))
        .map(|(step, &pitch)| {
            let accent = pitch >= 64 || step % 4 == 0;
            let velocity = if accent { 120 } else { 84 };
            // Some notes slide into the next.
            let length = if step % 3 == 2 { 0.3 } else { 0.18 };
            note(pitch, velocity, step as f64 * 0.25, length)
        })
        .collect()
}

/// The acid line, sparse, for the break.
fn acid_sparse(bar: u32) -> Vec<MidiNote> {
    acid(bar)
        .into_iter()
        .filter(|note| note.start_beat.fract() == 0.0 || note.pitch >= 64)
        .collect()
}

/// An arpeggio of the scale in dotted eighths, three against the beat.
fn arp(bar: u32) -> Vec<MidiNote> {
    const NOTES: [u8; 6] = [76, 79, 83, 77, 79, 88];
    (0..6u32)
        .map(|index| {
            let pitch = NOTES[((index + bar * 6) % 6) as usize];
            note(pitch, 90, f64::from(index) * 0.75, 0.3)
        })
        .filter(|note| note.start_beat < BAR)
        .collect()
}

/// Em9 then Fmaj7(#11), four bars each.
fn pad(bar: u32) -> Vec<MidiNote> {
    if !bar.is_multiple_of(4) {
        return Vec::new();
    }
    let voicing: [u8; 4] = if bar.is_multiple_of(8) {
        [52, 55, 59, 66]
    } else {
        [53, 57, 60, 64]
    };
    voicing
        .iter()
        .map(|&pitch| note(pitch, 84, 0.0, 4.0 * BAR - 0.1))
        .collect()
}

fn rise(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(8) {
        vec![note(60, 108, 0.0, 8.0 * BAR - 0.5)]
    } else {
        Vec::new()
    }
}

/// A crash at the head of each section.
fn impact(bar: u32) -> Vec<MidiNote> {
    if [GROOVE, ACID, ACID + 16, DROP, DROP + 16].contains(&bar) {
        vec![note(CYMBAL, 118, 0.0, 4.0)]
    } else {
        Vec::new()
    }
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
        InstrumentKind::WavetableSynth => InstrumentStateInfo::WavetableSynth { params },
        InstrumentKind::HybridSynth => InstrumentStateInfo::HybridSynth {
            params,
            table: None,
        },
        other => panic!("no {other:?} in this demo"),
    });
    track
}

fn demo() -> Project {
    let mut space = channel("Space", 5, 0.7);
    space.effects.push(effect(
        EffectType::Convolution,
        &[
            (0, 3.0),
            (1, 1.6),
            (2, 0.8),
            (3, 30.0),
            (8, 300.0),
            (9, -12.0),
            (14, 1.0),
        ],
    ));
    let mut echo = channel("Echo", 6, 0.55);
    echo.effects.push(effect(
        EffectType::Echo,
        &[(3, 0.55), (4, 1.0), (13, 0.4), (15, 500.0), (16, 7000.0)],
    ));

    let mut drums = channel("Drums", 0, 0.95);
    drums.is_group = true;
    drums.effects = vec![effect(
        EffectType::Compressor,
        &[(0, -14.0), (1, 3.0), (2, 20.0), (3, 60.0), (4, 2.0)],
    )];

    // A short, punchy kick that leaves the sixteenths to the bass.
    let mut kick = drum_machine(
        "Kick",
        0,
        1.0,
        &[
            (drum::KICK_DECAY, 0.28),
            (drum::KICK_SWEEP, 0.85),
            (drum::KICK_PITCH, 52.0),
            (drum::KICK_CLICK, 0.6),
            (drum::DRIVE, 0.4),
            (drum::VOLUME_DB, -2.0),
        ],
    );
    kick.effects = vec![effect(
        EffectType::Eq,
        &[(0, 3.0), (1, 55.0), (3, -4.0), (4, 350.0)],
    )];
    let mut hat_track = drum_machine(
        "Hats",
        1,
        1.0,
        &[
            (drum::HAT_DECAY, 0.03),
            (drum::HAT_TONE, 9500.0),
            (drum::VOLUME_DB, 5.0),
        ],
    );
    hat_track.pan = 0.56;
    let mut snare = drum_machine(
        "Clap & Roll",
        7,
        0.7,
        &[
            (drum::SNARE_DECAY, 0.15),
            (drum::SNARE_SNAP, 0.8),
            (drum::SNARE_TONE, 220.0),
            (drum::VOLUME_DB, 3.0),
        ],
    );
    snare.sends = vec![(space.id, 0.2)];
    let mut crash = drum_machine(
        "Impact",
        8,
        0.4,
        &[(drum::CYMBAL_DECAY, 3.0), (drum::VOLUME_DB, -6.0)],
    );
    crash.sends = vec![(space.id, 0.4)];
    for track in [&mut kick, &mut hat_track, &mut snare] {
        track.output = Some(drums.id);
    }

    let mut bass = instrument(
        "Rolling Bass",
        InstrumentKind::SubtractiveSynth,
        3,
        1.2,
        &[
            (synth::WAVEFORM, 1.0),
            (synth::ATTACK, 0.001),
            (synth::DECAY, 0.09),
            (synth::SUSTAIN, 0.0),
            (synth::RELEASE, 0.03),
            (synth::CUTOFF, 600.0),
            (synth::RESONANCE, 1.4),
            (synth::SUB, 0.5),
            (synth::VOICE_MODE, 1.0),
            (synth::FILTER_ENV, 2.0),
            (synth::FILTER_DECAY, 0.07),
            (synth::VOLUME, 0.85),
        ],
    );
    bass.effects = vec![
        effect(EffectType::Saturator, &[(0, 5.0), (2, -3.0), (11, 0.0)]),
        ducked_by(&kick, 0.9, 60.0),
    ];

    // The acid: one saw through a resonant ladder, sliding between notes.
    let mut squelch = instrument(
        "Acid",
        InstrumentKind::HybridSynth,
        9,
        0.75,
        &[
            (hybrid::OSCILLATOR, 0.0),
            (hybrid::SHAPE, 0.0),
            (hybrid::FILTER, 0.0),
            (hybrid::CUTOFF, 700.0),
            (hybrid::RESONANCE, 0.72),
            (hybrid::CHARACTER, 0.5),
            (hybrid::FILTER_ENV, 2.5),
            (hybrid::F_DECAY, 0.14),
            (hybrid::F_SUSTAIN, 0.1),
            (hybrid::DECAY, 0.2),
            (hybrid::SUSTAIN, 0.6),
            (hybrid::RELEASE, 0.05),
            (hybrid::GLIDE, 0.04),
            (hybrid::VOICE_MODE, 2.0),
            (hybrid::VOLUME_DB, -8.0),
        ],
    );
    squelch.effects = vec![
        effect(EffectType::Drive, &[(0, 0.4), (1, 0.6)]),
        effect(EffectType::Phaser, &[(0, 0.2), (1, 0.5), (3, 0.3)]),
        effect(EffectType::Eq, &[(17, 1.0), (18, 180.0)]),
        ducked_by(&kick, 0.45, 90.0),
    ];
    squelch.pan = 0.47;
    squelch.sends = vec![(echo.id, 0.25), (space.id, 0.15)];

    let mut arpeggio = instrument(
        "Arp",
        InstrumentKind::SubtractiveSynth,
        11,
        0.4,
        &[
            (synth::WAVEFORM, 2.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 0.15),
            (synth::SUSTAIN, 0.05),
            (synth::RELEASE, 0.1),
            (synth::CUTOFF, 2600.0),
            (synth::FILTER_ENV, 1.5),
            (synth::FILTER_DECAY, 0.12),
            (synth::VOLUME, 0.5),
        ],
    );
    arpeggio.effects = vec![effect(EffectType::AutoPan, &[(0, 0.5), (1, 0.6)])];
    arpeggio.sends = vec![(echo.id, 0.45), (space.id, 0.3)];

    let mut atmosphere = instrument(
        "Pad",
        InstrumentKind::WavetableSynth,
        5,
        0.6,
        &[
            (wave::OSC_A, table::FORMANT as f32),
            (1, 0.3),
            (3, 18.0),
            (4, 5.0),
            (7, table::HARMONIC as f32),
            (8, 0.5),
            (10, 12.0),
            (11, 3.0),
            (12, 0.5),
            (wave::CUTOFF, 2400.0),
            (wave::ATTACK, 1.6),
            (wave::SUSTAIN, 0.9),
            (wave::RELEASE, 2.5),
            (wave::VOICES, 4.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    atmosphere.modulators = vec![lfo(ModShape::Triangle, ModDivision::FourBars, &[(1, 0.25)])];
    atmosphere.effects = vec![
        effect(EffectType::StereoWidener, &[(0, 1.6), (1, 200.0)]),
        ducked_by(&kick, 0.6, 150.0),
    ];
    atmosphere.sends = vec![(space.id, 0.5)];

    let mut riser = instrument(
        "Riser",
        InstrumentKind::SubtractiveSynth,
        11,
        0.45,
        &[
            (synth::WAVEFORM, 1.0),
            (synth::ATTACK, 2.0),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 0.02),
            (synth::CUTOFF, 2200.0),
            (synth::RESONANCE, 4.0),
            (synth::VOLUME, 0.35),
            (synth::NOISE, 1.0),
            (synth::FILTER_TYPE, 3.0),
        ],
    );
    riser.effects = vec![effect(EffectType::Flanger, &[(0, 0.2), (3, 0.6)])];
    riser.sends = vec![(space.id, 0.35)];

    let parts: &[(&TrackInfo, &str, u32, u32, Bar)] = &[
        // Intro: the kick and the hats.
        (&kick, "Kick", INTRO, BREAK, four_on_the_floor),
        (&hat_track, "Hats", INTRO + 8, BREAK, hats),
        (&crash, "Impact", GROOVE, BREAK, impact),
        // Groove: the bass rolls in, with the claps.
        (&bass, "Bass", GROOVE, BREAK, rolling),
        (&snare, "Clap", GROOVE, BREAK, clap),
        // Acid: the line comes and opens.
        (&squelch, "Acid", ACID, BREAK, acid),
        (&arpeggio, "Arp", ACID + 16, BREAK, arp),
        // Break: the pad, the acid alone and sparse.
        (&atmosphere, "Pad", BREAK, DROP, pad),
        (&squelch, "Acid", BREAK + 8, RISE, acid_sparse),
        (&arpeggio, "Arp", BREAK, RISE, arp),
        // Rise: the snare and the noise climb, the acid back in full.
        (&snare, "Roll", RISE, DROP, snare_roll),
        (&riser, "Rise", RISE, DROP, rise),
        (&squelch, "Acid", RISE, DROP, acid),
        // Drop: everything, the pad held over it.
        (&kick, "Kick", DROP, END, four_on_the_floor),
        (&hat_track, "Hats", DROP, END, hats),
        (&crash, "Impact", DROP, OUTRO, impact),
        (&bass, "Bass", DROP, OUTRO, rolling),
        (&snare, "Clap", DROP, OUTRO, clap),
        (&squelch, "Acid", DROP, OUTRO, acid),
        (&arpeggio, "Arp", DROP + 8, OUTRO, arp),
        (&atmosphere, "Pad", DROP + 16, OUTRO, pad),
    ];
    let note_clips: Vec<NoteClipInfo> = parts
        .iter()
        .map(|&(track, name, from, to, bar)| clip(track, name, from, to, bar))
        .collect();

    // The acid's filter opens over each section and closes in the break.
    // A cutoff lane runs linearly from 20 Hz to 20 kHz.
    let hz = |hz: f32| (hz - 20.0) / 19_980.0;
    let automation = vec![
        TimelineAutomationInfo {
            track_id: squelch.id,
            lanes: vec![
                lane(
                    AutomationTarget::InstrumentParam {
                        param_index: hybrid::CUTOFF,
                    },
                    &[
                        (ACID, hz(350.0)),
                        (ACID + 16, hz(1800.0)),
                        (BREAK - 1, hz(3200.0)),
                        (BREAK, hz(500.0)),
                        (RISE, hz(900.0)),
                        (DROP, hz(1400.0)),
                        (OUTRO - 8, hz(4200.0)),
                        (OUTRO, hz(600.0)),
                    ],
                ),
                lane(
                    AutomationTarget::InstrumentParam {
                        param_index: hybrid::RESONANCE,
                    },
                    &[(ACID, 0.6), (BREAK, 0.8), (DROP, 0.7), (OUTRO, 0.85)],
                ),
            ],
        },
        TimelineAutomationInfo {
            track_id: atmosphere.id,
            lanes: vec![lane(
                AutomationTarget::InstrumentParam {
                    param_index: wave::CUTOFF,
                },
                &[(BREAK, hz(500.0)), (RISE, hz(4000.0)), (OUTRO, hz(1500.0))],
            )],
        },
    ];

    let mut master = channel("Master", 0, 1.0);
    master.id = TrackId::MASTER;
    master.effects = vec![
        effect(
            EffectType::Compressor,
            &[
                (0, -12.0),
                (1, 2.0),
                (2, 25.0),
                (3, 100.0),
                (4, 1.0),
                (7, 1.0),
            ],
        ),
        effect(EffectType::Maximizer, &[(0, -8.0), (1, -1.0)]),
    ];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (GROOVE, "Groove"),
        (ACID, "Acid"),
        (BREAK, "Break"),
        (RISE, "Rise"),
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
        key: Some(Scale {
            root: 4,
            kind: ScaleKind::Phrygian,
        }),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: "Fractal Bloom".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![
            kick, hat_track, snare, crash, bass, squelch, arpeggio, atmosphere, riser,
        ],
        buses: vec![drums, space, echo],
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
    let path = std::path::Path::new("assets/demo-psytrance.foniq");
    demo().save_to_file(path).expect("save demo project");
    println!("wrote {}", path.display());
}
