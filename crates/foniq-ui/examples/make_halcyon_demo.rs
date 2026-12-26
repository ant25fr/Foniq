#![allow(clippy::expect_used)]
//! Generate the Halcyon Run demo shipped in `assets/`: an original, melodic
//! Drum and Bass piece in F major, played by the built-in instruments only.
//! Its tempo, key and form (quiet intro, three drops, two breakdowns, a long
//! ambient end) were measured on a reference recording (tempo, key centre and
//! loudness per section only); every note, sound and pattern here is written
//! for this project.
//! Run: cargo run -p foniq-ui --example make_halcyon_demo

mod demo_kit;

use demo_kit::*;
use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::{InstrumentKind, MidiNote};
use foniq_core::modulation::{ModDivision, ModShape};
use foniq_core::scale::{Scale, ScaleKind};
use foniq_core::track::{
    DrumPadState, InstrumentStateInfo, MediaSourceRef, TrackInfo, DRUM_RACK_PAD_COUNT,
};
use foniq_instruments::fm_params::param as fm;
use foniq_instruments::synth_params::{self, param as synth};
use foniq_instruments::wavetable_params::param as wave;
use foniq_instruments::wavetables::table;
use foniq_project::{Project, TimelineAutomationInfo, TimelineInfo};

const BPM: f64 = 175.0;

// The form, in bars.
const INTRO: u32 = 0;
const DROP_1: u32 = 16;
const HALF: u32 = 32;
const LIFT: u32 = 48;
const MAIN_1: u32 = 64;
const BREAK_1: u32 = 96;
const MAIN_2: u32 = 128;
const BREAK_2: u32 = 160;
const OUTRO: u32 = 176;
const END: u32 = 192;

/// One chord for each bar of the four-bar loop: Fmaj7, Am7, Dm7, C6.
const CHORDS: [[u8; 4]; 4] = [
    [53, 57, 60, 64],
    [57, 60, 64, 67],
    [50, 53, 57, 60],
    [55, 60, 64, 69],
];
/// The roots under those chords: F, F, D, C. The bass stays on F for half of
/// the loop, which keeps the tonic in the low end.
const ROOTS: [u8; 4] = [29, 29, 26, 36];

/// The two-step with a rolling bass drum: the second kick moves from bar to
/// bar, ghost snares fill the gaps and every eighth bar ends in a fill.
fn two_step_bar(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(KICK, 127, 0.0, 0.25),
        note(SNARE, 127, 1.0, 0.25),
        note(CLAP, 112, 1.0, 0.25),
        note(KICK, 118, 2.5, 0.25),
        note(SNARE, 127, 3.0, 0.25),
        note(CLAP, 116, 3.0, 0.25),
    ];
    match bar % 4 {
        0 => notes.extend([note(KICK, 100, 0.75, 0.2), note(SNARE, 40, 1.75, 0.1)]),
        1 => notes.extend([note(SNARE, 46, 2.25, 0.1), note(KICK, 92, 1.5, 0.2)]),
        2 => notes.extend([note(KICK, 104, 0.75, 0.2), note(SNARE, 52, 3.75, 0.1)]),
        _ => notes.extend([
            note(KICK, 96, 1.75, 0.2),
            note(SNARE, 44, 2.25, 0.1),
            note(KICK, 88, 3.5, 0.2),
        ]),
    }
    if bar % 8 == 7 {
        notes.extend([
            note(SNARE, 70, 3.25, 0.1),
            note(SNARE, 88, 3.5, 0.1),
            note(SNARE, 104, 3.75, 0.1),
        ]);
    }
    notes
}

/// Sixteenths with an accent on every second one and an open hat riding the
/// last off-beat; the last bar of four doubles two of them.
fn hats_bar(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .map(|step| {
            let velocity = [96, 46, 110, 64][step % 4];
            // The off-sixteenths lean back a little, for a rolling feel.
            let push = if step % 2 == 1 { 0.02 } else { 0.0 };
            note(HAT, velocity, step as f64 * 0.25 + push, 0.12)
        })
        .collect();
    notes[10] = note(OPEN_HAT, 84, 2.5, 0.4);
    if bar % 4 == 3 {
        notes.extend([note(HAT, 70, 3.375, 0.08), note(HAT, 82, 3.875, 0.08)]);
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
        note(root, 118, 0.0, 1.48),
        note(root, 112, 1.5, 0.98),
        note(root, 118, 2.5, 1.45),
    ]
}

/// A sustained, detuned layer an octave above the mid bass, to fill the low
/// mids; it leaves a gap where the second kick lands.
fn reese_bar(bar: u32) -> Vec<MidiNote> {
    let root = ROOTS[bar as usize % 4] + 12;
    vec![note(root, 108, 0.0, 2.45), note(root, 104, 2.5, 1.45)]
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
            (81, 0.0, 1.0),
            (84, 1.0, 0.5),
            (81, 1.5, 0.5),
            (77, 2.0, 2.0),
        ],
        1 => &[(79, 0.0, 1.5), (81, 1.5, 1.0), (84, 2.5, 1.5)],
        2 => &[
            (86, 0.0, 2.0),
            (84, 2.0, 0.5),
            (81, 2.5, 0.5),
            (79, 3.0, 1.0),
        ],
        3 => &[(77, 0.0, 3.0), (79, 3.0, 0.5), (81, 3.5, 0.5)],
        4 => &[
            (84, 0.0, 1.5),
            (88, 1.5, 0.5),
            (86, 2.0, 1.0),
            (84, 3.0, 1.0),
        ],
        5 => &[(81, 0.0, 1.0), (84, 1.0, 1.5), (81, 2.5, 1.5)],
        6 => &[
            (79, 0.0, 1.0),
            (81, 1.0, 1.0),
            (84, 2.0, 1.0),
            (86, 3.0, 1.0),
        ],
        _ => &[(89, 0.0, 2.5), (86, 2.5, 0.5), (84, 3.0, 1.0)],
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

/// The pads of the factory 808 kit this piece plays, with the General MIDI
/// order the rack's first bank follows: kick, rim, snare, clap, bright snare,
/// low tom, hats, mid and high toms, open hat and cymbal.
const KIT_808: [(usize, &str, &str, Option<u8>); 11] = [
    (0, "Kick", "kick.wav", None),
    (1, "Rim", "rim.wav", None),
    (2, "Snare", "snare.wav", None),
    (3, "Clap", "clap.wav", None),
    (4, "Snare Bright", "snare-bright.wav", None),
    (5, "Tom Low", "tom-low.wav", None),
    (6, "Hat Closed", "hat-closed.wav", Some(1)),
    (9, "Tom Mid", "tom-mid.wav", None),
    (10, "Hat Open", "hat-open.wav", Some(1)),
    (12, "Tom High", "tom-high.wav", None),
    (13, "Cymbal", "cymbal.wav", None),
];

/// A Drum Rack holding the factory 808 kit, its recordings copied into the
/// project the way the application copies them when a kit is chosen.
fn rack_808(name: &str, color: u8, gain: f32) -> TrackInfo {
    let mut pads = vec![DrumPadState::default(); DRUM_RACK_PAD_COUNT];
    for (index, pad_name, file, choke) in KIT_808 {
        let origin = std::path::Path::new("assets/kits/808").join(file);
        let bytes = std::fs::read(&origin).expect("read a factory 808 sample");
        let source: MediaSourceRef = foniq_project_file::project_format_v1::stage_local_content(
            &std::path::Path::new("factory-kits/808").join(file),
            file,
            &bytes,
        )
        .expect("stage a factory 808 sample");
        pads[index] = DrumPadState {
            name: Some(pad_name.to_string()),
            source: Some(source),
            choke_group: choke,
            params: foniq_instruments::drum_rack::pad_params(&DrumPadState::default()).to_vec(),
            ..DrumPadState::default()
        };
    }
    let mut track = midi_track(name, InstrumentKind::DrumRack, color, gain);
    track.native_instrument = Some(InstrumentStateInfo::DrumRack { pads });
    track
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

    let mut drums = channel("Drums", 0, 1.0);
    drums.is_group = true;
    let drum_filter = effect(EffectType::Filter, &[(0, 20_000.0), (3, 1.0)]);
    let drum_filter_id = drum_filter.id;
    drums.effects = vec![
        drum_filter,
        effect(
            EffectType::Compressor,
            &[(0, -10.0), (1, 2.5), (2, 35.0), (3, 80.0), (4, 2.0)],
        ),
        effect(EffectType::Saturator, &[(0, 3.0), (2, -2.0), (11, 0.0)]),
    ];
    let mut music = channel("Music", 3, 0.9);
    music.is_group = true;

    // Drums.
    let mut kick_snare = rack_808("Kick & Snare", 0, 1.0);
    // Kick and snare share this rack. Rumble below 30 Hz goes; the kick's
    // weight sits at 60 Hz; 400 Hz is the box of both drums; the beater and
    // the snare's crack live around 4 kHz; a little air above 10 kHz.
    kick_snare.effects = vec![effect(
        EffectType::Eq,
        &[
            (17, 1.0),
            (18, 30.0),
            (0, 2.5),
            (1, 60.0),
            (2, 1.0),
            (3, -4.0),
            (4, 420.0),
            (5, 1.0),
            (6, 3.0),
            (7, 4000.0),
            (8, 0.8),
            (9, 1.5),
            (10, 10_000.0),
        ],
    )];
    let mut hats = rack_808("Hats", 1, 1.0);
    hats.pan = 0.55;
    // Hats: nothing under 400 Hz, a cut at 4 kHz where they turn harsh, and
    // sparkle from 8 kHz up.
    hats.effects = vec![effect(
        EffectType::Eq,
        &[
            (17, 1.0),
            (18, 400.0),
            (6, -2.0),
            (7, 4000.0),
            (8, 1.0),
            (9, 2.0),
            (10, 8000.0),
        ],
    )];
    let mut crash = rack_808("Crash", 8, 0.6);
    crash.sends = vec![(hall.id, 0.35)];
    crash.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 300.0)])];
    for track in [&mut kick_snare, &mut hats, &mut crash] {
        track.output = Some(drums.id);
    }

    // Bass.
    let mut sub = synth_track(
        "Sub",
        2,
        0.8,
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
    // The sub synth's own filter holds it under 400 Hz; the EQ removes the
    // rumble below 30 Hz.
    sub.effects = vec![
        effect(EffectType::Eq, &[(17, 1.0), (18, 30.0)]),
        effect(EffectType::Saturator, &[(0, 3.0), (2, -2.0), (11, 0.0)]),
        ducked_by(&kick_snare, 0.5, 90.0),
    ];
    // Mid bass: one saw and one pulse a few cents apart, a low-pass filter
    // that breathes with a slow LFO, and a mild saturation. Nothing is wide:
    // a bass this low turns to mush when its voices are spread.
    let mut mid_bass = saw_track(
        "Mid Bass",
        3,
        0.7,
        &[
            (3, 8.0),
            (4, 2.0),
            (7, table::PULSE as f32),
            (8, 0.4),
            (10, 8.0),
            (11, 1.0),
            (12, 0.5),
            (wave::CUTOFF, 1000.0),
            (wave::RESONANCE, 0.25),
            (wave::DRIVE, 0.35),
            (wave::ATTACK, 0.004),
            (wave::DECAY, 0.2),
            (wave::SUSTAIN, 0.85),
            (wave::RELEASE, 0.08),
            (wave::VOICES, 1.0),
            (wave::OUTPUT_DB, -2.0),
        ],
    );
    mid_bass.modulators = vec![lfo(
        ModShape::Triangle,
        ModDivision::Half,
        &[(wave::CUTOFF, 0.14)],
    )];
    mid_bass.effects = vec![
        effect(EffectType::Saturator, &[(0, 6.0), (2, -3.0), (11, 0.0)]),
        // The fundamentals sit at 73 to 131 Hz: the filter stays under them.
        effect(
            EffectType::Eq,
            &[
                (17, 1.0),
                (18, 50.0),
                (3, -2.0),
                (4, 280.0),
                (5, 1.0),
                (6, 2.0),
                (7, 900.0),
                (8, 1.0),
                (19, 1.0),
                (20, 8000.0),
            ],
        ),
        ducked_by(&kick_snare, 0.6, 110.0),
    ];

    // Reese: two saws a few cents apart through a low-pass filter that moves.
    let mut reese = saw_track(
        "Reese",
        8,
        0.8,
        &[
            (3, 14.0),
            (4, 2.0),
            (10, 14.0),
            (11, 2.0),
            (12, 0.8),
            (wave::CUTOFF, 850.0),
            (wave::RESONANCE, 0.2),
            (wave::DRIVE, 0.3),
            (wave::ATTACK, 0.01),
            (wave::RELEASE, 0.1),
            (wave::VOICES, 1.0),
            (wave::OUTPUT_DB, -3.0),
        ],
    );
    reese.modulators = vec![lfo(
        ModShape::Triangle,
        ModDivision::OneBar,
        &[(wave::CUTOFF, 0.22)],
    )];
    reese.effects = vec![
        effect(EffectType::Saturator, &[(0, 5.0), (2, -3.0), (11, 0.0)]),
        effect(
            EffectType::Eq,
            &[
                (17, 1.0),
                (18, 50.0),
                (3, -2.0),
                (4, 280.0),
                (5, 1.0),
                (19, 1.0),
                (20, 6000.0),
            ],
        ),
        ducked_by(&kick_snare, 0.6, 110.0),
    ];

    // Chords, hook and decorations.
    let mut stabs = saw_track(
        "Super Chords",
        4,
        0.62,
        &[
            (wave::CUTOFF, 6000.0),
            (wave::ATTACK, 0.008),
            (wave::RELEASE, 0.18),
            (wave::OUTPUT_DB, -5.0),
        ],
    );
    stabs.effects = vec![
        effect(
            EffectType::Eq,
            &[
                (17, 1.0),
                (18, 200.0),
                (3, -3.0),
                (4, 450.0),
                (5, 1.0),
                (6, 2.0),
                (7, 3000.0),
                (8, 0.8),
                (19, 1.0),
                (20, 12_000.0),
            ],
        ),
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
        effect(
            EffectType::Eq,
            &[
                (17, 1.0),
                (18, 200.0),
                (3, -2.0),
                (4, 400.0),
                (5, 0.8),
                (9, -3.0),
                (10, 6000.0),
                (19, 1.0),
                (20, 10_000.0),
            ],
        ),
        effect(EffectType::StereoWidener, &[(0, 1.8), (1, 200.0)]),
        ducked_by(&kick_snare, 0.45, 180.0),
    ];
    pad.sends = vec![(hall.id, 0.5)];

    let mut lead = saw_track(
        "Hook Lead",
        6,
        0.5,
        &[
            // An FM table against a hard-sync one: bright, metallic, a little
            // rough.
            (0, table::FM as f32),
            (1, 0.3),
            (3, 20.0),
            (4, 5.0),
            (7, table::PULSE as f32),
            (8, 0.45),
            (10, 14.0),
            (11, 3.0),
            (12, 0.6),
            (13, 1.0),
            (wave::CUTOFF, 2600.0),
            (wave::RESONANCE, 0.32),
            (wave::DRIVE, 0.75),
            (wave::ATTACK, 0.001),
            (wave::DECAY, 0.12),
            (wave::SUSTAIN, 0.9),
            (wave::RELEASE, 0.12),
            (wave::ENV2_ATTACK, 0.003),
            (wave::ENV2_DECAY, 0.22),
            (wave::ENV2_SUSTAIN, 0.15),
            (wave::ENV2_AMOUNT, 0.45),
            (wave::LFO_SHAPE, 0.0),
            (wave::LFO_RATE, 5.0),
            (wave::LFO_AMOUNT, 0.08),
            (wave::LFO_DEST, 1.0),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    lead.effects = vec![
        effect(
            EffectType::Eq,
            &[
                (17, 1.0),
                (18, 300.0),
                (3, -3.0),
                (4, 500.0),
                (5, 1.0),
                (6, 2.5),
                (7, 1500.0),
                (8, 0.9),
                (9, -4.0),
                (10, 6000.0),
                (19, 1.0),
                (20, 10_000.0),
            ],
        ),
        effect(EffectType::Saturator, &[(0, 11.0), (2, -5.0), (11, 0.0)]),
        effect(EffectType::StereoWidener, &[(0, 1.2), (1, 250.0)]),
        ducked_by(&kick_snare, 0.35, 120.0),
    ];
    lead.sends = vec![(hall.id, 0.2), (echoes.id, 0.2)];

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
    keys.effects = vec![effect(
        EffectType::Eq,
        &[(17, 1.0), (18, 200.0), (3, -2.0), (4, 400.0), (5, 1.0)],
    )];

    let mut arp = synth_track(
        "Pluck Arp",
        9,
        0.36,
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
    arp.effects = vec![effect(
        EffectType::Eq,
        &[(17, 1.0), (18, 300.0), (9, -2.0), (10, 8000.0)],
    )];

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
    riser.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 200.0)])];

    for track in [
        &mut sub,
        &mut mid_bass,
        &mut reese,
        &mut stabs,
        &mut pad,
        &mut lead,
    ] {
        track.output = Some(music.id);
    }

    // Arrangement.
    let mut note_clips = vec![
        clip(&kick_snare, "Two Step", DROP_1, BREAK_1, two_step_bar),
        clip(&kick_snare, "Roll", MAIN_1 - 4, MAIN_1, roll_bar(MAIN_1)),
        clip(&kick_snare, "Two Step", BREAK_1, MAIN_2 - 4, two_step_bar),
        clip(&kick_snare, "Roll", MAIN_2 - 4, MAIN_2, roll_bar(MAIN_2)),
        clip(&kick_snare, "Two Step", MAIN_2, OUTRO, two_step_bar),
        clip(&hats, "Soft Hats", INTRO + 8, DROP_1, hats_bar),
        clip(&hats, "Rollers", DROP_1, HALF, hats_bar),
        clip(&hats, "Rollers", LIFT, BREAK_1, hats_bar),
        clip(&hats, "Rollers", MAIN_2, BREAK_2, hats_bar),
        clip(&sub, "Sub", DROP_1, OUTRO, sub_bar),
        clip(&mid_bass, "Drive", DROP_1, HALF, mid_bass_bar),
        clip(&mid_bass, "Drive", HALF, BREAK_1, mid_bass_bar),
        clip(&mid_bass, "Drive", MAIN_2, BREAK_2, mid_bass_bar),
        clip(&reese, "Reese", DROP_1, BREAK_1, reese_bar),
        clip(&reese, "Reese", MAIN_2, BREAK_2, reese_bar),
        clip(&stabs, "Stabs", HALF, BREAK_1, chord_stabs_bar),
        clip(&stabs, "Stabs", MAIN_2, BREAK_2, chord_stabs_bar),
        clip(&pad, "Chords", INTRO, DROP_1, held_chord_bar),
        clip(&pad, "Chords", BREAK_1, MAIN_2, held_chord_bar),
        clip(&pad, "Chords", BREAK_2, END, held_chord_bar),
        clip(&keys, "Hook Preview", INTRO + 8, DROP_1, lead_bar),
        clip(&keys, "Hook Alone", BREAK_1, MAIN_2 - 8, lead_bar),
        clip(&keys, "Hook Alone", BREAK_2, END, lead_bar),
        clip(&lead, "Hook", DROP_1, HALF, lead_bar),
        clip(&lead, "Hook Rising", LIFT, MAIN_1, lead_bar),
        clip(&lead, "Hook", MAIN_1, BREAK_1, lead_bar),
        clip(&lead, "Hook Rising", MAIN_2 - 8, MAIN_2, lead_bar),
        clip(&lead, "Hook", MAIN_2, BREAK_2, lead_bar),
        clip(&arp, "Arp", INTRO, DROP_1, arp_bar),
        clip(&arp, "Arp", MAIN_1, BREAK_1, arp_bar),
        clip(&arp, "Arp", BREAK_1 + 16, END, arp_bar),
    ];
    for (from, to) in [
        (INTRO + 12, DROP_1),
        (LIFT + 12, MAIN_1),
        (MAIN_2 - 8, MAIN_2),
    ] {
        note_clips.push(clip(&riser, "Rise", from, to, move |bar| {
            if bar == from {
                vec![note(65, 100, 0.0, beat(to - from) - 0.05)]
            } else {
                Vec::new()
            }
        }));
    }
    for at in [
        DROP_1,
        HALF,
        MAIN_1,
        MAIN_1 + 16,
        MAIN_2,
        MAIN_2 + 16,
        BREAK_2,
    ] {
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
                    (DROP_1 - 2, hz(4000.0)),
                    (DROP_1, 1.0),
                    (BREAK_2 + 8, 1.0),
                    (OUTRO, hz(900.0)),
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
                    (BREAK_1, hz(1400.0)),
                    (MAIN_2, hz(4500.0)),
                    (BREAK_2, hz(1800.0)),
                    (END, hz(400.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: lead.id,
            lanes: vec![lane(
                wave_cutoff,
                &[
                    (LIFT, hz(700.0)),
                    (MAIN_1, hz(7000.0)),
                    (MAIN_2 - 8, hz(700.0)),
                    (MAIN_2, hz(7500.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: riser.id,
            lanes: vec![lane(
                synth_cutoff,
                &[
                    (INTRO + 12, hz(300.0)),
                    (DROP_1, hz(9000.0)),
                    (LIFT + 12, hz(300.0)),
                    (MAIN_1, hz(9500.0)),
                    (MAIN_2 - 8, hz(300.0)),
                    (MAIN_2, hz(9500.0)),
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
        effect(EffectType::Maximizer, &[(0, -9.0), (1, -1.0)]),
    ];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (DROP_1, "Drop I"),
        (HALF, "Low End"),
        (LIFT, "Lift"),
        (MAIN_1, "Drop II"),
        (BREAK_1, "Breakdown I"),
        (MAIN_2, "Drop III"),
        (BREAK_2, "Breakdown II"),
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
            root: 5,
            kind: ScaleKind::Major,
        }),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: "Halcyon Run".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![
            kick_snare, hats, crash, sub, mid_bass, reese, stabs, pad, lead, keys, arp, riser,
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
    let path = std::path::Path::new("assets/demo-halcyon.foniq");
    // The kit's recordings travel in the project, so it is a container.
    let _ = std::fs::remove_file(path);
    foniq_project_file::project_format_v1::save_project_v1(path, None, demo())
        .expect("save demo project");
    println!("wrote {}", path.display());
}
