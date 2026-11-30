//! Generate the Drum and Bass demo shipped in `assets/`: an original dark,
//! rolling piece played by the built-in instruments only.
//! Run: cargo run -p foniq-ui --example make_dnb_demo

use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
use foniq_core::effect::{EffectInfo, EffectType, ParamDescriptor};
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo, TrackKind};
use foniq_core::modulation::{ModDivision, ModShape, ModulationLink, Modulator, ModulatorSettings};
use foniq_core::routing::{ExternalInputId, SidechainAssignment, SourceTap};
use foniq_core::scale::{Scale, ScaleKind};
use foniq_core::track::{InstrumentStateInfo, TrackInfo};
use foniq_instruments::analog_drums::param as drum;
use foniq_instruments::fm_params::param as fm;
use foniq_instruments::synth_params::{self, param as synth};
use foniq_instruments::wavetable_params::{dest, param as wave};
use foniq_instruments::wavetables::table;
use foniq_project::{Project, TimelineAutomationInfo, TimelineInfo};

const BPM: f64 = 172.0;
const BAR: f64 = 4.0;

// The form, in bars.
const INTRO: u32 = 0;
const BUILD: u32 = 16;
const DROP_1: u32 = 24;
const BREAK: u32 = 56;
const DROP_2: u32 = 72;
const OUTRO: u32 = 96;
const END: u32 = 104;

// MIDI pitches of F Phrygian, around the bass register.
const F1: u8 = 29;
const GB1: u8 = 30;
const AB1: u8 = 32;
const DB1: u8 = 25;
const EB1: u8 = 27;

const KICK: u8 = 36;
const SNARE: u8 = 38;
const CLAP: u8 = 39;
const HAT: u8 = 42;
const OPEN_HAT: u8 = 46;
const LOW_TOM: u8 = 45;
const HIGH_TOM: u8 = 50;
const CYMBAL: u8 = 49;

fn beat(bar: u32) -> f64 {
    f64::from(bar) * BAR
}

fn note(pitch: u8, velocity: u8, start_beat: f64, duration_beats: f64) -> MidiNote {
    MidiNote {
        play: Default::default(),
        pitch,
        velocity,
        start_beat,
        duration_beats,
    }
}

/// A clip from bar `from` to bar `to`, `bar` writing each of its bars from
/// the bar's number in the song.
fn clip(
    track: &TrackInfo,
    name: &str,
    from: u32,
    to: u32,
    bar: impl Fn(u32) -> Vec<MidiNote>,
) -> NoteClipInfo {
    let notes = (from..to)
        .flat_map(|number| {
            let offset = beat(number - from);
            bar(number).into_iter().map(move |mut note| {
                note.start_beat += offset;
                note
            })
        })
        .collect();
    NoteClipInfo {
        start_marker_beats: None,
        id: ClipId::new(),
        track_id: track.id,
        name: name.to_string(),
        position_beats: beat(from),
        duration_beats: beat(to - from),
        notes,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: foniq_core::perform::GrooveGrid::Off,
        scale: None,
        color_index: None,
    }
}

/// Every value of a device: its defaults, with `edits`.
fn values(descriptors: &[ParamDescriptor], edits: &[(usize, f32)]) -> Vec<f32> {
    let mut values: Vec<f32> = descriptors.iter().map(|d| d.default).collect();
    for &(index, value) in edits {
        let range = descriptors[index].min..=descriptors[index].max;
        assert!(
            range.contains(&value),
            "{} cannot be {value}",
            descriptors[index].name
        );
        values[index] = value;
    }
    values
}

fn effect(effect_type: EffectType, edits: &[(usize, f32)]) -> EffectInfo {
    let device = foniq_dsp::factory::create_effect(effect_type, 48_000.0);
    EffectInfo {
        id: EffectId::new(),
        effect_type,
        bypass: false,
        params: values(device.param_descriptors(), edits),
        plugin: None,
        sidechains: Vec::new(),
        inactive_sidechains: Vec::new(),
        rack: None,
    }
}

/// A Duck pulled down by `source`.
fn ducked_by(source: &TrackInfo, amount: f32, release_ms: f32) -> EffectInfo {
    use foniq_dsp::duck::{param, trigger};
    let mut duck = effect(
        EffectType::Duck,
        &[
            (param::TRIGGER, trigger::SIDECHAIN as f32),
            (param::AMOUNT, amount),
            (param::ATTACK, 1.0),
            (param::HOLD, 25.0),
            (param::RELEASE, release_ms),
            (param::THRESHOLD, -30.0),
        ],
    );
    duck.sidechains.push(SidechainAssignment {
        input_id: ExternalInputId(0),
        input_name: "Sidechain".into(),
        source: source.id,
        source_name: source.name.clone(),
        tap: SourceTap::BeforeEffects,
    });
    duck
}

fn midi_track(name: &str, kind: InstrumentKind, color_index: u8, gain: f32) -> TrackInfo {
    let mut track = TrackInfo::new(name);
    track.kind = TrackKind::Midi;
    track.instrument = Some(kind);
    track.color_index = color_index;
    track.gain = gain;
    track
}

fn channel(name: &str, color_index: u8, gain: f32) -> TrackInfo {
    let mut channel = TrackInfo::new(name);
    channel.color_index = color_index;
    channel.gain = gain;
    channel
}

fn drum_machine(name: &str, color: u8, gain: f32, edits: &[(usize, f32)]) -> TrackInfo {
    let mut track = midi_track(name, InstrumentKind::AnalogDrums, color, gain);
    let device = foniq_instruments::create_instrument(InstrumentKind::AnalogDrums, 48_000.0);
    track.native_instrument = Some(InstrumentStateInfo::AnalogDrums {
        params: values(device.param_descriptors(), edits),
    });
    track
}

fn instrument_values(kind: InstrumentKind, edits: &[(usize, f32)]) -> Vec<f32> {
    let device = foniq_instruments::create_instrument(kind, 48_000.0);
    values(device.param_descriptors(), edits)
}

/// A lane through `(bar, value)` points, `value` from 0 to 1.
fn lane(target: AutomationTarget, points: &[(u32, f32)]) -> AutomationLane {
    let mut lane = AutomationLane::new(target);
    for &(bar, value) in points {
        lane.insert_point(AutomationPoint {
            beat: beat(bar),
            value,
            curve: 0.0,
        });
    }
    lane
}

fn lfo(shape: ModShape, division: ModDivision, links: &[(usize, f32)]) -> Modulator {
    Modulator {
        settings: ModulatorSettings {
            shape,
            division,
            ..ModulatorSettings::default()
        },
        links: links
            .iter()
            .map(|&(param_index, amount)| ModulationLink {
                target: AutomationTarget::InstrumentParam { param_index },
                amount,
            })
            .collect(),
    }
}

/// The two-step: kick on the one and the "and" of three, snare on two and four.
fn kick_snare_bar(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(KICK, 127, 0.0, 0.25),
        note(SNARE, 124, 1.0, 0.25),
        note(KICK, 112, 2.5, 0.25),
        note(SNARE, 127, 3.0, 0.25),
    ];
    match bar % 8 {
        3 => notes.push(note(KICK, 88, 1.75, 0.2)),
        7 => {
            notes.push(note(KICK, 96, 0.75, 0.2));
            notes.push(note(SNARE, 84, 3.75, 0.2));
        }
        _ => {}
    }
    notes
}

fn hats_bar(bar: u32) -> Vec<MidiNote> {
    let mut notes: Vec<MidiNote> = (0..16)
        .map(|step| {
            let velocity = match step % 4 {
                0 => 76,
                2 => 98,
                1 => 34,
                _ => 52,
            };
            note(HAT, velocity, f64::from(step) * 0.25, 0.12)
        })
        .collect();
    if bar % 2 == 1 {
        notes[14] = note(OPEN_HAT, 70, 3.5, 0.4);
    }
    notes
}

/// Ghost snares and toms between the main hits, as a chopped break would.
fn break_bar(bar: u32) -> Vec<MidiNote> {
    let mut notes = vec![
        note(SNARE, 38, 0.75, 0.1),
        note(SNARE, 30, 1.75, 0.1),
        note(SNARE, 46, 2.25, 0.1),
        note(SNARE, 32, 3.5, 0.1),
        note(CLAP, 54, 1.0, 0.2),
        note(CLAP, 58, 3.0, 0.2),
    ];
    if bar % 4 == 3 {
        notes.extend([
            note(HIGH_TOM, 72, 2.75, 0.2),
            note(LOW_TOM, 80, 3.25, 0.2),
            note(LOW_TOM, 94, 3.75, 0.2),
        ]);
    }
    notes
}

/// A snare roll getting denser towards the drop.
fn roll_bar(bar: u32) -> Vec<MidiNote> {
    let step = match DROP_1.max(bar + 1) - bar {
        1 => 0.25,
        2 | 3 => 0.5,
        _ => 1.0,
    };
    let hits = (BAR / step) as u32;
    (0..hits)
        .map(|hit| {
            let velocity = 55 + (hit * 60 / hits) as u8;
            note(SNARE, velocity, f64::from(hit) * step, step * 0.5)
        })
        .collect()
}

/// The four-bar bass riff as `(pitch, start, length)` within each bar.
fn riff(bar: u32) -> &'static [(u8, f64, f64)] {
    match bar % 4 {
        0 => &[(F1, 0.0, 2.25), (F1, 2.5, 0.75), (GB1, 3.5, 0.5)],
        1 => &[(F1, 0.0, 1.5), (AB1, 2.5, 0.5), (F1, 3.25, 0.5)],
        2 => &[(DB1, 0.0, 2.25), (DB1, 2.5, 0.75), (EB1, 3.5, 0.5)],
        _ => &[(EB1, 0.0, 0.75), (GB1, 1.5, 0.75), (F1, 2.5, 0.5)],
    }
}

fn sub_bar(bar: u32) -> Vec<MidiNote> {
    riff(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch, 112, start, length))
        .collect()
}

fn reese_bar(bar: u32) -> Vec<MidiNote> {
    riff(bar)
        .iter()
        .map(|&(pitch, start, length)| note(pitch + 12, 108, start, length * 0.96))
        .collect()
}

/// Short growls answering the riff in the gaps it leaves.
fn growl_bar(bar: u32) -> Vec<MidiNote> {
    match bar % 8 {
        1 => vec![note(41, 110, 1.5, 0.2), note(41, 90, 1.75, 0.2)],
        3 => vec![
            note(42, 115, 3.0, 0.2),
            note(41, 100, 3.25, 0.2),
            note(44, 118, 3.5, 0.45),
        ],
        5 => vec![note(53, 96, 1.75, 0.15), note(41, 112, 2.0, 0.4)],
        7 => (0..6)
            .map(|step| {
                note(
                    [41, 42, 41, 44, 42, 53][step],
                    100 + step as u8 * 4,
                    2.5 + step as f64 * 0.25,
                    0.18,
                )
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Four-bar chords: Fm(add9), Gb/F, Dbmaj7, Ebm.
fn pad_bar(bar: u32) -> Vec<MidiNote> {
    if !bar.is_multiple_of(4) {
        return Vec::new();
    }
    let chord: &[u8] = match bar / 4 % 4 {
        0 => &[53, 56, 60, 67],
        1 => &[53, 58, 61, 66],
        2 => &[49, 53, 56, 60],
        _ => &[51, 54, 58, 65],
    };
    chord
        .iter()
        .map(|&pitch| note(pitch, 80, 0.0, 4.0 * BAR - 0.25))
        .collect()
}

fn stab_bar(bar: u32) -> Vec<MidiNote> {
    match bar % 4 {
        1 => vec![note(77, 92, 2.5, 0.2), note(78, 70, 2.75, 0.2)],
        3 => vec![note(72, 84, 0.75, 0.2)],
        _ => Vec::new(),
    }
}

fn drone_bar(from: u32) -> impl Fn(u32) -> Vec<MidiNote> {
    move |bar| {
        if (bar - from).is_multiple_of(8) {
            vec![note(F1 + 12, 90, 0.0, 8.0 * BAR - 0.5)]
        } else {
            Vec::new()
        }
    }
}

fn demo() -> Project {
    // Returns and groups.
    let mut space = channel("Dark Hall", 5, 0.8);
    space.effects.push(effect(
        EffectType::Reverb,
        &[
            (0, 0.86),
            (1, 0.55),
            (2, 1.0),
            (3, 28.0),
            (7, 260.0),
            (8, 6500.0),
        ],
    ));
    let mut echoes = channel("Echo", 6, 0.7);
    echoes.effects.push(effect(
        EffectType::Echo,
        &[(3, 0.52), (4, 1.0), (15, 450.0), (16, 4200.0)],
    ));

    let mut drums = channel("Drums", 0, 0.92);
    drums.is_group = true;
    let drum_filter = effect(EffectType::Filter, &[(0, 20_000.0), (3, 1.0)]);
    let drum_filter_id = drum_filter.id;
    drums.effects = vec![
        drum_filter,
        effect(
            EffectType::Compressor,
            &[(0, -16.0), (1, 3.0), (2, 18.0), (3, 70.0), (4, 3.0)],
        ),
        effect(EffectType::Saturator, &[(0, 4.0), (2, -2.5), (11, 0.0)]),
    ];
    let mut basses = channel("Bass", 2, 0.98);
    basses.is_group = true;

    // Drums.
    let mut kick_snare = drum_machine(
        "Kick & Snare",
        0,
        0.95,
        &[
            (drum::TUNE, 2.0),
            (drum::KICK_DECAY, 0.24),
            (drum::KICK_SWEEP, 0.62),
            (drum::SNARE_DECAY, 0.2),
            (drum::SNARE_SNAP, 0.78),
            (drum::DRIVE, 0.42),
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
            (6, 4.0),
            (7, 3200.0),
            (9, 2.0),
        ],
    )];
    let mut hats = drum_machine(
        "Hats",
        1,
        1.1,
        &[
            (drum::TUNE, 3.0),
            (drum::HAT_DECAY, 0.05),
            (drum::VOLUME_DB, 2.0),
        ],
    );
    hats.pan = 0.56;
    hats.swing_offset = None;
    hats.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 700.0), (9, 3.0)])];
    let mut ghosts = drum_machine(
        "Break Ghosts",
        7,
        0.85,
        &[
            (drum::TUNE, 5.0),
            (drum::SNARE_DECAY, 0.1),
            (drum::SNARE_SNAP, 0.85),
            (drum::TOM_DECAY, 0.2),
            (drum::DRIVE, 0.35),
            (drum::VOLUME_DB, -2.0),
        ],
    );
    ghosts.pan = 0.43;
    ghosts.sends = vec![(space.id, 0.12)];
    let mut crash = drum_machine(
        "Crash",
        8,
        0.45,
        &[(drum::CYMBAL_DECAY, 2.8), (drum::VOLUME_DB, -5.0)],
    );
    crash.sends = vec![(space.id, 0.35)];
    for track in [&mut kick_snare, &mut hats, &mut ghosts, &mut crash] {
        track.output = Some(drums.id);
    }

    // Bass.
    let mut sub = midi_track("Sub", InstrumentKind::SubtractiveSynth, 2, 0.62);
    sub.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: values(
            synth_params::SYNTH_PARAMS,
            &[
                (synth::WAVEFORM, 0.0),
                (synth::ATTACK, 0.006),
                (synth::SUSTAIN, 1.0),
                (synth::RELEASE, 0.05),
                (synth::CUTOFF, 400.0),
                (synth::VOICE_MODE, 2.0),
                (synth::GLIDE, 45.0),
                (synth::VOLUME, 0.75),
            ],
        ),
    });
    sub.effects = vec![ducked_by(&kick_snare, 0.9, 110.0)];

    let mut reese = midi_track("Reese", InstrumentKind::WavetableSynth, 3, 0.98);
    reese.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(
            InstrumentKind::WavetableSynth,
            &[
                (wave::OSC_A, table::BASIC_SHAPES as f32),
                (1, 0.66),
                (3, 22.0),
                (4, 3.0),
                (5, 0.8),
                (7, table::BASIC_SHAPES as f32),
                (8, 0.66),
                (10, 34.0),
                (11, 2.0),
                (12, 0.7),
                (wave::FILTER_TYPE, 1.0),
                (wave::CUTOFF, 1300.0),
                (wave::RESONANCE, 0.32),
                (wave::DRIVE, 0.55),
                (wave::ATTACK, 0.008),
                (wave::SUSTAIN, 1.0),
                (wave::RELEASE, 0.06),
                (wave::VOICES, 1.0),
                (wave::OUTPUT_DB, -3.0),
            ],
        ),
    });
    reese.modulators = vec![
        lfo(
            ModShape::Triangle,
            ModDivision::TwoBars,
            &[(wave::CUTOFF, 0.07)],
        ),
        lfo(ModShape::Sine, ModDivision::Half, &[(1, 0.12), (10, 0.15)]),
    ];
    reese.effects = vec![
        effect(EffectType::Saturator, &[(0, 11.0), (2, -7.0), (11, 0.0)]),
        effect(
            EffectType::Phaser,
            &[(0, 0.18), (1, 0.75), (2, 0.55), (3, 0.45), (4, 550.0)],
        ),
        effect(
            EffectType::Eq,
            &[
                (17, 1.0),
                (18, 105.0),
                (3, -3.0),
                (4, 320.0),
                (6, 2.5),
                (7, 1500.0),
            ],
        ),
        effect(EffectType::StereoWidener, &[(0, 1.45), (1, 160.0)]),
        ducked_by(&kick_snare, 0.7, 130.0),
    ];

    let mut growl = midi_track("Neuro Growl", InstrumentKind::FmSynth, 4, 0.22);
    growl.native_instrument = Some(InstrumentStateInfo::FmSynth {
        params: instrument_values(
            InstrumentKind::FmSynth,
            &[
                (0, 1.0),
                (3, 0.45),
                (7, 0.8),
                (8, 0.05),
                (9, 1.5),
                (11, -7.0),
                (15, 0.18),
                (16, 0.35),
                (18, 3.0),
                (20, -16.0),
                (24, 0.12),
                (25, 0.2),
                (fm::BRIGHTNESS, 0.72),
                (44, 2.0),
                (45, -10.0),
            ],
        ),
    });
    growl.modulators = vec![lfo(
        ModShape::SawDown,
        ModDivision::Eighth,
        &[(fm::BRIGHTNESS, 0.28)],
    )];
    growl.effects = vec![
        effect(EffectType::Drive, &[(0, 0.6), (1, 0.55), (2, 0.8)]),
        effect(
            EffectType::Filter,
            &[(0, 2600.0), (1, 2.2), (6, 1.0), (7, 5.0), (8, 1.8)],
        ),
    ];
    growl.sends = vec![(echoes.id, 0.1)];
    for track in [&mut sub, &mut reese, &mut growl] {
        track.output = Some(basses.id);
    }

    // Atmosphere.
    let mut pad = midi_track("Dark Pad", InstrumentKind::WavetableSynth, 5, 0.5);
    pad.native_instrument = Some(InstrumentStateInfo::WavetableSynth {
        params: instrument_values(
            InstrumentKind::WavetableSynth,
            &[
                (wave::OSC_A, table::FORMANT as f32),
                (1, 0.25),
                (3, 14.0),
                (4, 2.0),
                (7, table::BASIC_SHAPES as f32),
                (8, 0.66),
                (10, 18.0),
                (11, 2.0),
                (12, 0.45),
                (wave::FILTER_TYPE, 1.0),
                (wave::CUTOFF, 1500.0),
                (wave::ATTACK, 1.6),
                (wave::SUSTAIN, 0.85),
                (wave::RELEASE, 2.4),
                (wave::LFO_RATE, 0.09),
                (wave::LFO_AMOUNT, 0.3),
                (wave::LFO_DEST, dest::OSC_A_POSITION as f32),
                (wave::OUTPUT_DB, -11.0),
                (wave::VOICES, 5.0),
            ],
        ),
    });
    pad.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 180.0)])];
    pad.sends = vec![(space.id, 0.55)];

    let mut stab = midi_track("Signal", InstrumentKind::FmSynth, 6, 0.42);
    stab.native_instrument = Some(InstrumentStateInfo::FmSynth {
        params: instrument_values(
            InstrumentKind::FmSynth,
            &[
                (6, 0.22),
                (7, 0.0),
                (8, 0.3),
                (9, 3.5),
                (11, -10.0),
                (15, 0.12),
                (16, 0.0),
                (fm::BRIGHTNESS, 0.55),
                (45, -5.0),
            ],
        ),
    });
    stab.sends = vec![(space.id, 0.4), (echoes.id, 0.5)];

    let mut drone = midi_track("Engine Drone", InstrumentKind::SubtractiveSynth, 9, 0.14);
    drone.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: values(
            synth_params::SYNTH_PARAMS,
            &[
                (synth::WAVEFORM, 1.0),
                (synth::ATTACK, 2.0),
                (synth::SUSTAIN, 1.0),
                (synth::RELEASE, 3.0),
                (synth::CUTOFF, 420.0),
                (synth::RESONANCE, 3.5),
                (synth::VOLUME, 0.4),
                (synth::WAVEFORM_2, 1.0),
                (synth::DETUNE_2, 0.12),
                (synth::LEVEL_2, 0.8),
                (synth::NOISE, 0.35),
                (synth::LFO_RATE, 0.07),
                (synth::LFO_AMOUNT, 0.3),
            ],
        ),
    });
    drone.effects = vec![effect(EffectType::Eq, &[(17, 1.0), (18, 75.0)])];
    drone.sends = vec![(space.id, 0.3)];

    let mut riser = midi_track("Riser", InstrumentKind::SubtractiveSynth, 10, 0.45);
    riser.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: values(
            synth_params::SYNTH_PARAMS,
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
        ),
    });
    riser.sends = vec![(space.id, 0.4)];

    // Arrangement.
    let mut note_clips = vec![
        clip(&kick_snare, "Roll", BUILD, DROP_1, roll_bar),
        clip(&kick_snare, "Two Step", DROP_1, BREAK, kick_snare_bar),
        clip(&kick_snare, "Two Step", DROP_2, OUTRO, kick_snare_bar),
        clip(&kick_snare, "Last Hits", OUTRO, OUTRO + 4, kick_snare_bar),
        clip(&hats, "Distant Hats", INTRO + 8, DROP_1, hats_bar),
        clip(&hats, "Rollers", DROP_1, BREAK, hats_bar),
        clip(&hats, "Rollers", DROP_2, END, hats_bar),
        clip(&ghosts, "Ghosts", DROP_1 + 8, BREAK, break_bar),
        clip(&ghosts, "Ghosts", DROP_2, OUTRO, break_bar),
        clip(&sub, "Sub", DROP_1, BREAK, sub_bar),
        clip(&sub, "Sub", DROP_2, OUTRO, sub_bar),
        clip(&reese, "Reese", DROP_1, BREAK, reese_bar),
        clip(&reese, "Reese", DROP_2, OUTRO, reese_bar),
        clip(&growl, "Answers", DROP_1 + 16, BREAK, growl_bar),
        clip(&growl, "Answers", DROP_2, OUTRO, growl_bar),
        clip(&pad, "Cold Chords", INTRO, DROP_1, pad_bar),
        clip(&pad, "Cold Chords", BREAK, DROP_2, pad_bar),
        clip(&pad, "Cold Chords", OUTRO, END, pad_bar),
        clip(&stab, "Signals", INTRO + 4, BUILD, stab_bar),
        clip(&stab, "Signals", DROP_1 + 16, BREAK, stab_bar),
        clip(&stab, "Signals", BREAK + 4, DROP_2, stab_bar),
        clip(&drone, "Drone", INTRO, BUILD + 8, drone_bar(INTRO)),
        clip(&drone, "Drone", BREAK, DROP_2, drone_bar(BREAK)),
        clip(&drone, "Drone", OUTRO, END, drone_bar(OUTRO)),
    ];
    for (from, to) in [(BUILD, DROP_1), (DROP_2 - 8, DROP_2)] {
        note_clips.push(clip(&riser, "Rise", from, to, move |bar| {
            if bar == from {
                vec![note(65, 100, 0.0, beat(to - from) - 0.05)]
            } else {
                Vec::new()
            }
        }));
    }
    for at in [DROP_1, DROP_1 + 16, DROP_2, DROP_2 + 16, OUTRO] {
        note_clips.push(clip(&crash, "Impact", at, at + 2, move |bar| {
            if bar == at {
                vec![note(CYMBAL, 112, 0.0, 4.0), note(KICK, 127, 0.0, 0.5)]
            } else {
                Vec::new()
            }
        }));
    }

    // Automation: the build opens filters, the drops hold them open.
    let filter_cutoff = AutomationTarget::EffectParam {
        effect_id: drum_filter_id,
        param_index: 0,
    };
    // A cutoff lane runs linearly from 20 Hz to 20 kHz.
    let hz = |hz: f32| (hz - 20.0) / 19_980.0;
    let pad_cutoff = AutomationTarget::InstrumentParam {
        param_index: wave::CUTOFF,
    };
    let synth_cutoff = AutomationTarget::InstrumentParam {
        param_index: synth::CUTOFF,
    };
    let automation = vec![
        TimelineAutomationInfo {
            track_id: drums.id,
            lanes: vec![lane(
                filter_cutoff,
                &[
                    (INTRO, hz(1100.0)),
                    (BUILD, hz(1400.0)),
                    (DROP_1 - 1, hz(7000.0)),
                    (DROP_1, 1.0),
                    (OUTRO, 1.0),
                    (END, hz(700.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: pad.id,
            lanes: vec![lane(
                pad_cutoff,
                &[
                    (INTRO, hz(500.0)),
                    (BUILD, hz(1800.0)),
                    (DROP_1, hz(4200.0)),
                    (BREAK, hz(900.0)),
                    (DROP_2, hz(4200.0)),
                    (OUTRO, hz(1600.0)),
                    (END, hz(300.0)),
                ],
            )],
        },
        TimelineAutomationInfo {
            track_id: riser.id,
            lanes: vec![lane(
                synth_cutoff,
                &[
                    (BUILD, hz(300.0)),
                    (DROP_1, hz(8000.0)),
                    (DROP_2 - 8, hz(300.0)),
                    (DROP_2, hz(9000.0)),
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
        armed_midi_track: None,
        demonstration: true,
        time_signatures: Default::default(),
        midi_mappings: Vec::new(),
        cue_markers,
        key: Some(Scale {
            root: 5,
            kind: ScaleKind::Phrygian,
        }),
        reduced_latency_monitoring: false,
        master: Some(master),
        name: "Event Horizon".to_string(),
        bpm: BPM,
        groove_profile: foniq_core::perform::GrooveProfile::default(),
        swing: foniq_core::perform::SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![
            kick_snare, hats, ghosts, crash, sub, reese, growl, pad, stab, drone, riser,
        ],
        buses: vec![drums, basses, space, echoes],
        arrange: TimelineInfo {
            note_clips,
            automation,
            ..TimelineInfo::default()
        },
        sections: Vec::new(),
        perform_layout: Default::default(),
        launcher_clips: Vec::new(),
        launcher_tracks: Vec::new(),
        track_heights: Vec::new(),
    }
}

fn main() {
    let path = std::path::Path::new("assets/demo-dnb.fon");
    demo().save_to_file(path).expect("save demo project");
    println!("wrote {}", path.display());
}
