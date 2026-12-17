//! Offline renders preserve public routing, device and export behavior.

use super::*;
use crate::commands::EngineCommand as Command;
use crate::engine::{AudioEngine, AudioProcessBlock};
use crate::mixer::EngineClip;
use crate::playback_source::PreparedPlaybackSource;
use foniq_core::constants::{DEFAULT_TRACK_GAIN, DEFAULT_TRACK_PAN};
use foniq_core::effect::{EffectInfo, EffectType, ParamDescriptor, PluginDeviceInfo};
use foniq_core::id::EffectId;
use foniq_core::midi::{InstrumentKind, MidiNote, TrackKind};

struct ConstantPluginInstrument {
    active: bool,
}

impl foniq_instruments::Instrument for ConstantPluginInstrument {
    fn instrument_kind(&self) -> InstrumentKind {
        InstrumentKind::SubtractiveSynth
    }
    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        &[]
    }
    fn set_param(&mut self, _index: usize, _value: f32) -> bool {
        false
    }
    fn get_param(&self, _index: usize) -> f32 {
        0.0
    }
    fn note_on(&mut self, _pitch: u8, _velocity: u8) {
        self.active = true;
    }
    fn note_off(&mut self, _pitch: u8) {
        self.active = false;
    }
    fn render(&mut self, buffer: &mut [f32], _channels: usize) {
        if self.active {
            buffer.iter_mut().for_each(|sample| *sample = 0.5);
        }
    }
    fn reset(&mut self) {
        self.active = false;
    }
}

struct ScalePluginEffect(f32);

impl foniq_dsp::effect::AudioEffect for ScalePluginEffect {
    fn effect_type(&self) -> EffectType {
        EffectType::Gain
    }
    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        &[]
    }
    fn set_param(&mut self, _index: usize, _value: f32) -> bool {
        false
    }
    fn get_param(&self, _index: usize) -> f32 {
        self.0
    }
    fn process(&mut self, buffer: &mut [f32], _channels: usize) {
        buffer.iter_mut().for_each(|sample| *sample *= self.0);
    }
    fn reset(&mut self) {}
}

fn plugin_device(name: &str) -> PluginDeviceInfo {
    PluginDeviceInfo {
        format: "clap".into(),
        uid: format!("test.{name}"),
        path: format!("/test/{name}.clap").into(),
        name: name.into(),
        state_b64: Some("c3RhdGU=".into()),
    }
}

fn audio_of(frames: usize, value: f32) -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels: vec![vec![value; frames], vec![value; frames]],
        sample_rate: 44_100,
    })
}

fn bare_track(name: &str) -> TrackInfo {
    TrackInfo {
        id: TrackId::new(),
        name: name.into(),
        gain: DEFAULT_TRACK_GAIN,
        pan: DEFAULT_TRACK_PAN,
        mute: false,
        solo: false,
        audio_input_route: Default::default(),
        input_monitoring: Default::default(),
        swing_offset: None,
        track_delay_ms: 0.0,
        midi_output: None,
        effects: Vec::new(),
        kind: TrackKind::Audio,
        color_index: 0,
        instrument: None,
        native_instrument: None,
        plugin_instrument: None,
        automation: Vec::new(),
        sends: Vec::new(),
        pre_fader_sends: Vec::new(),
        output: None,
        is_group: false,
        folded: false,
        frozen_clip: None,
        midi_effects: Default::default(),
        modulators: Vec::new(),
        midi_from: None,
    }
}

fn empty_stem_request() -> BounceRequest {
    BounceRequest {
        tracks: Vec::new(),
        master: None,
        buses: Vec::new(),
        audio_clips: Vec::new(),
        note_clips: Vec::new(),
        clip_audio: HashMap::new(),
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Master,
        range_samples: (0, 2_048),
        bpm: 120.0,
        sample_rate: 48_000,
        swing: Default::default(),
    }
}

#[path = "render_tests_bounce_and_warp.rs"]
mod bounce_and_warp;

#[path = "render_tests_clips_and_instruments.rs"]
mod clips_and_instruments;

#[path = "render_tests_stems_and_delay.rs"]
mod stems_and_delay;

#[path = "render_plugin_tests.rs"]
mod plugin_tests;

#[path = "render_sampler_zones_tests.rs"]
mod sampler_zones_tests;

#[path = "render_sidechain_tests.rs"]
mod sidechain_tests;

#[path = "render_midi_from_tests.rs"]
mod midi_from_tests;

#[path = "render_device_observation_tests.rs"]
mod device_observation_tests;

#[path = "render_audio_insertion_tests.rs"]
mod audio_storage_tests;

#[path = "render_hostile_tests.rs"]
mod hostile_tests;
