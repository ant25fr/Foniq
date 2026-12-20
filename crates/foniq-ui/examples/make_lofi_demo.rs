#![allow(clippy::expect_used, clippy::panic)]
//! Generate the Lofi demo shipped in `assets/`: an original piece in A minor
//! at 80 BPM, a lazy swung beat under worn electric piano chords, a vibraphone
//! line and rain, played by the built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_lofi_demo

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

const BPM: f64 = 80.0;

// The form, in bars.
const INTRO: u32 = 0;
const VERSE: u32 = 8;
const THEME: u32 = 24;
const BREAK: u32 = 40;
const RETURN: u32 = 48;
const OUTRO: u32 = 60;
const END: u32 = 64;

type Bar = fn(u32) -> Vec<MidiNote>;

/// The four-bar progression, a bar a chord: Dm9, G13, Cmaj9, Am9. Each is
/// the bass root and the notes the piano holds above it.
const CHORDS: [(u8, [u8; 4]); 4] = [
    (38, [53, 57, 60, 64]),
    (43, [53, 57, 59, 64]),
    (36, [52, 55, 59, 62]),
    (45, [55, 59, 60, 64]),
];

fn chord(bar: u32) -> (u8, [u8; 4]) {
    CHORDS[(bar % 4) as usize]
}

/// The off-beat sixteenths land late: a lazy, swung feel.
const SWING: f64 = 0.045;

fn swung(sixteenth: u32) -> f64 {
    let late = if sixteenth % 2 == 1 { SWING } else { 0.0 };
    f64::from(sixteenth) * 0.25 + late
}

/// The chord rolled upwards, struck on one and pushed on the "and" of two.
fn keys(bar: u32) -> Vec<MidiNote> {
    let voicing = chord(bar).1;
    let hits: &[(f64, f64, u8)] = match bar % 4 {
        3 => &[(0.0, 1.4, 72), (1.5 + SWING, 2.3, 64)],
        _ => &[(0.0, 2.4, 76), (2.5 + SWING, 1.4, 62)],
    };
    hits.iter()
        .flat_map(|&(start, length, velocity)| {
            voicing.iter().enumerate().map(move |(index, &pitch)| {
                let roll = index as f64 * 0.025;
                note(
                    pitch,
                    velocity - index as u8 * 3,
                    start + roll,
                    length - roll,
                )
            })
        })
        .collect()
}

/// The last chord held, for the end.
fn last_chord(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(4) {
        let mut notes: Vec<MidiNote> = chord(bar)
            .1
            .iter()
            .enumerate()
            .map(|(index, &pitch)| note(pitch, 70, index as f64 * 0.04, 3.0 * BAR))
            .collect();
        notes.push(note(chord(bar).0 + 12, 60, 0.0, 3.0 * BAR));
        notes
    } else {
        Vec::new()
    }
}

/// The root on one, a fifth or octave on the "and" of two, then a step
/// towards the next chord's root.
fn bass(bar: u32) -> Vec<MidiNote> {
    let root = chord(bar).0;
    let next = chord(bar + 1).0;
    let approach = if next > root { next - 1 } else { next + 1 };
    let mut notes = vec![
        note(root, 108, 0.0, 1.3),
        note(root + 7, 88, 1.5 + SWING, 0.4),
        note(root + 12, 92, 2.0, 0.9),
    ];
    if bar % 2 == 1 {
        notes.push(note(approach, 84, 3.5 + SWING, 0.4));
    } else {
        notes.push(note(root, 90, 3.0, 0.6));
    }
    notes
}

/// The break keeps only the root, long.
fn bass_held(bar: u32) -> Vec<MidiNote> {
    vec![note(chord(bar).0, 90, 0.0, BAR - 0.1)]
}

/// A vibraphone line on the A minor pentatonic, two bars of phrase and two of
/// rest, so the piano answers it.
fn vibes(bar: u32) -> Vec<MidiNote> {
    let phrase: &[(u8, f64, f64)] = match bar % 8 {
        0 => &[(76, 0.5, 0.5), (79, 1.0, 0.75), (81, 2.0, 1.5)],
        1 => &[(79, 0.0, 0.5), (76, 0.5, 0.5), (74, 1.0, 2.5)],
        4 => &[
            (72, 0.5, 0.5),
            (74, 1.0, 0.5),
            (76, 1.5, 1.0),
            (79, 3.0, 1.0),
        ],
        5 => &[
            (81, 0.0, 0.75),
            (79, 1.0, 0.5),
            (76, 1.5, 0.5),
            (72, 2.0, 2.0),
        ],
        _ => &[],
    };
    phrase
        .iter()
        .map(|&(pitch, start, length)| {
            let late = if start.fract() == 0.5 { SWING } else { 0.0 };
            note(pitch, 92, start + late, length)
        })
        .collect()
}

fn beat_pattern(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(KICK, 118, 0.0, 0.3),
        note(KICK, 84, swung(7), 0.2),
        note(KICK, 108, 2.5 + SWING, 0.3),
        // The snare sits a hair behind the beat.
        note(SNARE, 104, 1.03, 0.25),
        note(SNARE, 110, 3.03, 0.25),
    ];
    match bar % 4 {
        1 => notes.push(note(KICK, 76, swung(11), 0.2)),
        3 => notes.push(note(SNARE, 52, swung(15), 0.1)),
        _ => {}
    }
    notes
}

/// Swung sixteenth hats, loud on the eighths, an open hat closing each four
/// bars.
fn hats(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .filter(|step| step % 2 == 0 || matches!(step % 8, 3 | 7))
        .map(|step| {
            let velocity = match step % 4 {
                0 => 84,
                2 => 66,
                _ => 40,
            };
            note(HAT, velocity, swung(step), 0.08)
        })
        .collect();
    if bar % 4 == 3 {
        notes.retain(|note| note.start_beat < 3.5);
        notes.push(note(OPEN_HAT, 70, 3.5 + SWING, 0.5));
    }
    notes
}

/// A rim-like clap on the backbeat of every other bar, and a soft ride.
fn texture(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![note(CYMBAL, 34, 0.0, 1.0)];
    if bar % 2 == 1 {
        notes.push(note(CLAP, 58, 3.03, 0.2));
    }
    notes
}

/// Rain: filtered noise held over four bars.
fn rain(bar: u32) -> Vec<MidiNote> {
    if bar.is_multiple_of(4) {
        vec![note(72, 100, 0.0, 4.0 * BAR - 0.05)]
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
    // The room: the new convolution's small Studio, short and warm.
    let mut room = channel("Room", 5, 0.7);
    room.effects.push(effect(
        EffectType::Convolution,
        &[
            (0, 1.0),
            (1, 1.4),
            (2, 0.55),
            (3, 18.0),
            (12, 7000.0),
            (13, -9.0),
            (14, 1.0),
        ],
    ));
    let mut echo = channel("Echo", 6, 0.5);
    echo.effects.push(effect(
        EffectType::Echo,
        &[
            (3, 0.42),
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
        effect(EffectType::Bitcrush, &[(0, 11.0), (1, 2.0), (2, 0.45)]),
        effect(
            EffectType::Eq,
            &[(19, 1.0), (20, 7500.0), (0, 2.0), (1, 70.0)],
        ),
        effect(
            EffectType::Compressor,
            &[(0, -20.0), (1, 4.0), (2, 12.0), (3, 120.0), (4, 4.0)],
        ),
        effect(
            EffectType::Tape,
            &[(0, 8.0), (1, 0.15), (2, 0.1), (3, 9000.0)],
        ),
    ];

    let mut kit = drum_machine(
        "Kick & Snare",
        0,
        1.0,
        &[
            (drum::TUNE, -3.0),
            (drum::KICK_DECAY, 0.4),
            (drum::KICK_SWEEP, 0.3),
            (drum::KICK_PITCH, 44.0),
            (drum::SNARE_DECAY, 0.22),
            (drum::SNARE_SNAP, 0.35),
            (drum::SNARE_TONE, 160.0),
            (drum::DRIVE, 0.3),
            (drum::VOLUME_DB, -3.0),
        ],
    );
    kit.sends = vec![(room.id, 0.12)];
    let mut hat_track = drum_machine(
        "Hats",
        1,
        1.0,
        &[
            (drum::HAT_DECAY, 0.04),
            (drum::HAT_TONE, 6000.0),
            (drum::VOLUME_DB, 5.0),
        ],
    );
    hat_track.pan = 0.6;
    let mut perc = drum_machine(
        "Ride & Rim",
        7,
        0.55,
        &[
            (drum::TUNE, 5.0),
            (drum::CYMBAL_DECAY, 1.6),
            (drum::VOLUME_DB, 0.0),
        ],
    );
    perc.pan = 0.38;
    perc.sends = vec![(room.id, 0.25)];
    for track in [&mut kit, &mut hat_track, &mut perc] {
        track.output = Some(drums.id);
    }

    let mut bass_track = instrument(
        "Bass",
        InstrumentKind::SubtractiveSynth,
        3,
        0.65,
        &[
            (synth::WAVEFORM, 3.0),
            (synth::ATTACK, 0.005),
            (synth::DECAY, 0.5),
            (synth::SUSTAIN, 0.6),
            (synth::RELEASE, 0.12),
            (synth::CUTOFF, 520.0),
            (synth::RESONANCE, 0.8),
            (synth::SUB, 0.4),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 40.0),
            (synth::VOLUME, 0.8),
        ],
    );
    bass_track.effects = vec![
        effect(EffectType::Saturator, &[(0, 6.0), (2, -4.0), (11, 0.0)]),
        ducked_by(&kit, 0.35, 140.0),
    ];

    // A worn electric piano: a tine pair, wobbling on its tremolo and chorus.
    let mut piano = instrument(
        "Keys",
        InstrumentKind::FmSynth,
        10,
        1.1,
        &[
            (fm::of(0, op::DECAY), 2.2),
            (fm::of(0, op::SUSTAIN), 0.35),
            (fm::of(0, op::RELEASE), 0.6),
            (fm::of(1, op::RATIO), 1.0),
            (fm::of(1, op::LEVEL), -14.0),
            (fm::of(1, op::DECAY), 0.6),
            (fm::of(1, op::SUSTAIN), 0.2),
            (fm::BRIGHTNESS, 0.3),
            (fm::VOLUME_DB, -5.0),
        ],
    );
    piano.effects = vec![
        effect(EffectType::Tremolo, &[(0, 4.5), (1, 0.25), (3, 90.0)]),
        effect(EffectType::Chorus, &[(0, 0.6), (1, 0.4), (4, 0.35)]),
        effect(
            EffectType::Eq,
            &[(17, 1.0), (18, 140.0), (19, 1.0), (20, 6000.0)],
        ),
        ducked_by(&kit, 0.25, 180.0),
    ];
    piano.sends = vec![(room.id, 0.3)];

    let mut vibe = instrument(
        "Vibes",
        InstrumentKind::Mallets,
        11,
        1.2,
        &[
            (mallet::TYPE, 1.0),
            (mallet::HARDNESS, 0.35),
            (mallet::DECAY, 2.5),
            (mallet::TREMOLO, 0.4),
            (mallet::TREMOLO_RATE, 4.5),
            (mallet::WIDTH, 0.5),
            (mallet::VOLUME_DB, 4.0),
        ],
    );
    vibe.pan = 0.45;
    vibe.sends = vec![(room.id, 0.4), (echo.id, 0.3)];

    let mut weather = instrument(
        "Rain",
        InstrumentKind::SubtractiveSynth,
        8,
        0.5,
        &[
            (synth::ATTACK, 1.5),
            (synth::SUSTAIN, 1.0),
            (synth::RELEASE, 2.0),
            (synth::NOISE, 1.0),
            (synth::VOLUME, 0.5),
            (synth::FILTER_TYPE, 3.0),
            (synth::CUTOFF, 3200.0),
            (synth::RESONANCE, 0.6),
            (synth::LFO_TARGET, 1.0),
            (synth::LFO_RATE, 0.15),
            (synth::LFO_AMOUNT, 0.3),
        ],
    );
    // The level of the rain comes and goes.
    weather.modulators = vec![lfo(
        ModShape::Sine,
        ModDivision::FourBars,
        &[(synth::CUTOFF, 0.08)],
    )];
    weather.effects = vec![effect(EffectType::AutoPan, &[(0, 0.1), (1, 0.4)])];
    weather.sends = vec![(room.id, 0.2)];

    let parts: &[(&TrackInfo, &str, u32, u32, Bar)] = &[
        // Intro: the piano alone in the rain.
        (&weather, "Rain", INTRO, BREAK + 8, rain),
        (&piano, "Chords", INTRO, OUTRO, keys),
        (&perc, "Ride", INTRO + 4, VERSE, texture),
        // Verse: the beat and the bass come in.
        (&kit, "Beat", VERSE, BREAK, beat_pattern),
        (&hat_track, "Hats", VERSE, BREAK, hats),
        (&perc, "Ride & Rim", VERSE, BREAK, texture),
        (&bass_track, "Bass", VERSE, BREAK, bass),
        // Theme: the vibraphone sings over it.
        (&vibe, "Theme", THEME, BREAK, vibes),
        // Break: no drums, the bass held under the theme.
        (&bass_track, "Bass", BREAK, RETURN, bass_held),
        (&vibe, "Theme", BREAK, RETURN, vibes),
        // Return: everything, the rain back for the end.
        (&kit, "Beat", RETURN, OUTRO, beat_pattern),
        (&hat_track, "Hats", RETURN, OUTRO, hats),
        (&perc, "Ride & Rim", RETURN, OUTRO, texture),
        (&bass_track, "Bass", RETURN, OUTRO, bass),
        (&vibe, "Theme", RETURN, OUTRO, vibes),
        (&weather, "Rain", RETURN + 4, END, rain),
        // Outro: the first chord let ring.
        (&piano, "Last Chord", OUTRO, END, last_chord),
    ];
    let note_clips: Vec<NoteClipInfo> = parts
        .iter()
        .map(|&(track, name, from, to, bar)| clip(track, name, from, to, bar))
        .collect();

    // The piano opens as the beat arrives and darkens in the break.
    let automation = vec![TimelineAutomationInfo {
        track_id: piano.id,
        lanes: vec![lane(
            AutomationTarget::InstrumentParam {
                param_index: fm::BRIGHTNESS,
            },
            &[
                (INTRO, 0.12),
                (VERSE, 0.32),
                (BREAK, 0.18),
                (RETURN, 0.36),
                (END, 0.1),
            ],
        )],
    }];

    let mut master = channel("Master", 0, 1.0);
    master.id = TrackId::MASTER;
    master.effects = vec![
        effect(
            EffectType::Vinyl,
            &[(0, 0.2), (3, 0.35), (4, 0.3), (5, 0.45), (6, 0.12)],
        ),
        effect(
            EffectType::Eq,
            &[(19, 1.0), (20, 11_000.0), (0, 1.5), (1, 90.0)],
        ),
        effect(
            EffectType::Compressor,
            &[(0, -16.0), (1, 2.0), (2, 30.0), (3, 200.0), (4, 2.0)],
        ),
        effect(EffectType::Maximizer, &[(0, -6.0), (1, -1.0)]),
    ];

    let mut cue_markers = foniq_core::cue_marker::CueMarkers::default();
    for (bar, name) in [
        (INTRO, "Intro"),
        (VERSE, "Verse"),
        (THEME, "Theme"),
        (BREAK, "Break"),
        (RETURN, "Return"),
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
        name: "Rainy Window".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![kit, hat_track, perc, bass_track, piano, vibe, weather],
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
    let path = std::path::Path::new("assets/demo-lofi.foniq");
    demo().save_to_file(path).expect("save demo project");
    println!("wrote {}", path.display());
}
