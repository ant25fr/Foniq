#![allow(clippy::expect_used, clippy::panic)]
//! Generate "Sand Throne", the exotic trap set played from Perform's Clips:
//! 140 BPM, short brass hits leaning from F onto E over a decaying 808, a snap
//! on the second beat, a whistle that never stops and a sung line made by the
//! vowel wavetable, on E Phrygian dominant. The scenes run from a full drop
//! through its fall and a bare break to the sparse hook and the voice.
//! Played by the built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_throne_demo
//!
//! With `THRONE_PREVIEW=<file>`, also write the scenes one after another in
//! Arrange there, to render and listen to the set.

mod demo_kit;

use demo_kit::*;
use foniq_core::automation::AutomationTarget;
use foniq_core::effect::EffectType;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo};
use foniq_core::modulation::{ModDivision, ModShape};
use foniq_core::scale::{Scale, ScaleKind};
use foniq_core::track::{InstrumentStateInfo, TrackInfo};
use foniq_dsp::eq::param as eq;
use foniq_instruments::analog_drums::param as drum;
use foniq_instruments::granular::param as granular;
use foniq_instruments::synth_params::param as synth;
use foniq_instruments::wavetable_params::param as wave;
use foniq_instruments::wavetables::table;
use foniq_project::{
    LauncherClipInfo, LauncherSceneInfo, PerformLayout, Project, TimelineAutomationInfo,
    TimelineInfo,
};

const BPM: f64 = 140.0;
/// Every scene is one turn of the eight-bar progression.
const TURN: u32 = 8;

/// What one bar of a part plays, from its number in the Clip.
type Bar = fn(u32) -> Vec<MidiNote>;
/// A part of a scene: its track, the Clip's name, its bars and their number.
type Part = (usize, &'static str, u32, Bar);

const KIT: usize = 0;
const HATS: usize = 1;
const TICKS: usize = 2;
const SUB: usize = 3;
const BRASS: usize = 4;
const WHISTLE: usize = 5;
const CHANT: usize = 6;
const CLOUD: usize = 7;

/// Where the brass and the 808 strike in one turn: the bar, the beat, and
/// whether it is on F. Two quick calls, then room; the last bar is silent.
const HITS: [(u32, f64, bool); 7] = [
    (0, 0.0, true),
    (0, 2.0, true),
    (1, 0.0, false),
    (3, 0.0, false),
    (4, 0.0, true),
    (4, 2.0, true),
    (5, 0.0, false),
];

/// The hits of a bar: the beat, and whether it is on F.
fn hits(bar: u32) -> impl Iterator<Item = (f64, bool)> {
    HITS.into_iter()
        .filter(move |hit| hit.0 == bar % TURN)
        .map(|(_, at, on_f)| (at, on_f))
}

/// The progression leans on F in the first and fifth bars and rests on E.
fn on_f(bar: u32) -> bool {
    bar.is_multiple_of(4)
}

/// Notes from `(pitch, start in the bar, length)`.
fn phrase(notes: &[(u8, f64, f64)], velocity: u8) -> Vec<MidiNote> {
    notes
        .iter()
        .map(|&(pitch, start, length)| note(pitch, velocity, start, length))
        .collect()
}

fn chord(pitches: [u8; 3], velocity: u8, start: f64, length: f64) -> Vec<MidiNote> {
    pitches
        .into_iter()
        .map(|pitch| note(pitch, velocity, start, length))
        .collect()
}

/// The brass: short hits that stop dead.
fn brass(bar: u32) -> Vec<MidiNote> {
    hits(bar)
        .flat_map(|(at, on_f)| {
            let pitches = if on_f { [53, 57, 60] } else { [52, 56, 59] };
            chord(pitches, 108, at, 1.3)
        })
        .collect()
}

/// The 808 strikes with the brass and is left to die away.
fn bass(bar: u32) -> Vec<MidiNote> {
    hits(bar)
        .map(|(at, on_f)| {
            let pitch = if on_f { 29 } else { 28 };
            // A call lasts until the next; an answer rings on.
            let length = match bar % TURN {
                0 | 4 => 2.0,
                1 | 5 => 7.0,
                _ => 4.0,
            };
            note(pitch, 112, at, length)
        })
        .collect()
}

/// In the drop the 808 strikes again with every kick.
fn drive(bar: u32) -> Vec<MidiNote> {
    let pitch = if on_f(bar) { 29 } else { 28 };
    let kicks: Vec<f64> = beat_bar(bar)
        .iter()
        .filter(|note| note.pitch == KICK)
        .map(|note| note.start_beat)
        .collect();
    (0..kicks.len())
        .map(|index| {
            let at = kicks[index];
            let until = kicks.get(index + 1).copied().unwrap_or(BAR);
            note(pitch, 127, at, until - at)
        })
        .collect()
}

/// A soft kick under each hit.
fn thuds(bar: u32) -> Vec<MidiNote> {
    hits(bar).map(|(at, _)| note(KICK, 96, at, 0.25)).collect()
}

/// Half-time: the kick around the one, snare and clap on the third beat.
fn beat_bar(bar: u32) -> Vec<MidiNote> {
    let kicks: &[f64] = match bar % 4 {
        0 => &[0.0, 1.5],
        1 => &[0.0, 0.75, 3.25],
        2 => &[0.0, 1.5, 3.5],
        _ => &[0.0, 2.75],
    };
    let mut notes: Vec<MidiNote> = kicks.iter().map(|&at| note(KICK, 116, at, 0.25)).collect();
    if bar.is_multiple_of(4) {
        notes.push(note(CYMBAL, 50, 0.0, 2.0));
    }
    notes.push(note(SNARE, 110, 2.0, 0.25));
    notes.push(note(CLAP, 100, 2.0, 0.25));
    notes
}

/// Rolling hats on triplet eighths, closing each other bar with a burst.
fn hats(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..12)
        .map(|step| {
            let velocity = [98, 48, 72][step % 3];
            note(HAT, velocity, step as f64 / 3.0, 0.07)
        })
        .collect();
    if bar % 2 == 1 {
        notes.retain(|note| note.start_beat < 3.0);
        notes.extend((0..8).map(|step| {
            note(
                HAT,
                46 + step as u8 * 9,
                3.0 + f64::from(step) * 0.125,
                0.05,
            )
        }));
    }
    notes
}

/// A snap on the second beat of every bar, a dry tick walking in
/// quarter-note triplets behind it.
fn ticks(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..6)
        .map(|step| {
            let velocity = if step % 3 == 0 { 70 } else { 44 };
            note(HAT, velocity, f64::from(step) * 2.0 / 3.0, 0.1)
        })
        .collect();
    notes.push(note(CLAP, 112, 1.0, 0.25));
    if bar % 2 == 1 {
        notes.push(note(CLAP, 62, 2.5, 0.25));
    }
    if bar % 4 == 3 {
        notes.push(note(OPEN_HAT, 60, 3.5, 0.4));
    }
    notes
}

/// The whistle circles high above, a new note every half bar.
fn whistle(bar: u32) -> Vec<MidiNote> {
    let line: &[(u8, f64, f64)] = match bar % 4 {
        0 => &[(89, 0.0, 2.0), (93, 2.0, 2.0)],
        1 => &[(92, 0.0, 2.0), (93, 2.0, 2.0)],
        2 => &[(89, 0.0, 2.0), (92, 2.0, 2.0)],
        _ => &[(88, 0.0, 2.0), (92, 2.0, 2.0)],
    };
    phrase(line, 78)
}

/// The sung line: short syllables around E and F, held at the ends.
fn chant(bar: u32) -> Vec<MidiNote> {
    let line: &[(u8, f64, f64)] = match bar % TURN {
        0 => &[
            (65, 0.0, 0.67),
            (65, 0.67, 0.33),
            (64, 1.0, 1.0),
            (65, 2.5, 0.5),
            (68, 3.0, 1.0),
        ],
        1 => &[(64, 0.0, 2.0), (62, 2.5, 0.5), (64, 3.0, 0.75)],
        2 => &[
            (64, 0.5, 0.5),
            (68, 1.0, 0.67),
            (69, 1.67, 0.33),
            (68, 2.0, 1.5),
        ],
        4 => &[
            (65, 0.0, 0.67),
            (68, 0.67, 0.33),
            (69, 1.0, 1.0),
            (68, 2.0, 0.5),
            (65, 2.5, 1.5),
        ],
        5 => &[(64, 0.0, 3.5)],
        6 => &[
            (71, 1.0, 0.5),
            (69, 1.5, 0.5),
            (68, 2.0, 0.5),
            (65, 2.5, 0.5),
        ],
        7 => &[(64, 0.0, 2.5)],
        _ => &[],
    };
    phrase(line, 90)
}

/// The cloud holds the chord under everything.
fn cloud(bar: u32) -> Vec<MidiNote> {
    let pitches = if on_f(bar) {
        [65, 69, 72]
    } else {
        [64, 68, 71]
    };
    chord(pitches, 62, 0.0, BAR)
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
        InstrumentKind::GranularSynth => InstrumentStateInfo::GranularSynth { params },
        other => panic!("no {other:?} in this demo"),
    });
    track
}

struct Band {
    tracks: Vec<TrackInfo>,
    buses: Vec<TrackInfo>,
    master: TrackInfo,
}

fn band() -> Band {
    let mut room = channel("Hall", 5, 0.75);
    room.effects.push(effect(
        EffectType::Convolution,
        &[
            (0, 1.0),
            (1, 2.2),
            (2, 0.6),
            (3, 28.0),
            (12, 7500.0),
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
    drums.effects = vec![effect(
        EffectType::Compressor,
        &[(0, -18.0), (1, 3.0), (2, 14.0), (3, 110.0), (4, 3.0)],
    )];

    let mut kit = drum_machine(
        "Kick & Snare",
        0,
        1.5,
        &[
            (drum::TUNE, -3.0),
            (drum::KICK_DECAY, 0.32),
            (drum::KICK_SWEEP, 0.5),
            (drum::KICK_PITCH, 50.0),
            (drum::KICK_CLICK, 0.45),
            (drum::SNARE_DECAY, 0.32),
            (drum::SNARE_SNAP, 0.6),
            (drum::SNARE_TONE, 185.0),
            (drum::DRIVE, 0.25),
            (drum::VOLUME_DB, -3.0),
        ],
    );
    kit.sends = vec![(room.id, 0.14)];
    let mut hat_track = drum_machine(
        "Hats",
        1,
        1.3,
        &[
            (drum::HAT_DECAY, 0.032),
            (drum::HAT_TONE, 7800.0),
            (drum::VOLUME_DB, 1.0),
        ],
    );
    hat_track.pan = 0.57;
    let mut tick = drum_machine(
        "Ticks",
        7,
        1.9,
        &[
            (drum::TUNE, 7.0),
            (drum::HAT_DECAY, 0.06),
            (drum::HAT_TONE, 4200.0),
            (drum::CYMBAL_DECAY, 2.2),
            (drum::VOLUME_DB, 0.0),
        ],
    );
    tick.pan = 0.4;
    tick.sends = vec![(room.id, 0.3)];
    for track in [&mut kit, &mut hat_track, &mut tick] {
        track.output = Some(drums.id);
    }

    let mut sub = instrument(
        "808",
        InstrumentKind::SubtractiveSynth,
        3,
        0.38,
        &[
            (synth::WAVEFORM, 0.0),
            (synth::ATTACK, 0.002),
            (synth::DECAY, 1.6),
            (synth::SUSTAIN, 0.14),
            (synth::RELEASE, 0.35),
            (synth::CUTOFF, 5000.0),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 80.0),
            (synth::VOLUME, 1.0),
        ],
    );
    sub.effects = vec![
        effect(EffectType::Saturator, &[(0, 8.0), (2, -3.0), (11, 0.0)]),
        effect(
            EffectType::Eq,
            &[(eq::HP_ENABLED, 1.0), (eq::HP_FREQUENCY, 24.0)],
        ),
        ducked_by(&kit, 0.45, 90.0),
    ];

    // Two detuned saws behind a filter that opens on each hit.
    let mut horns = instrument(
        "Brass",
        InstrumentKind::SubtractiveSynth,
        2,
        0.27,
        &[
            (synth::WAVEFORM, 2.0),
            (synth::WAVEFORM_2, 2.0),
            (synth::DETUNE_2, 0.12),
            (synth::LEVEL_2, 0.75),
            (synth::ATTACK, 0.02),
            (synth::DECAY, 0.9),
            (synth::SUSTAIN, 0.75),
            (synth::RELEASE, 0.12),
            (synth::CUTOFF, 2200.0),
            (synth::RESONANCE, 0.18),
            (synth::VOLUME, 0.5),
        ],
    );
    horns.sends = vec![(room.id, 0.35)];
    horns.effects = vec![
        effect(
            EffectType::Eq,
            &[(eq::HP_ENABLED, 1.0), (eq::HP_FREQUENCY, 130.0)],
        ),
        ducked_by(&kit, 0.3, 140.0),
    ];

    let mut high = instrument(
        "Whistle",
        InstrumentKind::SubtractiveSynth,
        8,
        0.34,
        &[
            (synth::WAVEFORM, 0.0),
            (synth::ATTACK, 0.04),
            (synth::DECAY, 0.5),
            (synth::SUSTAIN, 0.8),
            (synth::RELEASE, 0.5),
            (synth::VOICE_MODE, 2.0),
            (synth::GLIDE, 60.0),
            (synth::LFO_TARGET, 1.0),
            (synth::LFO_RATE, 5.2),
            (synth::LFO_AMOUNT, 0.08),
            (synth::NOISE, 0.04),
            (synth::VOLUME, 0.5),
        ],
    );
    high.pan = 0.62;
    high.sends = vec![(room.id, 0.45), (echo.id, 0.35)];

    // A voice: the vowel table, its vowel drifting from A towards O.
    let mut voice = instrument(
        "Chant",
        InstrumentKind::WavetableSynth,
        11,
        1.35,
        &[
            (wave::OSC_A, table::FORMANT as f32),
            (1, 0.15),
            (3, 9.0),
            (4, 3.0),
            (wave::CUTOFF, 5200.0),
            (wave::ATTACK, 0.05),
            (wave::DECAY, 0.4),
            (wave::SUSTAIN, 0.85),
            (wave::RELEASE, 0.25),
            (wave::OUTPUT_DB, -6.0),
        ],
    );
    voice.modulators = vec![lfo(ModShape::Triangle, ModDivision::OneBar, &[(1, 0.35)])];
    voice.sends = vec![(room.id, 0.4), (echo.id, 0.25)];
    voice.effects = vec![
        effect(
            EffectType::Eq,
            &[(eq::HP_ENABLED, 1.0), (eq::HP_FREQUENCY, 220.0)],
        ),
        ducked_by(&kit, 0.2, 160.0),
    ];

    let mut haze = instrument(
        "Cloud",
        InstrumentKind::GranularSynth,
        4,
        0.66,
        &[
            (granular::SOURCE, 0.0),
            (granular::SIZE, 180.0),
            (granular::DENSITY, 30.0),
            (granular::SPRAY, 0.3),
            (granular::ATTACK, 0.8),
            (granular::RELEASE, 1.8),
            (granular::CUTOFF, 3200.0),
        ],
    );
    haze.sends = vec![(room.id, 0.5)];
    haze.effects = vec![ducked_by(&kit, 0.3, 200.0)];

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
        effect(EffectType::Maximizer, &[(0, 0.0), (1, -1.0)]),
    ];

    Band {
        tracks: vec![kit, hat_track, tick, sub, horns, high, voice, haze],
        buses: vec![drums, room, echo],
        master,
    }
}

/// The scenes from the top down: name, colour and what each track plays.
fn scenes() -> [(&'static str, u8, Vec<Part>); 6] {
    let hook: [Part; 4] = [
        (BRASS, "Hits", TURN, brass),
        (SUB, "808", TURN, bass),
        (TICKS, "Snaps", TURN, ticks),
        (WHISTLE, "Whistle", 4, whistle),
    ];
    let with = |parts: &[Part]| [hook.to_vec(), parts.to_vec()].concat();
    [
        (
            "Crown",
            0,
            [(SUB, "808 Drive", 4, drive as Bar)]
                .into_iter()
                .chain(hook.into_iter().filter(|part| part.0 != SUB))
                .chain([
                    (KIT, "Half Time", 4, beat_bar as Bar),
                    (HATS, "Hats", 2, hats),
                    (CHANT, "Chant", TURN, chant),
                    (CLOUD, "Haze", TURN, cloud),
                ])
                .collect(),
        ),
        (
            "Dusk",
            5,
            vec![
                (BRASS, "Hits", TURN, brass as Bar),
                (SUB, "808", TURN, bass),
                (CLOUD, "Haze", TURN, cloud),
            ],
        ),
        (
            "Mirage",
            4,
            vec![
                (WHISTLE, "Whistle", 4, whistle as Bar),
                (TICKS, "Snaps", TURN, ticks),
                (CLOUD, "Haze", TURN, cloud),
            ],
        ),
        ("Throne", 1, hook.to_vec()),
        ("March", 2, with(&[(KIT, "Thuds", TURN, thuds)])),
        (
            "Court",
            11,
            with(&[
                (KIT, "Thuds", TURN, thuds),
                (HATS, "Hats", 2, hats),
                (CHANT, "Chant", TURN, chant),
            ]),
        ),
    ]
}

/// The cloud's filter opens over the Mirage break.
fn break_automation(track: &TrackInfo) -> TimelineAutomationInfo {
    TimelineAutomationInfo {
        track_id: track.id,
        lanes: vec![lane(
            AutomationTarget::InstrumentParam {
                param_index: granular::CUTOFF,
            },
            &[(0, 0.2), (TURN, 0.9)],
        )],
    }
}

fn looped(track: &TrackInfo, name: &str, bars: u32, bar: Bar) -> NoteClipInfo {
    let mut part = clip(track, name, 0, bars, bar);
    part.loop_enabled = true;
    part.loop_end_beats = beat(bars);
    part
}

fn project(band: Band) -> Project {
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
        name: "Sand Throne".to_string(),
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

/// The set as Clips and scenes.
fn live_set() -> Project {
    let band = band();
    let mut clips = Vec::new();
    let mut named = Vec::new();
    for (row, (name, color, parts)) in (0u32..).zip(scenes()) {
        for (track, clip_name, bars, bar) in parts {
            let track = &band.tracks[track];
            let automation = if name == "Mirage" && track.name == "Cloud" {
                vec![break_automation(track)]
            } else {
                Vec::new()
            };
            clips.push(LauncherClipInfo {
                id: ClipId::new(),
                track_id: track.id,
                row,
                timeline: TimelineInfo {
                    note_clips: vec![looped(track, clip_name, bars, bar)],
                    automation,
                    ..TimelineInfo::default()
                },
                launch: Default::default(),
            });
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
    let mut project = project(band);
    project.perform_layout = PerformLayout::Clips;
    project.launcher_clips = clips;
    project.launcher_scenes = named;
    project
}

/// The scenes one after another in Arrange, to render the set.
fn preview() -> Project {
    let band = band();
    let mut note_clips = Vec::new();
    for (index, (_, _, parts)) in (0u32..).zip(scenes()) {
        let from = index * TURN;
        for (track, name, bars, bar) in parts {
            let mut part = clip(&band.tracks[track], name, from, from + TURN, |number| {
                bar((number - from) % bars)
            });
            part.name = name.to_string();
            note_clips.push(part);
        }
    }
    let mut project = project(band);
    project.arrange.note_clips = note_clips;
    project
}

fn main() {
    // A Clip project is kept in a container, written anew each time.
    let save = |path: &std::path::Path, project: Project| {
        if path.exists() {
            std::fs::remove_file(path).expect("replace the earlier file");
        }
        foniq_project_file::project_format_v1::save_project_v1(path, None, project)
            .expect("save demo project");
        println!("wrote {}", path.display());
    };
    save(std::path::Path::new("assets/demo-throne.foniq"), live_set());
    if let Some(path) = std::env::var_os("THRONE_PREVIEW") {
        save(std::path::Path::new(&path), preview());
    }
}
