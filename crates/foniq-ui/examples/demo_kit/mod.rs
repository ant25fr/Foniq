//! What the Drum and Bass demo generators share: drum pitches and the
//! builders of clips, devices, tracks and automation lanes.

use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
use foniq_core::effect::{EffectInfo, EffectType, ParamDescriptor};
use foniq_core::id::{ClipId, EffectId};
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo, TrackKind};
use foniq_core::modulation::{ModDivision, ModShape, ModulationLink, Modulator, ModulatorSettings};
use foniq_core::routing::{ExternalInputId, SidechainAssignment, SourceTap};
use foniq_core::track::{InstrumentStateInfo, TrackInfo};

pub const BAR: f64 = 4.0;

pub const KICK: u8 = 36;
pub const SNARE: u8 = 38;
pub const CLAP: u8 = 39;
pub const HAT: u8 = 42;
pub const OPEN_HAT: u8 = 46;
pub const CYMBAL: u8 = 49;

pub fn beat(bar: u32) -> f64 {
    f64::from(bar) * BAR
}

pub fn note(pitch: u8, velocity: u8, start_beat: f64, duration_beats: f64) -> MidiNote {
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
pub fn clip(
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
pub fn values(descriptors: &[ParamDescriptor], edits: &[(usize, f32)]) -> Vec<f32> {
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

pub fn effect(effect_type: EffectType, edits: &[(usize, f32)]) -> EffectInfo {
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
pub fn ducked_by(source: &TrackInfo, amount: f32, release_ms: f32) -> EffectInfo {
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

pub fn midi_track(name: &str, kind: InstrumentKind, color_index: u8, gain: f32) -> TrackInfo {
    let mut track = TrackInfo::new(name);
    track.kind = TrackKind::Midi;
    track.instrument = Some(kind);
    track.color_index = color_index;
    track.gain = gain;
    track
}

pub fn channel(name: &str, color_index: u8, gain: f32) -> TrackInfo {
    let mut channel = TrackInfo::new(name);
    channel.color_index = color_index;
    channel.gain = gain;
    channel
}

pub fn drum_machine(name: &str, color: u8, gain: f32, edits: &[(usize, f32)]) -> TrackInfo {
    let mut track = midi_track(name, InstrumentKind::AnalogDrums, color, gain);
    let device = foniq_instruments::create_instrument(InstrumentKind::AnalogDrums, 48_000.0);
    track.native_instrument = Some(InstrumentStateInfo::AnalogDrums {
        params: values(device.param_descriptors(), edits),
    });
    track
}

pub fn instrument_values(kind: InstrumentKind, edits: &[(usize, f32)]) -> Vec<f32> {
    let device = foniq_instruments::create_instrument(kind, 48_000.0);
    values(device.param_descriptors(), edits)
}

/// A lane through `(bar, value)` points, `value` from 0 to 1.
pub fn lane(target: AutomationTarget, points: &[(u32, f32)]) -> AutomationLane {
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

pub fn lfo(shape: ModShape, division: ModDivision, links: &[(usize, f32)]) -> Modulator {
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
