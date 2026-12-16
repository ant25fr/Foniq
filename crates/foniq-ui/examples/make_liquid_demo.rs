#![allow(clippy::expect_used)]
//! Generate the second Drum and Bass demo shipped in `assets/`: an original,
//! bright and anthemic piece played by the built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_liquid_demo

mod demo_kit;

use demo_kit::*;
use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::{InstrumentKind, MidiNote};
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
const DROP_1: u32 = 32;
const BREAK: u32 = 64;
const RISE: u32 = 80;
const DROP_2: u32 = 88;
const OUTRO: u32 = 120;
const END: u32 = 128;

/// One chord for each bar of the four-bar loop: Am7, Fmaj7, Cadd9, G6.
const CHORDS: [[u8; 4]; 4] = [
    [57, 60, 64, 67],
    [53, 57, 60, 64],
    [55, 60, 62, 64],
    [55, 59, 62, 64],
];
/// The roots under those chords: A, F, C, G.
const ROOTS: [u8; 4] = [33, 29, 36, 31];

fn two_step_bar(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(KICK, 127, 0.0, 0.25),
        note(SNARE, 126, 1.0, 0.25),
        note(CLAP, 90, 1.0, 0.25),
        note(KICK, 116, 2.5, 0.25),
        note(SNARE, 127, 3.0, 0.25),
        note(CLAP, 94, 3.0, 0.25),
    ];
    match bar % 8 {
        3 => notes.push(note(SNARE, 46, 2.25, 0.1)),
        7 => notes.extend([note(SNARE, 54, 3.5, 0.1), note(SNARE, 72, 3.75, 0.1)]),
        _ => {}
    }
    notes
}

fn hats_bar(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .map(|step| {
            let velocity = [70, 38, 104, 48][step % 4];
            note(HAT, velocity, step as f64 * 0.25, 0.12)
        })
        .collect();
    if bar % 2 == 1 {
        notes[10] = note(OPEN_HAT, 76, 2.5, 0.4);
    }
    notes
}

/// A snare roll doubling its speed twice before the bar `drop`.
fn roll_bar(drop: u32) -> impl Fn(u32) -> Vec<MidiNote> {
    move |bar| {
        let step = match drop - bar {
            1 => 0.25,
            2 | 3 => 0.5,
            _ => 1.0,
        };
        let hits = (BAR / step) as u32;
        (0..hits)
            .map(|hit| {
                let velocity = 50 + (hit * 65 / hits) as u8;
                note(SNARE, velocity, f64::from(hit) * step, step * 0.5)
            })
            .collect()
    }
}

/// The root of the bar's chord, pushed ahead of the second kick.
fn sub_bar(bar: u32) -> Vec<MidiNote> {
    let root = ROOTS[bar as usize % 4];
    vec![
        note(root, 112, 0.0, 1.4),
        note(root, 104, 1.5, 0.9),
        note(root, 112, 2.5, 1.4),
    ]
}

fn mid_bass_bar(bar: u32) -> Vec<MidiNote> {
    let root = ROOTS[bar as usize % 4] + 12;
    [0.0, 0.5, 1.5, 2.0, 2.5, 3.5]
        .iter()
        .enumerate()
        .map(|(index, &start)| {
            let octave = if index == 5 { 12 } else { 0 };
            note(root + octave, 104, start, 0.4)
        })
        .collect()
}

/// Syncopated stabs of the whole chord, one octave up.
fn chord_stabs_bar(bar: u32) -> Vec<MidiNote> {
    [
        (0.0, 0.6),
        (0.75, 0.6),
        (1.5, 0.35),
        (2.5, 0.6),
        (3.25, 0.6),
    ]
    .iter()
    .flat_map(|&(start, length)| {
        CHORDS[bar as usize % 4]
            .iter()
            .map(move |&pitch| note(pitch + 12, 96, start, length))
    })
    .collect()
}

fn held_chord_bar(bar: u32) -> Vec<MidiNote> {
    CHORDS[bar as usize % 4]
        .iter()
        .map(|&pitch| note(pitch, 82, 0.0, BAR - 0.1))
        .collect()
}

/// The eight-bar hook as `(pitch, start, length)` within each bar.
fn hook(bar: u32) -> &'static [(u8, f64, f64)] {
    match bar % 8 {
        0 => &[
            (76, 0.0, 1.5),
            (74, 1.5, 0.5),
            (72, 2.0, 1.0),
            (69, 3.0, 1.0),
        ],
        1 => &[(72, 0.0, 2.5), (74, 2.5, 0.5), (76, 3.0, 1.0)],
        2 => &[(79, 0.0, 1.5), (76, 1.5, 1.0), (74, 2.5, 1.5)],
        3 => &[(74, 0.0, 3.0), (71, 3.0, 0.5), (72, 3.5, 0.5)],
        4 => &[(76, 0.0, 1.5), (79, 1.5, 0.5), (81, 2.0, 2.0)],
        5 => &[(81, 0.0, 1.0), (79, 1.0, 0.5), (76, 1.5, 2.5)],
        6 => &[(79, 0.0, 1.5), (84, 1.5, 1.0), (83, 2.5, 1.5)],
        _ => &[(83, 0.0, 1.5), (79, 1.5, 1.0), (74, 2.5, 1.5)],
    }
}

fn lead_bar(bar: u32) -> Vec<MidiNote> {
    hook(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch, 108, start, length * 0.95))
        .collect()
}

/// Sixteenths climbing through the bar's chord.
fn arp_bar(bar: u32) -> Vec<MidiNote> {
    let chord = CHORDS[bar as usize % 4];
    (0..16)
        .map(|step| {
            let pitch = chord[step % 4] + 12 + 12 * u8::from(step % 8 >= 4);
            let velocity = if step % 4 == 0 { 92 } else { 62 };
            note(pitch, velocity, step as f64 * 0.25, 0.18)
        })
        .collect()
}

fn synth_track(name: &str, color: u8, gain: f32, edits: &[(usize, f32)]) -> TrackInfo {
    let mut track = midi_track(name, InstrumentKind::SubtractiveSynth, color, gain);
    track.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: values(synth_params::SYNTH_PARAMS, edits),
    });
    track
}

/// A wavetable track playing two detuned saws through a low-pass filter.
fn saw_track(name: &str, color: u8, gain: f32, edits: &[(usize, f32)]) -> TrackInfo {
    let saw = table::BASIC_SHAPES as f32;
    let mut all = vec![
        (wave::OSC_A, saw),
        (1, 0.66),
        (3, 24.0),
        (4, 5.0),
        (5, 0.85),
        (wave::FILTER_TYPE, 1.0),
        (wave::SUSTAIN, 0.9),
        (7, saw),
        (8, 0.66),
        (10, 16.0),
        (11, 3.0),
        (12, 0.6),
    ];
    all.extend_from_slice(edits);
    let mut track = midi_track(name, InstrumentKind::WavetableSynth, color, gain);
    track.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(InstrumentKind::WavetableSynth, &all),
    });
    track
}

fn demo() -> Project {
    // Returns and groups.
    let mut hall = channel("Wide Hall", 5, 0.8);
    hall.effects.push(effect(
        EffectType::Reverb,
        &[
            (0, 0.82),
            (1, 0.4),
            (2, 1.0),
            (3, 22.0),
            (7, 280.0),
            (8, 9000.0),
        ],
    ));
    let mut echoes = channel("Echo", 6, 0.7);
    echoes.effects.push(effect(
        EffectType::Echo,
        &[(3, 0.46), (4, 1.0), (15, 350.0), (16, 6500.0)],
    ));

    let mut drums = channel("Drums", 0, 0.92);
    drums.is_group = true;
    let drum_filter = effect(EffectType::Filter, &[(0, 20_000.0), (3, 1.0)]);
    let drum_filter_id = drum_filter.id;
    drums.effects = vec![
        drum_filter,
        effect(
            EffectType::Compressor,
            &[(0, -16.0), (1, 3.0), (2, 20.0), (3, 70.0), (4, 3.0)],
        ),
        effect(EffectType::Saturator, &[(0, 3.0), (2, -2.0), (11, 0.0)]),
    ];
    let mut music = channel("Music", 3, 0.9);
    music.is_group = true;

    // Drums.
    let mut kick_snare = drum_machine(
        "Kick & Snare",
        0,
        0.95,
        &[
            (drum::TUNE, 2.0),
            (drum::KICK_DECAY, 0.24),
            (drum::KICK_SWEEP, 0.6),
            (drum::SNARE_DECAY, 0.24),
            (drum::SNARE_SNAP, 0.72),
            (drum::DRIVE, 0.34),
            (drum::VOLUME_DB, -4.0),
        ],
    );
    kick_snare.effects = vec![effect(
        EffectType::Eq,
        &[
            (0, 2.0),
            (1, 60.0),
            (3, -3.0),
            (4, 420.0),
            (6, 3.5),
            (7, 4000.0),
            (9, 2.0),
        ],
    )];
    let mut hats = drum_machine(
        "Hats",
        1,
        1.0,
        &[
            (drum::TUNE, 4.0),
            (drum::HAT_DECAY, 0.06),
            (drum::VOLUME_DB, 1.0),
        ],
    );
    hats.pan = 0.55;
    hats.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 800.0), (9, 3.0)])];
    let mut crash = drum_machine(
        "Crash",
        8,
        0.45,
        &[(drum::CYMBAL_DECAY, 2.6), (drum::VOLUME_DB, -5.0)],
    );
    crash.sends = vec![(hall.id, 0.35)];
    for track in [&mut kick_snare, &mut hats, &mut crash] {
        track.output = Some(drums.id);
    }

    // Bass.
    let mut sub = synth_track(
        "Sub",
        2,
        0.58,
        &[
            (synth::WAVEFORM, 0.0),
            (synth::ATTACK, 0.006),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 0.05),
            (synth::CUTOFF, 400.0),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 35.0),
            (synth::VOLUME, 0.75),
        ],
    );
    sub.effects = vec![ducked_by(&kick_snare, 0.9, 110.0)];
    let mut mid_bass = saw_track(
        "Mid Bass",
        3,
        0.5,
        &[
            (wave::CUTOFF, 900.0),
            (wave::RESONANCE, 0.28),
            (wave::DRIVE, 0.4),
            (wave::ATTACK, 0.006),
            (wave::RELEASE, 0.08),
            (wave::VOICES, 1.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    mid_bass.modulators = vec![lfo(
        ModShape::Triangle,
        ModDivision::Half,
        &[(wave::CUTOFF, 0.08)],
    )];
    mid_bass.effects = vec![
        effect(EffectType::Saturator, &[(0, 7.0), (2, -5.0), (11, 0.0)]),
        effect(EffectType::Eq, &[(17, 1.0), (18, 120.0)]),
        ducked_by(&kick_snare, 0.75, 130.0),
    ];

    // Chords, hook and decorations.
    let mut stabs = saw_track(
        "Super Chords",
        4,
        0.42,
        &[
            (wave::CUTOFF, 5200.0),
            (wave::ATTACK, 0.008),
            (wave::RELEASE, 0.18),
            (wave::OUTPUT_DB, -10.0),
        ],
    );
    stabs.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 220.0), (9, 2.0)]),
        effect(EffectType::StereoWidener, &[(0, 1.5), (1, 200.0)]),
        ducked_by(&kick_snare, 0.65, 150.0),
    ];
    stabs.sends = vec![(hall.id, 0.25)];

    let mut pad = saw_track(
        "Sky Pad",
        5,
        0.4,
        &[
            (wave::CUTOFF, 2000.0),
            (wave::ATTACK, 0.5),
            (wave::RELEASE, 1.2),
            (wave::OUTPUT_DB, -12.0),
        ],
    );
    pad.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 200.0)]),
        ducked_by(&kick_snare, 0.45, 180.0),
    ];
    pad.sends = vec![(hall.id, 0.5)];

    let mut lead = saw_track(
        "Hook Lead",
        6,
        0.4,
        &[
            (wave::CUTOFF, 6500.0),
            (wave::ATTACK, 0.012),
            (wave::RELEASE, 0.25),
            (wave::OUTPUT_DB, -9.0),
        ],
    );
    lead.effects = vec![
        effect(
            EffectType::Eq,
            &[(17, 1.0), (18, 300.0), (6, 2.0), (7, 2800.0)],
        ),
        ducked_by(&kick_snare, 0.35, 120.0),
    ];
    lead.sends = vec![(hall.id, 0.3), (echoes.id, 0.3)];

    let mut keys = midi_track("Glass Keys", InstrumentKind::FmSynth, 7, 0.4);
    keys.native_instrument = Some(InstrumentStateInfo::FmSynth {
        params: instrument_values(
            InstrumentKind::FmSynth,
            &[
                (6, 0.22),
                (7, 0.0),
                (8, 0.5),
                (9, 2.0),
                (11, -12.0),
                (15, 0.12),
                (16, 0.0),
                (fm::BRIGHTNESS, 0.42),
                (45, -7.0),
            ],
        ),
    });
    keys.sends = vec![(hall.id, 0.35), (echoes.id, 0.35)];

    let mut arp = synth_track(
        "Pluck Arp",
        9,
        0.28,
        &[
            (synth::WAVEFORM, 2.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 0.12),
            (synth::SUSTAIN, 0.0),
            (synth::RELEASE, 0.1),
            (synth::CUTOFF, 3500.0),
            (synth::VOLUME, 0.4),
        ],
    );
    arp.pan = 0.42;
    arp.sends = vec![(echoes.id, 0.35), (hall.id, 0.2)];

    let mut riser = synth_track(
        "Riser",
        10,
        0.4,
        &[
            (synth::WAVEFORM, 1.0),
            (synth::ATTACK, 2.0),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 0.05),
            (synth::CUTOFF, 300.0),
            (synth::RESONANCE, 4.0),
            (synth::VOLUME, 0.35),
            (synth::NOISE, 1.0),
            (synth::FILTER_TYPE, 3.0),
        ],
    );
    riser.sends = vec![(hall.id, 0.4)];

    for track in [&mut sub, &mut mid_bass, &mut stabs, &mut pad, &mut lead] {
        track.output = Some(music.id);
    }

    // Arrangement.
    let mut note_clips = vec![
        clip(&kick_snare, "Roll", DROP_1 - 8, DROP_1, roll_bar(DROP_1)),
        clip(&kick_snare, "Two Step", DROP_1, BREAK, two_step_bar),
        clip(&kick_snare, "Roll", RISE, DROP_2, roll_bar(DROP_2)),
        clip(&kick_snare, "Two Step", DROP_2, OUTRO + 4, two_step_bar),
        clip(&hats, "Soft Hats", BUILD, DROP_1 - 8, hats_bar),
        clip(&hats, "Rollers", DROP_1, BREAK, hats_bar),
        clip(&hats, "Rollers", DROP_2, END, hats_bar),
        clip(&sub, "Sub", DROP_1, BREAK, sub_bar),
        clip(&sub, "Sub", DROP_2, OUTRO, sub_bar),
        clip(&mid_bass, "Drive", DROP_1, BREAK, mid_bass_bar),
        clip(&mid_bass, "Drive", DROP_2, OUTRO, mid_bass_bar),
        clip(&stabs, "Stabs", DROP_1, BREAK, chord_stabs_bar),
        clip(&stabs, "Stabs", DROP_2, OUTRO, chord_stabs_bar),
        clip(&pad, "Chords", INTRO, DROP_1, held_chord_bar),
        clip(&pad, "Chords", BREAK, DROP_2, held_chord_bar),
        clip(&pad, "Chords", OUTRO, END, held_chord_bar),
        clip(&keys, "Hook Preview", INTRO + 8, DROP_1 - 8, lead_bar),
        clip(&keys, "Hook Alone", BREAK, RISE, lead_bar),
        clip(&lead, "Hook Rising", DROP_1 - 8, DROP_1, lead_bar),
        clip(&lead, "Hook", DROP_1, BREAK, lead_bar),
        clip(&lead, "Hook Rising", RISE, DROP_2, lead_bar),
        clip(&lead, "Hook", DROP_2, OUTRO, lead_bar),
        clip(&arp, "Arp", INTRO, DROP_1, arp_bar),
        clip(&arp, "Arp", DROP_1 + 16, BREAK, arp_bar),
        clip(&arp, "Arp", BREAK + 8, DROP_2, arp_bar),
        clip(&arp, "Arp", DROP_2, END, arp_bar),
    ];
    for (from, to) in [(DROP_1 - 8, DROP_1), (RISE, DROP_2)] {
        note_clips.push(clip(&riser, "Rise", from, to, move |bar| {
            if bar == from {
                vec![note(69, 100, 0.0, beat(to - from) - 0.05)]
            } else {
                Vec::new()
            }
        }));
    }
    for at in [DROP_1, DROP_1 + 16, BREAK, DROP_2, DROP_2 + 16, OUTRO] {
        note_clips.push(clip(&crash, "Impact", at, at + 2, move |bar| {
            if bar == at {
                vec![note(CYMBAL, 112, 0.0, 4.0)]
            } else {
                Vec::new()
            }
        }));
    }

    // Automation: the intro and the rises open the filters.
    // A cutoff lane runs linearly from 20 Hz to 20 kHz.
    let hz = |hz: f32| (hz - 20.0) / 19_980.0;
    let wave_cutoff = AutomationTarget::InstrumentParam {
        param_index: wave::CUTOFF,
    };
    let synth_cutoff = AutomationTarget::InstrumentParam {
        param_index: synth::CUTOFF,
    };
    let automation = vec![
        TimelineAutomationInfo {
            track_id: drums.id,
            lanes: vec![lane(
                AutomationTarget::EffectParam {
                    effect_id: drum_filter_id,
                    param_index: 0,
                },
                &[
                    (INTRO, hz(1500.0)),
                    (DROP_1 - 8, hz(4000.0)),
                    (DROP_1, 1.0),
                    (OUTRO, 1.0),
                    (END, hz(900.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: pad.id,
            lanes: vec![lane(
                wave_cutoff,
                &[
                    (INTRO, hz(600.0)),
                    (DROP_1, hz(4500.0)),
                    (BREAK, hz(1400.0)),
                    (DROP_2, hz(4500.0)),
                    (END, hz(400.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: lead.id,
            lanes: vec![lane(
                wave_cutoff,
                &[
                    (DROP_1 - 8, hz(700.0)),
                    (DROP_1, hz(6500.0)),
                    (RISE, hz(700.0)),
                    (DROP_2, hz(7500.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: riser.id,
            lanes: vec![lane(
                synth_cutoff,
                &[
                    (DROP_1 - 8, hz(300.0)),
                    (DROP_1, hz(9000.0)),
                    (RISE, hz(300.0)),
                    (DROP_2, hz(9500.0)),
                ],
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
                (2, 30.0),
                (3, 120.0),
                (4, 1.0),
                (7, 1.0),
            ],
        ),
        effect(EffectType::Maximizer, &[(0, -7.0), (1, -1.0)]),
    ];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (BUILD, "Build"),
        (DROP_1, "Drop I"),
        (BREAK, "Breakdown"),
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
            root: 9,
            kind: ScaleKind::Minor,
        }),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: "Skyline Drift".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![
            kick_snare, hats, crash, sub, mid_bass, stabs, pad, lead, keys, arp, riser,
        ],
        buses: vec![drums, music, hall, echoes],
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
    let path = std::path::Path::new("assets/demo-liquid.foniq");
    demo().save_to_file(path).expect("save demo project");
    println!("wrote {}", path.display());
}
