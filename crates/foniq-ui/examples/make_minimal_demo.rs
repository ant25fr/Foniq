#![allow(clippy::expect_used, clippy::panic)]
//! Generate the Minimal demo shipped in `assets/`: an original piece in A
//! minor at 124 BPM, a dry kick under rims, a short bass on the off-beats, a
//! dub chord thrown into an echo and small blips that never repeat the same
//! way twice, played by the built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_minimal_demo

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
use foniq_instruments::mallets::param as mallet;
use foniq_instruments::synth_params::param as synth;
use foniq_project::{Project, TimelineAutomationInfo, TimelineInfo};

const BPM: f64 = 124.0;

// The form, in bars.
const INTRO: u32 = 0;
const GROOVE: u32 = 16;
const STAB: u32 = 32;
const BREAK: u32 = 48;
const MAIN: u32 = 56;
const OUTRO: u32 = 88;
const END: u32 = 96;

type Bar = fn(u32) -> Vec<MidiNote>;

/// A small, fixed scramble of a bar and a step: the same song every time,
/// never quite the same bar twice.
fn chance(bar: u32, step: u32) -> u32 {
    let mut x = bar.wrapping_mul(0x9E37_79B9) ^ step.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x % 100
}

fn kick(_bar: u32) -> Vec<MidiNote> {
    (0..4)
        .map(|beat| note(KICK, 124, f64::from(beat), 0.2))
        .collect()
}

/// Closed hats on the off-beats, a sixteenth shaker under them.
fn hats(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..4)
        .map(|beat| note(HAT, 92, f64::from(beat) + 0.5, 0.08))
        .collect();
    if bar >= GROOVE {
        notes.extend((0..16).filter(|step| step % 2 == 1).map(|step| {
            note(
                HAT,
                34 + (chance(bar, step) % 16) as u8,
                f64::from(step) * 0.25,
                0.04,
            )
        }));
    }
    notes
}

/// Rim shots on a syncopated grid, one moving each bar.
fn rims(bar: u32) -> Vec<MidiNote> {
    let mut steps = vec![3, 6, 14];
    steps.push([10, 11, 12, 9][(bar % 4) as usize]);
    steps
        .into_iter()
        .map(|step| {
            note(
                SNARE,
                70 + (chance(bar, step) % 30) as u8,
                f64::from(step) * 0.25,
                0.08,
            )
        })
        .collect()
}

fn clap(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![note(CLAP, 76, 1.0, 0.2), note(CLAP, 80, 3.0, 0.2)];
    if bar % 8 == 7 {
        notes.push(note(OPEN_HAT, 60, 3.5, 0.4));
    }
    notes
}

/// Two toms answering each other in the main part.
fn toms(bar: u32) -> Vec<MidiNote> {
    [(5, 45), (7, 50), (13, 45)]
        .into_iter()
        .filter(|&(step, _)| chance(bar, step) < 70)
        .map(|(step, pitch)| note(pitch, 72, f64::from(step) * 0.25, 0.2))
        .collect()
}

/// The bass on the last sixteenth of each beat and the off-beat of two, the
/// root mostly, the seventh now and then.
fn bass(bar: u32) -> Vec<MidiNote> {
    const ROOT: u8 = 33;
    let mut notes: Vec<MidiNote> = (0..4)
        .map(|beat| note(ROOT, 110, f64::from(beat) + 0.75, 0.18))
        .collect();
    notes.push(note(ROOT + 12, 92, 1.5, 0.12));
    if bar % 4 == 3 {
        notes.push(note(ROOT + 10, 96, 3.25, 0.12));
    }
    notes
}

/// The dub chord, Am7 then Am9 without its third, on the off-beat of one
/// and three of every other bar.
fn stab(bar: u32) -> Vec<MidiNote> {
    let voicing: &[u8] = if bar % 4 < 2 {
        &[57, 60, 64, 67]
    } else {
        &[57, 59, 64, 67]
    };
    let starts: &[f64] = if bar.is_multiple_of(2) {
        &[0.75, 2.5]
    } else {
        &[1.75]
    };
    starts
        .iter()
        .flat_map(|&start| {
            voicing
                .iter()
                .map(move |&pitch| note(pitch, 96, start, 0.16))
        })
        .collect()
}

/// Blips from the A minor pentatonic, a few each bar, never in the same
/// places.
fn blips(bar: u32) -> Vec<MidiNote> {
    const NOTES: [u8; 6] = [81, 84, 86, 88, 91, 93];
    (0..16)
        .filter(|&step| chance(bar, step) < 22)
        .map(|step| {
            let pitch = NOTES[(chance(step, bar) % 6) as usize];
            note(
                pitch,
                70 + (chance(bar + 7, step) % 40) as u8,
                f64::from(step) * 0.25,
                0.1,
            )
        })
        .collect()
}

fn swell(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(8) {
        vec![note(69, 92, 0.0, 8.0 * BAR - 0.5)]
    } else {
        Vec::new()
    }
}

/// A cymbal at the head of each section.
fn cymbal(bar: u32) -> Vec<MidiNote> {
    if [GROOVE, STAB, MAIN, MAIN + 16].contains(&bar) {
        vec![note(CYMBAL, 90, 0.0, 4.0)]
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
        InstrumentKind::FmSynth => InstrumentStateInfo::FmSynth { params },
        InstrumentKind::Mallets => InstrumentStateInfo::Mallets { params },
        other => panic!("no {other:?} in this demo"),
    });
    track
}

fn demo() -> Project {
    let mut space = channel("Space", 5, 0.6);
    space.effects.push(effect(
        EffectType::Convolution,
        &[
            (0, 2.0),
            (1, 1.2),
            (2, 0.6),
            (3, 20.0),
            (8, 250.0),
            (9, -12.0),
            (14, 1.0),
        ],
    ));
    // The dub echo: long, dark, feeding back.
    let mut dub = channel("Dub Echo", 6, 0.7);
    dub.effects = vec![
        effect(
            EffectType::Echo,
            &[
                (3, 0.7),
                (4, 1.0),
                (7, 0.35),
                (12, 0.3),
                (13, 0.5),
                (15, 250.0),
                (16, 3000.0),
            ],
        ),
        effect(EffectType::Reverb, &[(0, 0.6), (2, 0.25)]),
    ];

    let mut drums = channel("Drums", 0, 0.9);
    drums.is_group = true;
    drums.effects = vec![
        effect(
            EffectType::Compressor,
            &[(0, -16.0), (1, 3.0), (2, 15.0), (3, 80.0), (4, 2.0)],
        ),
        effect(EffectType::Saturator, &[(0, 2.0), (2, -1.0), (11, 0.0)]),
    ];

    let mut kick_track = drum_machine(
        "Kick",
        0,
        1.0,
        &[
            (drum::KICK_DECAY, 0.35),
            (drum::KICK_SWEEP, 0.45),
            (drum::KICK_PITCH, 47.0),
            (drum::KICK_CLICK, 0.25),
            (drum::DRIVE, 0.2),
            (drum::VOLUME_DB, -2.0),
        ],
    );
    kick_track.effects = vec![effect(
        EffectType::Eq,
        &[(0, 2.5), (1, 60.0), (3, -3.0), (4, 300.0)],
    )];
    let mut hat_track = drum_machine(
        "Hats",
        1,
        0.8,
        &[
            (drum::HAT_DECAY, 0.025),
            (drum::HAT_TONE, 10_500.0),
            (drum::VOLUME_DB, 5.0),
        ],
    );
    hat_track.pan = 0.6;
    let mut rim = drum_machine(
        "Rims",
        7,
        0.55,
        &[
            (drum::TUNE, 9.0),
            (drum::SNARE_DECAY, 0.05),
            (drum::SNARE_SNAP, 0.95),
            (drum::SNARE_TONE, 300.0),
            (drum::VOLUME_DB, 0.0),
        ],
    );
    rim.pan = 0.4;
    rim.sends = vec![(dub.id, 0.12)];
    let mut clap_track = drum_machine(
        "Clap",
        7,
        0.6,
        &[(drum::VOLUME_DB, 2.0), (drum::CYMBAL_DECAY, 2.5)],
    );
    clap_track.sends = vec![(space.id, 0.3)];
    let mut tom_track = drum_machine(
        "Toms",
        8,
        0.6,
        &[(drum::TUNE, -5.0), (drum::TOM_DECAY, 0.2)],
    );
    tom_track.pan = 0.55;
    tom_track.sends = vec![(dub.id, 0.2)];
    for track in [
        &mut kick_track,
        &mut hat_track,
        &mut rim,
        &mut clap_track,
        &mut tom_track,
    ] {
        track.output = Some(drums.id);
    }

    let mut bass_track = instrument(
        "Bass",
        InstrumentKind::SubtractiveSynth,
        3,
        1.3,
        &[
            (synth::WAVEFORM, 0.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 0.12),
            (synth::SUSTAIN, 0.2),
            (synth::RELEASE, 0.05),
            (synth::CUTOFF, 400.0),
            (synth::RESONANCE, 1.5),
            (synth::WAVEFORM_2, 1.0),
            (synth::LEVEL_2, 0.25),
            (synth::FILTER_ENV, 1.5),
            (synth::FILTER_DECAY, 0.08),
            (synth::VOICE_MODE, 1.0),
            (synth::VOLUME, 0.85),
        ],
    );
    bass_track.effects = vec![ducked_by(&kick_track, 0.6, 80.0)];

    let mut chord = instrument(
        "Dub Chord",
        InstrumentKind::SubtractiveSynth,
        9,
        0.55,
        &[
            (synth::WAVEFORM, 1.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 0.2),
            (synth::SUSTAIN, 0.1),
            (synth::RELEASE, 0.15),
            (synth::CUTOFF, 1200.0),
            (synth::RESONANCE, 2.0),
            (synth::WAVEFORM_2, 1.0),
            (synth::DETUNE_2, 0.1),
            (synth::LEVEL_2, 0.8),
            (synth::FILTER_ENV, 1.0),
            (synth::FILTER_DECAY, 0.15),
            (synth::VOLUME, 0.55),
        ],
    );
    // The cutoff breathes over two bars.
    chord.modulators = vec![lfo(
        ModShape::Sine,
        ModDivision::TwoBars,
        &[(synth::CUTOFF, 0.05)],
    )];
    chord.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 250.0)]),
        ducked_by(&kick_track, 0.5, 120.0),
    ];
    chord.sends = vec![(dub.id, 0.55), (space.id, 0.15)];

    let mut blip = instrument(
        "Blips",
        InstrumentKind::FmSynth,
        11,
        0.5,
        &[
            (fm::of(0, op::DECAY), 0.12),
            (fm::of(0, op::SUSTAIN), 0.0),
            (fm::of(0, op::RELEASE), 0.1),
            (fm::of(1, op::RATIO), 2.0),
            (fm::of(1, op::LEVEL), -8.0),
            (fm::of(1, op::DECAY), 0.05),
            (fm::of(1, op::SUSTAIN), 0.0),
            (fm::VOLUME_DB, -8.0),
        ],
    );
    blip.effects = vec![effect(EffectType::AutoPan, &[(0, 0.3), (1, 0.8)])];
    blip.sends = vec![(dub.id, 0.35), (space.id, 0.2)];

    let mut bowl = instrument(
        "Swell",
        InstrumentKind::Mallets,
        5,
        0.7,
        &[
            (mallet::TYPE, 3.0),
            (mallet::HARDNESS, 0.15),
            (mallet::DECAY, 9.0),
            (mallet::WIDTH, 0.8),
            (mallet::VOLUME_DB, -6.0),
        ],
    );
    bowl.sends = vec![(space.id, 0.6)];
    let mut crash = drum_machine(
        "Cymbal",
        8,
        0.35,
        &[(drum::CYMBAL_DECAY, 3.5), (drum::VOLUME_DB, -6.0)],
    );
    crash.sends = vec![(space.id, 0.4)];

    let parts: &[(&TrackInfo, &str, u32, u32, Bar)] = &[
        // Intro: the kick, then the hats.
        (&kick_track, "Kick", INTRO, BREAK, kick),
        (&hat_track, "Hats", INTRO + 8, BREAK, hats),
        // Groove: the bass, the rims and the claps.
        (&bass_track, "Bass", GROOVE, BREAK, bass),
        (&rim, "Rims", GROOVE, BREAK, rims),
        (&clap_track, "Clap", GROOVE + 8, BREAK, clap),
        (&crash, "Cymbal", GROOVE, BREAK, cymbal),
        // Stab: the dub chord thrown into the echo.
        (&chord, "Stab", STAB, BREAK, stab),
        // Break: the chord, the blips and a swell, no kick.
        (&chord, "Stab", BREAK, MAIN, stab),
        (&blip, "Blips", BREAK, OUTRO, blips),
        (&bowl, "Swell", BREAK, MAIN, swell),
        (&hat_track, "Hats", BREAK + 4, MAIN, hats),
        // Main: everything, the toms answering.
        (&kick_track, "Kick", MAIN, END, kick),
        (&hat_track, "Hats", MAIN, END, hats),
        (&bass_track, "Bass", MAIN, OUTRO, bass),
        (&rim, "Rims", MAIN, OUTRO, rims),
        (&clap_track, "Clap", MAIN, OUTRO, clap),
        (&tom_track, "Toms", MAIN + 8, OUTRO, toms),
        (&chord, "Stab", MAIN, OUTRO, stab),
        (&crash, "Cymbal", MAIN, OUTRO, cymbal),
        (&bowl, "Swell", OUTRO, END, swell),
    ];
    let note_clips: Vec<NoteClipInfo> = parts
        .iter()
        .map(|&(track, name, from, to, bar)| clip(track, name, from, to, bar))
        .collect();

    // The chord opens slowly over the whole piece, darker in the break; its
    // send to the echo rises in the main part.
    // A cutoff lane runs linearly from 20 Hz to 20 kHz.
    let hz = |hz: f32| (hz - 20.0) / 19_980.0;
    let automation = vec![
        TimelineAutomationInfo {
            track_id: chord.id,
            lanes: vec![
                lane(
                    AutomationTarget::InstrumentParam {
                        param_index: synth::CUTOFF,
                    },
                    &[
                        (STAB, hz(500.0)),
                        (BREAK, hz(1800.0)),
                        (MAIN, hz(700.0)),
                        (OUTRO, hz(3000.0)),
                    ],
                ),
                lane(
                    AutomationTarget::Send { bus_id: dub.id },
                    &[(STAB, 0.45), (BREAK, 0.75), (MAIN, 0.4), (OUTRO, 0.7)],
                ),
            ],
        },
        TimelineAutomationInfo {
            track_id: bass_track.id,
            lanes: vec![lane(
                AutomationTarget::InstrumentParam {
                    param_index: synth::CUTOFF,
                },
                &[
                    (GROOVE, hz(250.0)),
                    (BREAK, hz(600.0)),
                    (MAIN, hz(350.0)),
                    (OUTRO, hz(800.0)),
                ],
            )],
        },
    ];

    let mut master = channel("Master", 0, 1.0);
    master.id = TrackId::MASTER;
    master.effects = vec![
        effect(
            EffectType::Compressor,
            &[(0, -14.0), (1, 2.0), (2, 30.0), (3, 150.0), (4, 1.5)],
        ),
        effect(EffectType::Maximizer, &[(0, -6.0), (1, -1.0)]),
    ];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (GROOVE, "Groove"),
        (STAB, "Stab"),
        (BREAK, "Break"),
        (MAIN, "Main"),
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
            root: 9,
            kind: ScaleKind::Minor,
        }),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: "Quiet Machinery".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![
            kick_track, hat_track, rim, clap_track, tom_track, crash, bass_track, chord, blip, bowl,
        ],
        buses: vec![drums, space, dub],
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
    let path = std::path::Path::new("assets/demo-minimal.foniq");
    demo().save_to_file(path).expect("save demo project");
    println!("wrote {}", path.display());
}
