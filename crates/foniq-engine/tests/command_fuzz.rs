//! Random command sequences must never panic the engine or put non-finite
//! samples in its output. Every failure prints its seed so it replays alone.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
use foniq_core::effect::{EffectInfo, EffectType};
use foniq_core::id::{ClipId, EffectId, LaneId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote};
use foniq_core::midi_effects::{
    ArpPattern, ArpRate, Arpeggiator, Humanize, MidiEffects, VelocityShape,
};
use foniq_core::perform::GrooveGrid;
use foniq_core::perform::{ClipLaunchMode, MusicalBoundary};
use foniq_core::rack::{MacroMapping, RackChain, RackDevice, RackState};
use foniq_core::routing::{RoutingChannel, RoutingEffect};
use foniq_core::scale::{ChordKind, Scale, ScaleKind};
use foniq_engine::clip_insertion::{
    PreparedAutomationLaneInsertion, PreparedClipInsertion, PreparedNoteClipInsertion,
    PreparedNoteInsertion,
};
use foniq_engine::commands::EngineCommand;
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};
use foniq_engine::events::EngineEvent;
use foniq_engine::playback_source::{EngineClip, PreparedClipPlayback, PreparedPlaybackSource};
use foniq_engine::routing::PreparedRouting;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

const MAX_FRAMES: usize = 512;
const SEEDS: u64 = 200;
/// `FONIQ_FUZZ_SEEDS=5000 cargo test ...` runs a longer pass, as a nightly job would.
fn seed_count() -> u64 {
    std::env::var("FONIQ_FUZZ_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(SEEDS)
}

/// The seeds to run: `FONIQ_FUZZ_FIRST` (default 1) and the `count` after it.
/// The nightly run moves it each day, so each night explores seeds not seen before.
fn seed_range(count: u64) -> std::ops::RangeInclusive<u64> {
    let first = std::env::var("FONIQ_FUZZ_FIRST")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1u64);
    first..=first.saturating_add(count.saturating_sub(1))
}
static LOUD_BLOCKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const STEPS: usize = 150;
/// A bounded gain chain cannot honestly exceed this; a larger sample is a bug.
const SANE_PEAK: f32 = 1.0e4;

/// Small deterministic generator: no dependency, and a seed replays exactly.
struct Rng(u64, bool);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    /// A value a user could reach, with edges over-represented.
    fn amount(&mut self) -> f32 {
        if self.1 && self.chance(8) {
            return [f32::NAN, f32::INFINITY, f32::NEG_INFINITY][self.below(3) as usize];
        }
        match self.below(8) {
            0 => 0.0,
            1 => 1.0,
            2 => -1.0,
            3 => 4.0,
            4 => 1.0e-7,
            _ => self.below(10_001) as f32 / 10_000.0 * 2.0,
        }
    }
    fn position(&mut self) -> u64 {
        match self.below(6) {
            0 => 0,
            1 => 1,
            2 => u32::MAX as u64,
            3 => 1 << 40,
            _ => self.below(200_000),
        }
    }
    /// A beat position or length, the way a damaged file or a bug could give one.
    fn beats(&mut self) -> f64 {
        if self.1 && self.chance(15) {
            return [f64::NAN, f64::INFINITY, f64::NEG_INFINITY][self.below(3) as usize];
        }
        match self.below(9) {
            0 => 0.0,
            1 => -1.0,
            2 => 1.0e-9,
            3 => 1.0e12,
            4 => -1.0e12,
            5 => 0.25,
            _ => self.below(640) as f64 / 10.0,
        }
    }
    fn note(&mut self) -> MidiNote {
        MidiNote {
            pitch: [0, 21, 60, 127, 128, 200, 255][self.below(7) as usize],
            velocity: [0, 1, 100, 127, 128, 255][self.below(6) as usize],
            start_beat: self.beats(),
            duration_beats: self.beats(),
            play: Default::default(),
        }
    }

    /// A sample of the odd shapes a loader can hand over.
    fn sample(&mut self) -> Arc<DecodedAudio> {
        let frames = [0usize, 1, 2, 100, 4_410, 44_100][self.below(6) as usize];
        let channels = [0usize, 1, 2, 6][self.below(4) as usize];
        let sample_rate = [1u32, 8_000, 44_100, 384_000][self.below(4) as usize];
        Arc::new(DecodedAudio {
            channels: (0..channels).map(|_| vec![0.3; frames]).collect(),
            sample_rate,
        })
    }
    fn rack(&mut self) -> RackState {
        let kinds: Vec<EffectType> = EffectType::all()
            .iter()
            .copied()
            .filter(|kind| !matches!(kind, EffectType::Rack | EffectType::Grid))
            .collect();
        let chains = (0..1 + self.below(3))
            .map(|_| RackChain {
                devices: (0..self.below(5))
                    .map(|_| RackDevice {
                        effect_type: kinds[self.below(kinds.len() as u64) as usize],
                        params: (0..self.below(20)).map(|_| self.amount()).collect(),
                        bypass: self.chance(20),
                    })
                    .collect(),
            })
            .collect();
        let mappings = (0..self.below(4))
            .map(|_| MacroMapping {
                macro_index: self.below(12) as u8,
                chain: self.below(5) as u8,
                device: self.below(6) as u8,
                param: self.below(30) as u8,
                min: self.amount(),
                max: self.amount(),
            })
            .collect();
        RackState { chains, mappings }
    }

    fn boundary(&mut self) -> MusicalBoundary {
        [
            MusicalBoundary::Immediate,
            MusicalBoundary::Sixteenth,
            MusicalBoundary::Eighth,
            MusicalBoundary::OneBeat,
            MusicalBoundary::OneBar,
            MusicalBoundary::TwoBars,
            MusicalBoundary::FourBars,
            MusicalBoundary::EightBars,
            MusicalBoundary::SixteenBars,
        ][self.below(9) as usize]
    }

    fn midi_effects(&mut self) -> MidiEffects {
        const CHORDS: [ChordKind; 9] = [
            ChordKind::Off,
            ChordKind::Octave,
            ChordKind::Fifth,
            ChordKind::Major,
            ChordKind::Minor,
            ChordKind::Sus4,
            ChordKind::Seventh,
            ChordKind::ScaleTriad,
            ChordKind::ScaleSeventh,
        ];
        const SCALES: [ScaleKind; 12] = [
            ScaleKind::Major,
            ScaleKind::Minor,
            ScaleKind::HarmonicMinor,
            ScaleKind::MelodicMinor,
            ScaleKind::Dorian,
            ScaleKind::Phrygian,
            ScaleKind::Lydian,
            ScaleKind::Mixolydian,
            ScaleKind::Locrian,
            ScaleKind::MajorPentatonic,
            ScaleKind::MinorPentatonic,
            ScaleKind::Blues,
        ];
        MidiEffects {
            chord: CHORDS[self.below(9) as usize],
            scale: self.chance(50).then(|| Scale {
                root: self.below(256) as u8,
                kind: SCALES[self.below(12) as usize],
            }),
            follow_key: self.chance(30),
            arpeggiator: self.chance(60).then(|| Arpeggiator {
                rate: ArpRate::ALL[self.below(5) as usize],
                pattern: ArpPattern::ALL[self.below(4) as usize],
                octaves: self.below(256) as u8,
                gate: self.below(256) as u8,
            }),
            velocity: VelocityShape {
                drive: self.below(256) as u8 as i8,
                low: self.below(256) as u8,
                high: self.below(256) as u8,
                random: self.below(256) as u8,
            },
            humanize: Humanize {
                timing_ms: self.below(256) as u8,
                velocity: self.below(256) as u8,
            },
        }
    }
    fn bpm(&mut self) -> f64 {
        if self.1 && self.chance(15) {
            return [f64::NAN, f64::INFINITY, f64::NEG_INFINITY][self.below(3) as usize];
        }
        match self.below(6) {
            0 => 0.0,
            1 => 1.0,
            2 => 999.0,
            3 => -120.0,
            _ => 20.0 + self.below(280) as f64,
        }
    }
}

struct World {
    engine: AudioEngine,
    commands: rtrb::Producer<EngineCommand>,
    events: rtrb::Consumer<EngineEvent>,
    tracks: Vec<TrackId>,
    buses: Vec<TrackId>,
    clips: Vec<(TrackId, ClipId)>,
    note_clips: Vec<(TrackId, ClipId)>,
    /// Each channel's effects in order: routing must list them or they never run.
    chains: std::collections::HashMap<TrackId, Vec<EffectId>>,
    lanes: Vec<(TrackId, LaneId)>,
    rate: u32,
    requests: u64,
    /// Open rebuilds: the engine asserts, in debug, that an End has its Begin.
    rebuilds: u32,
    log: Vec<String>,
}

impl World {
    fn new() -> Self {
        let (engine, commands, events) = AudioEngine::new();
        World {
            engine,
            commands,
            events,
            tracks: Vec::new(),
            buses: Vec::new(),
            clips: Vec::new(),
            note_clips: Vec::new(),
            chains: Default::default(),
            lanes: Vec::new(),
            rate: 44_100,
            requests: 0,
            rebuilds: 0,
            log: Vec::new(),
        }
    }

    fn send(&mut self, label: &str, command: EngineCommand) {
        self.log.push(label.to_string());
        // A full queue is a legitimate answer; the UI retries later.
        let _ = self.commands.push(command);
    }

    fn reroute(&mut self) {
        let model: Vec<_> = self
            .tracks
            .iter()
            .chain(&self.buses)
            .copied()
            .chain([TrackId::MASTER])
            .map(|id| RoutingChannel {
                id,
                is_bus: id.is_master() || self.buses.contains(&id),
                sends: Vec::new(),
                effects: self
                    .chains
                    .get(&id)
                    .into_iter()
                    .flatten()
                    .map(|&id| RoutingEffect {
                        id,
                        inputs: vec![],
                        assignments: vec![],
                        inactive_inputs: vec![],
                    })
                    .collect(),
                output: None,
                midi_from: None,
            })
            .collect();
        if let Ok(routing) = PreparedRouting::prepare(&model, MAX_FRAMES) {
            self.send("SetRouting", EngineCommand::SetRouting(routing));
        }
    }

    fn pick_track(&mut self, rng: &mut Rng) -> TrackId {
        // Sometimes a track that does not exist: stale ids reach the engine.
        if self.tracks.is_empty() || rng.chance(10) {
            TrackId::new()
        } else {
            self.tracks[rng.below(self.tracks.len() as u64) as usize]
        }
    }

    fn pick_clip(&mut self, rng: &mut Rng) -> (TrackId, ClipId) {
        if self.clips.is_empty() || rng.chance(10) {
            (self.pick_track(rng), ClipId::new())
        } else {
            self.clips[rng.below(self.clips.len() as u64) as usize]
        }
    }

    /// A track or a bus, now and then one that is gone.
    fn pick_channel(&mut self, rng: &mut Rng) -> TrackId {
        let all: Vec<TrackId> = self.tracks.iter().chain(&self.buses).copied().collect();
        if all.is_empty() || rng.chance(5) {
            TrackId::MASTER
        } else {
            all[rng.below(all.len() as u64) as usize]
        }
    }

    /// An effect that exists, now and then one that does not.
    fn pick_effect(&mut self, rng: &mut Rng) -> (TrackId, EffectId) {
        let owned: Vec<(TrackId, EffectId)> = self
            .chains
            .iter()
            .flat_map(|(track, chain)| chain.iter().map(|id| (*track, *id)))
            .collect();
        if owned.is_empty() || rng.chance(8) {
            (self.pick_track(rng), EffectId::new())
        } else {
            owned[rng.below(owned.len() as u64) as usize]
        }
    }

    fn pick_note_clip(&mut self, rng: &mut Rng) -> (TrackId, ClipId) {
        if self.note_clips.is_empty() || rng.chance(10) {
            (self.pick_track(rng), ClipId::new())
        } else {
            self.note_clips[rng.below(self.note_clips.len() as u64) as usize]
        }
    }

    /// Instruments and MIDI notes: the other half of what the UI sends.
    fn step_music(&mut self, rng: &mut Rng) {
        const KINDS: [InstrumentKind; 11] = [
            InstrumentKind::SubtractiveSynth,
            InstrumentKind::Sampler,
            InstrumentKind::DrumRack,
            InstrumentKind::WavetableSynth,
            InstrumentKind::FmSynth,
            InstrumentKind::PluckedString,
            InstrumentKind::AnalogDrums,
            InstrumentKind::Mallets,
            InstrumentKind::HybridSynth,
            InstrumentKind::GranularSynth,
            InstrumentKind::Grid,
        ];
        let track_id = self.pick_track(rng);
        match rng.below(38) {
            0 | 1 => {
                let kind = KINDS[rng.below(KINDS.len() as u64) as usize];
                let rate = self.rate;
                self.send(
                    "SetInstrument",
                    EngineCommand::set_built_in_instrument(track_id, kind, rate),
                );
            }
            2 => self.send(
                "RemoveTrackInstrument",
                EngineCommand::RemoveTrackInstrument(track_id),
            ),
            3 | 4 => {
                let clip_id = ClipId::new();
                self.note_clips.push((track_id, clip_id));
                let (loop_start, loop_end) = (rng.beats(), rng.beats());
                let insertion = PreparedNoteClipInsertion::new(
                    clip_id,
                    rng.beats(),
                    rng.beats(),
                    rng.beats(),
                    rng.chance(50),
                    loop_start,
                    loop_end,
                    GrooveGrid::Sixteenth,
                );
                self.send(
                    "AddNoteClip",
                    EngineCommand::AddNoteClip {
                        track_id,
                        insertion,
                    },
                );
            }
            5 => {
                let (track_id, clip_id) = self.pick_note_clip(rng);
                self.note_clips
                    .retain(|entry| *entry != (track_id, clip_id));
                self.send(
                    "RemoveNoteClip",
                    EngineCommand::RemoveNoteClip(track_id, clip_id),
                );
            }
            6 => {
                let (track_id, clip_id) = self.pick_note_clip(rng);
                let new_position_beats = rng.beats();
                self.send(
                    "MoveNoteClip",
                    EngineCommand::MoveNoteClip {
                        track_id,
                        clip_id,
                        new_position_beats,
                    },
                );
            }
            7 => {
                let (track_id, clip_id) = self.pick_note_clip(rng);
                self.send(
                    "SetNoteClipBounds",
                    EngineCommand::SetNoteClipBounds {
                        track_id,
                        clip_id,
                        duration_beats: rng.beats(),
                        start_marker_beats: rng.beats(),
                        loop_start_beats: rng.beats(),
                        loop_end_beats: rng.beats(),
                    },
                );
            }
            8 => {
                let (track_id, clip_id) = self.pick_note_clip(rng);
                let enabled = rng.chance(50);
                self.send(
                    "SetNoteClipLoop",
                    EngineCommand::SetNoteClipLoop {
                        track_id,
                        clip_id,
                        enabled,
                        loop_start_beats: rng.beats(),
                        loop_end_beats: rng.beats(),
                    },
                );
            }
            9..=11 => {
                let (track_id, clip_id) = self.pick_note_clip(rng);
                let insertion = PreparedNoteInsertion::new(rng.note());
                self.send(
                    "AddNote",
                    EngineCommand::AddNote {
                        track_id,
                        clip_id,
                        insertion,
                    },
                );
            }
            12 => {
                let (track_id, clip_id) = self.pick_note_clip(rng);
                let note_index = rng.below(12) as usize;
                self.send(
                    "RemoveNote",
                    EngineCommand::RemoveNote {
                        track_id,
                        clip_id,
                        note_index,
                    },
                );
            }
            13 => {
                let (track_id, clip_id) = self.pick_note_clip(rng);
                let (note_index, note) = (rng.below(12) as usize, rng.note());
                self.send(
                    "EditNote",
                    EngineCommand::EditNote {
                        track_id,
                        clip_id,
                        note_index,
                        note,
                    },
                );
            }
            14 => {
                let param_index = [0, 1, 5, 20, 63, 300][rng.below(6) as usize];
                let value = rng.amount();
                self.send(
                    "SetInstrumentParam",
                    EngineCommand::SetInstrumentParam {
                        track_id,
                        param_index,
                        value,
                    },
                );
            }
            15 => {
                let pitch = rng.note().pitch;
                let velocity = rng.note().velocity;
                let on = rng.chance(60);
                if on {
                    self.send(
                        "ExternalNoteOn",
                        EngineCommand::ExternalNoteOn {
                            track_id,
                            pitch,
                            velocity,
                        },
                    );
                } else {
                    self.send(
                        "ExternalNoteOff",
                        EngineCommand::ExternalNoteOff { track_id, pitch },
                    );
                }
            }
            16 => {
                let (pitch, velocity) = (rng.note().pitch, rng.note().velocity);
                let on = rng.chance(60);
                self.send(
                    "AuditionNote",
                    EngineCommand::AuditionNote {
                        track_id,
                        pitch,
                        velocity,
                        on,
                    },
                );
            }
            17 => {
                let semitones = rng.amount() * 24.0;
                self.send(
                    "ExternalPitchBend",
                    EngineCommand::ExternalPitchBend {
                        track_id,
                        semitones,
                    },
                );
            }
            18 => {
                let amount = rng.amount();
                self.send(
                    "ExternalModulation",
                    EngineCommand::ExternalModulation { track_id, amount },
                );
            }
            20..=22 => {
                let owner = self.pick_channel(rng);
                let effect_id = EffectId::new();
                let effect_type =
                    EffectType::all()[rng.below(EffectType::all().len() as u64) as usize];
                let rate = self.rate;
                self.chains.entry(owner).or_default().push(effect_id);
                self.send(
                    "InsertEffect",
                    EngineCommand::insert_built_in_effect(owner, effect_id, effect_type, rate),
                );
                self.reroute();
            }
            23 => {
                let (owner, effect_id) = self.pick_effect(rng);
                if let Some(chain) = self.chains.get_mut(&owner) {
                    chain.retain(|id| *id != effect_id);
                }
                self.send(
                    "RemoveEffect",
                    EngineCommand::RemoveEffect(owner, effect_id),
                );
                self.reroute();
            }
            24 | 25 => {
                let (track_id, effect_id) = self.pick_effect(rng);
                let param_index = [0, 1, 2, 3, 7, 12, 40, 300][rng.below(8) as usize];
                let value = rng.amount();
                self.send(
                    "SetEffectParam",
                    EngineCommand::SetEffectParam {
                        track_id,
                        effect_id,
                        param_index,
                        value,
                    },
                );
            }
            26 => {
                let (track_id, effect_id) = self.pick_effect(rng);
                if rng.chance(70) {
                    let bypass = rng.chance(50);
                    self.send(
                        "SetEffectBypass",
                        EngineCommand::SetEffectBypass {
                            track_id,
                            effect_id,
                            bypass,
                        },
                    );
                } else {
                    let new_index = rng.below(6) as usize;
                    if let Some(chain) = self.chains.get_mut(&track_id) {
                        if let Some(at) = chain.iter().position(|id| *id == effect_id) {
                            let id = chain.remove(at);
                            chain.insert(new_index.min(chain.len()), id);
                        }
                    }
                    self.send(
                        "MoveEffect",
                        EngineCommand::MoveEffect {
                            track_id,
                            effect_id,
                            new_index,
                        },
                    );
                    self.reroute();
                }
            }
            27 => {
                let kind = if rng.chance(50) {
                    InstrumentKind::Sampler
                } else {
                    InstrumentKind::DrumRack
                };
                let rate = self.rate;
                self.send(
                    "SetInstrument",
                    EngineCommand::set_built_in_instrument(track_id, kind, rate),
                );
                let sample = rng.sample();
                self.send(
                    "LoadSamplerSample",
                    EngineCommand::LoadSamplerSample {
                        track_id,
                        sample,
                        sample_name: "fuzz".into(),
                    },
                );
            }
            28 | 29 => {
                let sample = rng.sample();
                let spec = foniq_instruments::sampler_zones::SampleZoneSpec {
                    root: rng.below(256) as u8,
                    key_low: rng.below(256) as u8,
                    key_high: rng.below(256) as u8,
                    velocity_low: rng.below(256) as u8,
                    velocity_high: rng.below(256) as u8,
                };
                self.send(
                    "AddSamplerZone",
                    EngineCommand::AddSamplerZone {
                        track_id,
                        sample,
                        sample_name: "zone".into(),
                        spec,
                    },
                );
            }
            30 => {
                let index = rng.below(100) as usize;
                self.send(
                    "RemoveSamplerZone",
                    EngineCommand::RemoveSamplerZone { track_id, index },
                );
            }
            31 | 32 => {
                let pad_index = [0usize, 1, 15, 16, 127, 128, 1000][rng.below(7) as usize];
                let sample = rng.sample();
                self.send(
                    "LoadDrumRackPadSample",
                    EngineCommand::LoadDrumRackPadSample {
                        track_id,
                        pad_index,
                        sample,
                        sample_name: "pad".into(),
                    },
                );
            }
            33 => {
                let pad_index = rng.below(20) as usize;
                self.send(
                    "ClearDrumRackPad",
                    EngineCommand::ClearDrumRackPad {
                        track_id,
                        pad_index,
                    },
                );
            }
            34 => {
                let pad_index = rng.below(20) as usize;
                let mut params = [0.0; foniq_instruments::sampler::param::COUNT];
                for value in &mut params {
                    *value = rng.amount();
                }
                let state = foniq_instruments::PreparedDrumPadState {
                    name: rng.chance(50).then(|| "pad".to_string()),
                    params,
                    choke_group: rng.chance(50).then(|| rng.below(256) as u8),
                };
                self.send(
                    "SetDrumRackPadState",
                    EngineCommand::SetDrumRackPadState {
                        track_id,
                        pad_index,
                        state,
                    },
                );
            }
            35 => {
                let pad_index = rng.below(20) as usize;
                let param_index = rng.below(60) as usize;
                let value = rng.amount();
                self.send(
                    "SetDrumRackPadParam",
                    EngineCommand::SetDrumRackPadParam {
                        track_id,
                        pad_index,
                        param_index,
                        value,
                    },
                );
            }
            36 => {
                let owner = self.pick_channel(rng);
                let effect_id = EffectId::new();
                let rack = rng.rack();
                let info = EffectInfo {
                    grid: None,
                    id: effect_id,
                    effect_type: EffectType::Rack,
                    bypass: false,
                    params: (0..rng.below(10)).map(|_| rng.amount()).collect(),
                    plugin: None,
                    sidechains: Vec::new(),
                    inactive_sidechains: Vec::new(),
                    rack: Some(rack),
                };
                let effect = foniq_dsp::factory::create_effect_from_info(&info, self.rate as f32);
                self.chains.entry(owner).or_default().push(effect_id);
                self.send(
                    "InsertRack",
                    EngineCommand::InsertEffect {
                        track_id: owner,
                        effect_id,
                        effect,
                        position: None,
                    },
                );
                self.reroute();
            }
            _ => match rng.below(3) {
                0 => self.send("AllNotesOff", EngineCommand::AllNotesOff),
                1 => {
                    self.rebuilds += 1;
                    self.send("BeginContentRebuild", EngineCommand::BeginContentRebuild);
                }
                _ if self.rebuilds > 0 => {
                    self.rebuilds -= 1;
                    self.send("EndContentRebuild", EngineCommand::EndContentRebuild);
                }
                _ => {}
            },
        }
    }

    /// A Clip as the launcher prepares it: audio, bounds and mode, all of them
    /// possibly odd, and now and then a stop or a source that names another Clip.
    fn prepared_clip(&mut self, rng: &mut Rng, track_id: TrackId) -> Box<PreparedClipPlayback> {
        self.requests += if rng.chance(15) { 0 } else { 1 };
        let request_id = self.requests;
        if rng.chance(15) {
            return PreparedClipPlayback::stop(track_id, request_id);
        }
        let id = ClipId::new();
        let audio = rng.sample();
        let frames = audio.channels.first().map_or(0, Vec::len) as u64;
        let loop_end = rng.below(frames + 3);
        let clip = EngineClip {
            gain_envelope: Default::default(),
            muted: rng.chance(10),
            tempo_rate: [1.0, 0.5, 2.0, 0.0, -1.0, 1.0e9][rng.below(6) as usize],
            follows_tempo: rng.chance(30),
            audition: rng.chance(5),
            id,
            audio,
            position: rng.position().min(1 << 20),
            source_offset: rng.below(frames + 3),
            start_marker: rng.below(frames + 3),
            duration: rng.below(100_000),
            loop_enabled: rng.chance(50),
            loop_start: rng.below(loop_end + 1),
            loop_end,
            linear_gain: rng.amount(),
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };
        let launch_mode = ClipLaunchMode::ALL[rng.below(3) as usize];
        Box::new(PreparedClipPlayback {
            track_id,
            clip_id: if rng.chance(10) {
                Some(ClipId::new())
            } else {
                Some(id)
            },
            request_id,
            length_samples: [0, 1, 7, 4_096, 1 << 40][rng.below(5) as usize],
            looping: rng.chance(50),
            launch_mode,
            start_position: rng.position(),
            source: Box::new(PreparedPlaybackSource::new(vec![clip], vec![], vec![])),
        })
    }

    /// The clip launcher, Perform's capture and clip recording.
    fn step_launcher(&mut self, rng: &mut Rng) {
        let track_id = self.pick_track(rng);
        match rng.below(16) {
            0..=3 => {
                let count = 1 + rng.below(3);
                let clips = (0..count)
                    .map(|_| {
                        let track = self.pick_track(rng);
                        self.prepared_clip(rng, track)
                    })
                    .collect();
                let quantization = rng.boundary();
                self.send(
                    "QueueClips",
                    EngineCommand::QueueClips {
                        clips,
                        quantization,
                    },
                );
            }
            4 => {
                let clip = self.prepared_clip(rng, track_id);
                let (at, otherwise) = (rng.position(), rng.boundary());
                self.send(
                    "QueueClipsAt",
                    EngineCommand::QueueClipsAt {
                        clips: vec![clip],
                        at,
                        otherwise,
                    },
                );
            }
            5 | 6 => {
                let count = 1 + rng.below(3);
                let clips = (0..count)
                    .map(|_| {
                        let track = self.pick_track(rng);
                        self.prepared_clip(rng, track)
                    })
                    .collect();
                let quantization = rng.boundary();
                let tempo = rng.chance(60).then(|| rng.bpm());
                let signature = rng
                    .chance(60)
                    .then(|| {
                        foniq_core::meter::TimeSignature::new(
                            rng.below(40) as u8,
                            [1, 2, 3, 4, 8, 16][rng.below(6) as usize],
                        )
                    })
                    .flatten();
                self.send(
                    "QueueScene",
                    EngineCommand::QueueScene {
                        clips,
                        quantization,
                        tempo,
                        signature,
                    },
                );
            }
            7 => self.send("ResetPerformMeter", EngineCommand::ResetPerformMeter),
            8 => self.send("BeginClipPerformance", EngineCommand::BeginClipPerformance),
            9 => {
                let prepared = self.prepared_clip(rng, track_id);
                let (free_length, count_in_bars) = (rng.chance(50), rng.below(10) as u8);
                self.send(
                    "ArmClipRecord",
                    EngineCommand::ArmClipRecord {
                        free_length,
                        prepared,
                        count_in_bars,
                    },
                );
            }
            10 => {
                let immediate = rng.chance(50);
                self.send(
                    "StopClipRecord",
                    EngineCommand::StopClipRecord { immediate },
                );
            }
            11 => {
                let clip = self.prepared_clip(rng, track_id);
                self.send("RefreshClip", EngineCommand::RefreshClip(clip));
            }
            12 => {
                let active = self.prepared_clip(rng, track_id);
                let queued = self.prepared_clip(rng, track_id);
                self.send("EditClip", EngineCommand::EditClip { active, queued });
            }
            13 => self.send(
                "StartPerformanceCapture",
                EngineCommand::StartPerformanceCapture,
            ),
            14 => self.send(
                "StopPerformanceCapture",
                EngineCommand::StopPerformanceCapture,
            ),
            _ => self.send("UnloadAudio", EngineCommand::UnloadAudio),
        }
    }

    fn automation_target(&mut self, rng: &mut Rng) -> AutomationTarget {
        match rng.below(8) {
            0 => AutomationTarget::TrackGain,
            1 => AutomationTarget::TrackPan,
            2 => AutomationTarget::TrackMute,
            3 => AutomationTarget::TrackSwingOffset,
            4 => AutomationTarget::EffectParam {
                effect_id: self.pick_effect(rng).1,
                param_index: [0, 1, 2, 9, 300][rng.below(5) as usize],
            },
            5 => AutomationTarget::InstrumentParam {
                param_index: [0, 1, 7, 63, 300][rng.below(5) as usize],
            },
            6 => AutomationTarget::Send {
                bus_id: self.pick_channel(rng),
            },
            _ => AutomationTarget::Tempo,
        }
    }

    /// Automation lanes, their overrides and live gestures, and MIDI effects.
    fn step_automation(&mut self, rng: &mut Rng) {
        let track_id = self.pick_track(rng);
        match rng.below(10) {
            0..=3 => {
                let target = self.automation_target(rng);
                let mut lane = AutomationLane::new(target);
                for _ in 0..rng.below(8) {
                    let point = AutomationPoint {
                        beat: rng.beats(),
                        value: rng.amount(),
                        curve: rng.amount() - 1.0,
                    };
                    // Mostly through the editor's own door, sorted; sometimes
                    // as a damaged file would hand them over.
                    if rng.chance(15) {
                        lane.points.push(point);
                    } else {
                        lane.insert_point(point);
                    }
                }
                let lane_id = lane.id;
                self.lanes.push((track_id, lane_id));
                self.send(
                    "SetAutomationLane",
                    EngineCommand::SetAutomationLane {
                        track_id,
                        insertion: PreparedAutomationLaneInsertion::new(lane),
                    },
                );
            }
            4 => {
                let (track_id, lane_id) = if self.lanes.is_empty() || rng.chance(10) {
                    (track_id, LaneId::new())
                } else {
                    self.lanes[rng.below(self.lanes.len() as u64) as usize]
                };
                self.lanes.retain(|entry| *entry != (track_id, lane_id));
                self.send(
                    "RemoveAutomationLane",
                    EngineCommand::RemoveAutomationLane { track_id, lane_id },
                );
            }
            5 => {
                let target = self.automation_target(rng);
                let overridden = rng.chance(50);
                self.send(
                    "SetAutomationOverride",
                    EngineCommand::SetAutomationOverride {
                        track_id,
                        target,
                        overridden,
                    },
                );
            }
            6 | 7 => {
                let target = self.automation_target(rng);
                let (normalized_value, begin) = (rng.amount(), rng.chance(40));
                self.send(
                    "UpdateAutomationGesture",
                    EngineCommand::UpdateAutomationGesture {
                        track_id,
                        target,
                        normalized_value,
                        begin,
                    },
                );
            }
            8 => {
                let target = self.automation_target(rng);
                self.send(
                    "EndAutomationGesture",
                    EngineCommand::EndAutomationGesture { track_id, target },
                );
            }
            _ => {
                let effects = rng.midi_effects();
                self.send(
                    "SetMidiEffects",
                    EngineCommand::SetMidiEffects(track_id, effects),
                );
            }
        }
    }

    fn step(&mut self, rng: &mut Rng) {
        if rng.chance(14) {
            return self.step_automation(rng);
        }
        if rng.chance(20) {
            return self.step_launcher(rng);
        }
        if rng.chance(45) {
            return self.step_music(rng);
        }
        match rng.below(26) {
            0 => {
                let id = TrackId::new();
                self.tracks.push(id);
                self.send("AddTrack", EngineCommand::add_track(id));
                self.reroute();
            }
            1 if !self.tracks.is_empty() => {
                let at = rng.below(self.tracks.len() as u64) as usize;
                let id = self.tracks.remove(at);
                self.chains.remove(&id);
                self.lanes.retain(|(track, _)| *track != id);
                self.clips.retain(|(track, _)| *track != id);
                self.send("RemoveTrack", EngineCommand::RemoveTrack(id));
                self.reroute();
            }
            2 => {
                let id = TrackId::new();
                self.buses.push(id);
                self.send("AddBus", EngineCommand::add_bus(id));
                self.reroute();
            }
            3 if !self.buses.is_empty() => {
                let id = self.buses.remove(0);
                self.chains.remove(&id);
                self.send("RemoveBus", EngineCommand::RemoveBus(id));
                self.reroute();
            }
            4 => {
                let frames = [0usize, 1, 7, 64, 4096][rng.below(5) as usize];
                let audio = Arc::new(DecodedAudio {
                    channels: vec![vec![0.1; frames]],
                    sample_rate: 44_100,
                });
                let track = self.pick_track(rng);
                let clip = ClipId::new();
                let looping = rng.chance(40);
                let loop_end = rng.below(frames as u64 + 3);
                self.clips.push((track, clip));
                self.send(
                    "AddClip",
                    EngineCommand::AddClip {
                        gain_envelope: Default::default(),
                        insertion: PreparedClipInsertion::new(),
                        track_id: track,
                        clip_id: clip,
                        audio,
                        position: rng.position(),
                        source_offset: rng.below(frames as u64 + 3),
                        start_marker: rng.below(frames as u64 + 3),
                        duration: rng.below(10_000),
                        loop_enabled: looping,
                        loop_start: rng.below(loop_end + 1),
                        loop_end,
                        linear_gain: rng.amount(),
                        fades: Default::default(),
                        playback_direction: Default::default(),
                        warp_markers: Default::default(),
                    },
                );
            }
            5 => {
                let (track, clip) = self.pick_clip(rng);
                self.clips.retain(|entry| *entry != (track, clip));
                self.send("RemoveClip", EngineCommand::RemoveClip(track, clip));
            }
            6 => {
                let (track_id, clip_id) = self.pick_clip(rng);
                let new_position = rng.position();
                self.send(
                    "MoveClip",
                    EngineCommand::MoveClip {
                        track_id,
                        clip_id,
                        new_position,
                    },
                );
            }
            7 => {
                let (track_id, clip_id) = self.pick_clip(rng);
                let linear_gain = rng.amount();
                self.send(
                    "SetClipGain",
                    EngineCommand::SetClipGain {
                        track_id,
                        clip_id,
                        linear_gain,
                    },
                );
            }
            8 => {
                let (track_id, clip_id) = self.pick_clip(rng);
                let muted = rng.chance(50);
                self.send(
                    "SetClipMuted",
                    EngineCommand::SetClipMuted {
                        track_id,
                        clip_id,
                        muted,
                    },
                );
            }
            9 => {
                let (track_id, clip_id) = self.pick_clip(rng);
                let loop_end = rng.below(5000);
                self.send(
                    "SetClipBounds",
                    EngineCommand::SetClipBounds {
                        track_id,
                        clip_id,
                        source_offset: rng.below(6000),
                        start_marker: rng.below(6000),
                        duration: rng.below(20_000),
                        loop_start: rng.below(loop_end + 1),
                        loop_end,
                    },
                );
            }
            10 => self.send("Play", EngineCommand::Play),
            11 => self.send("Stop", EngineCommand::Stop),
            12 => {
                let to = rng.position();
                self.send("Seek", EngineCommand::Seek(to));
            }
            13 => {
                let (at, to) = (rng.position(), rng.position());
                self.send("QueueJump", EngineCommand::QueueJump { at, to });
            }
            14 => {
                let bpm = rng.bpm();
                self.send("SetBpm", EngineCommand::SetBpm(bpm));
            }
            15 => {
                let rate = [8_000, 22_050, 44_100, 48_000, 96_000, 384_000][rng.below(6) as usize];
                self.rate = rate;
                self.send("SetSampleRate", EngineCommand::SetSampleRate(rate));
            }
            16 => {
                let track = self.pick_track(rng);
                let gain = rng.amount();
                self.send("SetTrackGain", EngineCommand::SetTrackGain(track, gain));
            }
            17 => {
                let track = self.pick_track(rng);
                let pan = rng.amount() / 2.0;
                self.send("SetTrackPan", EngineCommand::SetTrackPan(track, pan));
            }
            18 => {
                let track = self.pick_track(rng);
                let on = rng.chance(50);
                self.send("SetTrackMute", EngineCommand::SetTrackMute(track, on));
            }
            19 => {
                let track = self.pick_track(rng);
                let on = rng.chance(50);
                self.send("SetTrackSolo", EngineCommand::SetTrackSolo(track, on));
            }
            20 => {
                let on = rng.chance(50);
                self.send("SetMetronome", EngineCommand::SetMetronome(on));
            }
            21 => {
                let on = rng.chance(50);
                self.send("SetMulticore", EngineCommand::SetMulticore(on));
            }
            22 if self.tracks.len() > 1 => {
                let mut order = self.tracks.clone();
                let a = rng.below(order.len() as u64) as usize;
                let b = rng.below(order.len() as u64) as usize;
                order.swap(a, b);
                self.send("ReorderTracks", EngineCommand::ReorderTracks(order));
            }
            23 => {
                let (track_id, bus_id) = (self.pick_track(rng), self.pick_track(rng));
                let amount = rng.amount();
                self.send(
                    "SetSend",
                    EngineCommand::SetSend {
                        track_id,
                        bus_id,
                        amount,
                    },
                );
            }
            24 => {
                let track = self.pick_track(rng);
                let delay = [0.0, 1.0, 5_000.0, 1.0e9][rng.below(4) as usize];
                self.send("SetTrackDelay", EngineCommand::SetTrackDelay(track, delay));
            }
            _ => {}
        }
    }

    /// Renders one block and answers the storage requests like a UI would.
    fn render(&mut self, rng: &mut Rng) -> Result<(), String> {
        let frames = [1usize, 2, 3, 32, 64, 255, 512][rng.below(7) as usize];
        let mut output = vec![0.0f32; frames * 2];
        self.engine
            .process_block(AudioProcessBlock::new(&mut output, 2));
        while let Ok(event) = self.events.pop() {
            if let EngineEvent::ClipInsertionStorageRequested(request) = event {
                request.fulfill();
            }
        }
        if output.iter().any(|sample| sample.abs() > 1.0e-4) {
            LOUD_BLOCKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        match output
            .iter()
            .position(|sample| !sample.is_finite() || sample.abs() > SANE_PEAK)
        {
            Some(at) => Err(format!("sample {at} of {frames} frames is {}", output[at])),
            None => Ok(()),
        }
    }
}

fn run_seed(seed: u64, hostile: bool) -> Result<(), String> {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, hostile);
    let mut world = World::new();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        for step in 0..STEPS {
            for _ in 0..1 + rng.below(3) {
                world.step(&mut rng);
            }
            world
                .render(&mut rng)
                .map_err(|why| format!("step {step}: {why}"))?;
        }
        Ok::<(), String>(())
    }));
    let tail = world
        .log
        .iter()
        .rev()
        .take(12)
        .rev()
        .cloned()
        .collect::<Vec<_>>();
    match outcome {
        Ok(Ok(())) => Ok(()),
        Ok(Err(why)) => Err(format!("seed {seed}: {why}; last commands {tail:?}")),
        Err(_) => Err(format!("seed {seed}: panic; last commands {tail:?}")),
    }
}

#[test]
fn random_command_sequences_never_panic_or_emit_bad_samples() {
    let seeds = seed_count();
    let failures: Vec<_> = seed_range(seeds)
        .filter_map(|seed| run_seed(seed, false).err())
        .collect();
    // A fuzz that never makes a sound would pass for the wrong reason.
    let loud = LOUD_BLOCKS.load(std::sync::atomic::Ordering::Relaxed);
    assert!(
        loud > 100,
        "only {loud} audible blocks: the sequences do not reach the mixer"
    );
    assert!(
        failures.is_empty(),
        "{} of {seeds} seeds failed, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// NaN and infinite numbers are refused or read as neutral at the engine's
/// door: no panic, and no NaN or infinity in what comes out.
#[test]
fn non_finite_numbers_never_reach_the_output() {
    let failures: Vec<_> = seed_range(seed_count())
        .filter_map(|seed| run_seed(seed, true).err())
        .collect();
    assert!(
        failures.is_empty(),
        "{} seeds panicked, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The music steps start from commands that do make a sound; otherwise a
/// fuzz that never reaches an instrument would pass for the wrong reason.
#[test]
fn a_live_note_on_an_instrument_track_is_audible() {
    for kind in [InstrumentKind::SubtractiveSynth, InstrumentKind::FmSynth] {
        let mut world = World::new();
        let track = TrackId::new();
        world.tracks.push(track);
        world.send("AddTrack", EngineCommand::add_track(track));
        world.reroute();
        world.send(
            "SetInstrument",
            EngineCommand::set_built_in_instrument(track, kind, 44_100),
        );
        world.send(
            "ExternalNoteOn",
            EngineCommand::ExternalNoteOn {
                track_id: track,
                pitch: 60,
                velocity: 100,
            },
        );
        let mut rng = Rng(7, false);
        let before = LOUD_BLOCKS.load(std::sync::atomic::Ordering::Relaxed);
        for _ in 0..8 {
            world.render(&mut rng).unwrap();
        }
        assert!(
            LOUD_BLOCKS.load(std::sync::atomic::Ordering::Relaxed) > before,
            "{kind:?} stayed silent"
        );
    }
}

/// Every built-in effect, one at a time on a sounding track: it is taken in,
/// it is run by the engine, and what comes out is finite. The random
/// sequences above rely on effects being there at all.
#[test]
fn every_built_in_effect_is_taken_in_and_stays_finite() {
    for &effect_type in EffectType::all() {
        let mut world = World::new();
        let track = TrackId::new();
        world.tracks.push(track);
        world.send("AddTrack", EngineCommand::add_track(track));
        world.send(
            "SetInstrument",
            EngineCommand::set_built_in_instrument(track, InstrumentKind::SubtractiveSynth, 44_100),
        );
        let effect = EffectId::new();
        world.chains.entry(track).or_default().push(effect);
        world.send(
            "InsertEffect",
            EngineCommand::insert_built_in_effect(track, effect, effect_type, 44_100),
        );
        world.reroute();
        world.send(
            "ExternalNoteOn",
            EngineCommand::ExternalNoteOn {
                track_id: track,
                pitch: 48,
                velocity: 127,
            },
        );
        let mut rng = Rng(11, false);
        for _ in 0..12 {
            world
                .render(&mut rng)
                .unwrap_or_else(|why| panic!("{effect_type:?}: {why}"));
        }
        assert_eq!(
            world.engine.tracks()[0].effects.len(),
            1,
            "{effect_type:?} was not taken in"
        );
    }
}

/// A Sampler holding a sample plays it, and a rack with devices is taken in
/// and run: the new steps reach something real.
#[test]
fn a_loaded_sampler_sounds_and_a_populated_rack_is_taken_in() {
    let mut world = World::new();
    let mut rng = Rng(5, false);
    let track = TrackId::new();
    world.tracks.push(track);
    world.send("AddTrack", EngineCommand::add_track(track));
    world.send(
        "SetInstrument",
        EngineCommand::set_built_in_instrument(track, InstrumentKind::Sampler, 44_100),
    );
    world.send(
        "LoadSamplerSample",
        EngineCommand::LoadSamplerSample {
            track_id: track,
            sample: Arc::new(DecodedAudio {
                channels: vec![vec![0.5; 44_100]],
                sample_rate: 44_100,
            }),
            sample_name: "tone".into(),
        },
    );
    let rack_id = EffectId::new();
    let info = EffectInfo {
        grid: None,
        id: rack_id,
        effect_type: EffectType::Rack,
        bypass: false,
        params: Vec::new(),
        plugin: None,
        sidechains: Vec::new(),
        inactive_sidechains: Vec::new(),
        rack: Some(rng.rack()),
    };
    world.chains.entry(track).or_default().push(rack_id);
    world.send(
        "InsertRack",
        EngineCommand::InsertEffect {
            track_id: track,
            effect_id: rack_id,
            effect: foniq_dsp::factory::create_effect_from_info(&info, 44_100.0),
            position: None,
        },
    );
    world.reroute();
    world.send(
        "ExternalNoteOn",
        EngineCommand::ExternalNoteOn {
            track_id: track,
            pitch: 60,
            velocity: 127,
        },
    );
    let before = LOUD_BLOCKS.load(std::sync::atomic::Ordering::Relaxed);
    for _ in 0..8 {
        world.render(&mut rng).unwrap();
    }
    assert_eq!(world.engine.tracks()[0].effects.len(), 1);
    assert!(
        LOUD_BLOCKS.load(std::sync::atomic::Ordering::Relaxed) > before,
        "the loaded Sampler stayed silent"
    );
}

/// A launched Clip sounds: the launcher steps reach the engine's launcher
/// rather than being dropped on a missing track or a closed gate.
#[test]
fn a_launched_clip_is_audible() {
    let mut world = World::new();
    let mut rng = Rng(9, false);
    let track = TrackId::new();
    world.tracks.push(track);
    world.send("AddTrack", EngineCommand::add_track(track));
    world.reroute();
    let id = ClipId::new();
    let clip = Box::new(PreparedClipPlayback {
        track_id: track,
        clip_id: Some(id),
        request_id: 1,
        length_samples: 44_100,
        looping: true,
        launch_mode: ClipLaunchMode::Play,
        start_position: 0,
        source: Box::new(PreparedPlaybackSource::new(
            vec![EngineClip {
                gain_envelope: Default::default(),
                muted: false,
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                id,
                audio: Arc::new(DecodedAudio {
                    channels: vec![vec![0.3; 44_100]],
                    sample_rate: 44_100,
                }),
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 44_100,
                loop_enabled: true,
                loop_start: 0,
                loop_end: 44_100,
                linear_gain: 1.0,
                fades: Default::default(),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            }],
            vec![],
            vec![],
        )),
    });
    world.send(
        "QueueClips",
        EngineCommand::QueueClips {
            clips: vec![clip],
            quantization: MusicalBoundary::Immediate,
        },
    );
    let before = LOUD_BLOCKS.load(std::sync::atomic::Ordering::Relaxed);
    for _ in 0..8 {
        world.render(&mut rng).unwrap();
    }
    assert!(
        LOUD_BLOCKS.load(std::sync::atomic::Ordering::Relaxed) > before,
        "the launched Clip stayed silent"
    );
}

fn peak_after(world: &mut World, rng: &mut Rng, blocks: usize) -> f32 {
    let mut peak = 0.0f32;
    for _ in 0..blocks {
        let mut output = vec![0.0f32; 512 * 2];
        world
            .engine
            .process_block(AudioProcessBlock::new(&mut output, 2));
        while let Ok(event) = world.events.pop() {
            if let EngineEvent::ClipInsertionStorageRequested(request) = event {
                request.fulfill();
            }
        }
        peak = output
            .iter()
            .fold(peak, |peak, sample| peak.max(sample.abs()));
    }
    let _ = rng;
    peak
}

/// An automation lane drives its parameter: a Track Gain lane at zero silences
/// a playing clip, so the lane steps are not dropped on the way in.
#[test]
fn an_automation_lane_at_zero_silences_a_playing_clip() {
    let mut peaks = Vec::new();
    for automated in [false, true] {
        let mut world = World::new();
        let mut rng = Rng(3, false);
        let track = TrackId::new();
        world.tracks.push(track);
        world.send("AddTrack", EngineCommand::add_track(track));
        world.reroute();
        let (command, _) = (
            EngineCommand::AddClip {
                gain_envelope: Default::default(),
                insertion: PreparedClipInsertion::new(),
                track_id: track,
                clip_id: ClipId::new(),
                audio: Arc::new(DecodedAudio {
                    channels: vec![vec![0.3; 200_000]],
                    sample_rate: 44_100,
                }),
                position: 0,
                source_offset: 0,
                start_marker: 0,
                duration: 200_000,
                loop_enabled: false,
                loop_start: 0,
                loop_end: 0,
                linear_gain: 1.0,
                fades: Default::default(),
                playback_direction: Default::default(),
                warp_markers: Default::default(),
            },
            (),
        );
        world.send("AddClip", command);
        if automated {
            let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
            lane.insert_point(AutomationPoint {
                beat: 0.0,
                value: 0.0,
                curve: 0.0,
            });
            world.send(
                "SetAutomationLane",
                EngineCommand::SetAutomationLane {
                    track_id: track,
                    insertion: PreparedAutomationLaneInsertion::new(lane),
                },
            );
        }
        world.send("Play", EngineCommand::Play);
        // Let the storage requests be served before measuring.
        peak_after(&mut world, &mut rng, 4);
        peaks.push(peak_after(&mut world, &mut rng, 8));
    }
    assert!(peaks[0] > 0.05, "the clip alone is silent: {peaks:?}");
    assert!(
        peaks[1] < 0.01,
        "the lane at zero did not silence it: {peaks:?}"
    );
}

/// A track with MIDI effects still sounds: the chord and the arpeggiator
/// take the held note and give notes back.
#[test]
fn a_note_through_midi_effects_is_audible() {
    let mut world = World::new();
    let mut rng = Rng(4, false);
    let track = TrackId::new();
    world.tracks.push(track);
    world.send("AddTrack", EngineCommand::add_track(track));
    world.reroute();
    world.send(
        "SetInstrument",
        EngineCommand::set_built_in_instrument(track, InstrumentKind::SubtractiveSynth, 44_100),
    );
    world.send(
        "SetMidiEffects",
        EngineCommand::SetMidiEffects(
            track,
            MidiEffects {
                chord: ChordKind::Major,
                arpeggiator: Some(Arpeggiator::default()),
                ..Default::default()
            },
        ),
    );
    world.send("Play", EngineCommand::Play);
    world.send(
        "ExternalNoteOn",
        EngineCommand::ExternalNoteOn {
            track_id: track,
            pitch: 60,
            velocity: 110,
        },
    );
    assert!(peak_after(&mut world, &mut rng, 40) > 0.001, "silent");
}
