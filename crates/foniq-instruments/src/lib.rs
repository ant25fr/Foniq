//! Instrument rendering and native ownership configuration.

pub mod analog_drums;
pub mod drum_rack;
pub(crate) mod envelope;
pub mod fm;
pub mod fm_params;
mod fm_voice;
pub mod granular;
mod granular_source;
mod granular_voice;
pub mod grid;
pub mod hybrid;
mod hybrid_voice;
pub mod mallets;
mod media_owners;
mod midi_fx;
mod pitch_bend;
pub use pitch_bend::PITCH_BEND_RANGE_SEMITONES;
pub mod plucked;
mod poly;
mod prepared_pad_state;
pub use media_owners::InstrumentMediaOwners;
pub use prepared_pad_state::PreparedDrumPadState;
pub mod sampler;
pub mod sampler_detect;
pub mod sampler_layout;
pub mod sampler_params;
pub mod sampler_slices;
mod sampler_voice;
pub mod sampler_zero;
pub mod sampler_zones;
pub mod synth;
mod synth_filter;
pub mod synth_oscillator;
pub mod synth_params;
mod synth_voice;
mod velocity;
pub mod wavetable;
pub mod wavetable_params;
mod wavetable_voice;
pub use foniq_core::wavetables;

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::effect::ParamDescriptor;
use foniq_core::midi::InstrumentKind;

use analog_drums::AnalogDrums;
use drum_rack::DrumRack;
use fm::FmSynth;
use plucked::PluckedString;
use sampler::Sampler;
use synth::SubtractiveSynth;
use wavetable::WavetableSynth;

/// Trait implemented by all instruments (synths, samplers, etc.).
/// Parameter descriptors for an instrument kind, without building
/// an instance (UI pickers, automation lane labels).
pub fn descriptors_for(kind: InstrumentKind) -> &'static [ParamDescriptor] {
    match kind {
        InstrumentKind::SubtractiveSynth => synth::SYNTH_PARAMS,
        InstrumentKind::WavetableSynth => wavetable::WAVETABLE_PARAMS,
        InstrumentKind::FmSynth => fm::FM_PARAMS,
        InstrumentKind::PluckedString => plucked::PLUCKED_PARAMS,
        InstrumentKind::AnalogDrums => analog_drums::ANALOG_DRUMS_PARAMS,
        InstrumentKind::Mallets => mallets::MALLETS_PARAMS,
        InstrumentKind::HybridSynth => hybrid::HYBRID_PARAMS,
        InstrumentKind::GranularSynth => granular::GRANULAR_PARAMS,
        InstrumentKind::Grid => grid::GRID_SYNTH_PARAMS,
        InstrumentKind::Sampler => sampler::SAMPLER_PARAMS,
        // The drum rack has per-pad state, no top-level params.
        InstrumentKind::DrumRack => &[],
    }
}

pub trait Instrument: Send {
    fn set_audio_context(&mut self, _context: foniq_core::audio_context::DeviceAudioContext) {}
    /// A process/start failure can silence this device without invalidating the
    /// prepared latency graph. Only main-thread reactivation clears its gate.
    fn processing_failure_is_local(&self) -> bool {
        false
    }

    /// Requests bounded main-thread recovery, never a callback-side DSP retry.
    fn processing_recovery_requested(&self) -> bool {
        false
    }
    fn reconfiguration_requested(&self) -> bool {
        false
    }
    /// Called on the processing thread before transferring exclusive ownership.
    fn stop_for_reconfiguration(&mut self) {}
    /// Called on the format's main thread, after processing has stopped.
    fn reconfigure_on_main_thread(&mut self) -> Result<(), String> {
        Ok(())
    }
    /// None permits rate-independent processors without forcing recreation.
    fn activation_sample_rate(&self) -> Option<u32> {
        None
    }
    fn processing_configuration_valid(&self) -> bool {
        true
    }
    /// Cached processing delay, excluding musical echoes and hardware delay.
    /// Format adapters refresh this only during their permitted lifecycle.
    fn latency_samples(&self) -> u32 {
        0
    }
    fn instrument_kind(&self) -> InstrumentKind;
    fn param_descriptors(&self) -> &'static [ParamDescriptor];
    fn set_param(&mut self, index: usize, value: f32) -> bool;
    fn get_param(&self, index: usize) -> f32;
    fn note_on(&mut self, pitch: u8, velocity: u8);
    fn note_off(&mut self, pitch: u8);
    /// Bend every note by `semitones` from its own pitch, until set again.
    /// Instruments without a pitch to bend ignore it.
    fn set_pitch_bend(&mut self, _semitones: f32) {}
    /// One gesture of one held note, from an MPE controller: the wheel,
    /// pressure or slide of the channel that note was played on. Instruments
    /// that cannot give a note its own pitch, level or tone ignore it.
    fn set_note_expression(&mut self, _pitch: u8, _expression: foniq_core::mpe::NoteExpression) {}
    /// Vibrato from the modulation wheel or aftertouch, from none at 0 to
    /// full at 1. Instruments without a pitch to swing ignore it.
    fn set_modulation(&mut self, _amount: f32) {}
    /// A keyboard gesture as MIDI carries it, for hosted plugins, which
    /// read the wheels and aftertouch themselves. Built-in instruments take
    /// the same gestures through `set_pitch_bend` and `set_modulation`.
    fn expression(&mut self, _expression: foniq_core::midi_expression::MidiExpression) {}
    /// Put the track's MIDI effects ahead of the notes. Instruments hosted
    /// from plugins take their notes as they are.
    fn set_midi_effects(&mut self, _effects: foniq_core::midi_effects::MidiEffects) {}
    /// Schedule a note-on at a specific frame offset (for batch rendering).
    fn note_on_at(&mut self, pitch: u8, velocity: u8, _frame_offset: u32) {
        self.note_on(pitch, velocity);
    }
    /// Schedule a note-off at a specific frame offset (for batch rendering).
    fn note_off_at(&mut self, pitch: u8, _frame_offset: u32) {
        self.note_off(pitch);
    }
    fn render(&mut self, buffer: &mut [f32], channels: usize);
    /// The notes the instrument itself played during its last `render`, with
    /// frame offsets inside that render's buffer.
    fn note_output(&self) -> Option<&foniq_core::note_output::NoteOutput> {
        None
    }
    fn reset(&mut self);
    /// End an isolated offline processing run on its render thread.
    /// Native instruments need no lifecycle transition.
    /// A cached diagnostic consumed without formatting or I/O in processing.
    fn take_processing_error(&mut self) -> Option<&'static str> {
        None
    }
    fn stop_processing(&mut self) {}
    fn finish_offline_processing(&mut self) {
        self.stop_processing();
    }
    /// Whether this instrument supports batch rendering with timed events.
    /// When true, the mixer will call note_on_at/note_off_at with frame
    /// offsets and then render() once for the entire buffer.
    fn supports_batch_render(&self) -> bool {
        false
    }

    /// Load a sample into the instrument. No-op for non-sample instruments.
    #[must_use = "return displaced or rejected media to its owner thread"]
    fn load_sample(&mut self, sample: Arc<DecodedAudio>, name: String) -> InstrumentMediaOwners {
        InstrumentMediaOwners::incoming(sample, name)
    }

    /// Where the loaded sample's attacks are, for slicing it. No-op for
    /// instruments that do not slice.
    fn set_sample_slices(&mut self, _slices: &sampler_slices::SliceMap) {}

    /// Load a sample into a drum-rack pad. No-op for non-drum-rack instruments.
    #[must_use = "return displaced or rejected media to its owner thread"]
    fn load_drum_pad_sample(
        &mut self,
        _pad_index: usize,
        sample: Arc<DecodedAudio>,
        name: String,
    ) -> InstrumentMediaOwners {
        InstrumentMediaOwners::incoming(sample, name)
    }

    /// Clear a drum-rack pad. No-op for non-drum-rack instruments.
    #[must_use = "return displaced media to its owner thread"]
    fn clear_drum_pad(&mut self, _pad_index: usize) -> InstrumentMediaOwners {
        InstrumentMediaOwners::default()
    }

    /// Apply pad settings to a drum-rack pad. No-op for other instruments.
    #[must_use = "return displaced or rejected names to their owner thread"]
    fn set_drum_pad_state(
        &mut self,
        _pad_index: usize,
        state: PreparedDrumPadState,
    ) -> InstrumentMediaOwners {
        InstrumentMediaOwners {
            sample: None,
            name: state.name,
        }
    }

    /// Set one of a drum-rack pad's Sampler controls. No-op for other
    /// instruments.
    fn set_drum_pad_param(&mut self, _pad_index: usize, _index: usize, _value: f32) {}

    /// Sample name for UI display. None for non-sample instruments.
    fn sample_name(&self) -> Option<&str> {
        None
    }

    /// Add a zone to a multisample: a sample played on the keys and
    /// velocities of `spec`, tuned from its root. Handed back untouched by
    /// instruments without zones, and by a sampler that is full.
    #[must_use = "return displaced or rejected media to its owner thread"]
    fn add_sample_zone(
        &mut self,
        sample: Arc<DecodedAudio>,
        name: String,
        _spec: sampler_zones::SampleZoneSpec,
    ) -> InstrumentMediaOwners {
        InstrumentMediaOwners::incoming(sample, name)
    }

    /// Where a sampler is reading its sample now; `None` for an instrument
    /// that reads none. Called on the audio thread: must not allocate.
    fn playheads(&self) -> Option<sampler_slices::Playheads> {
        None
    }

    /// Cut the sample where the player placed the cuts, or where the slice
    /// controls say when `None`.
    fn set_sample_cuts(&mut self, _cuts: Option<&sampler_slices::ManualCuts>) {}

    /// Move the zone at `index` on the keys and velocities.
    fn set_sample_zone_spec(&mut self, _index: usize, _spec: sampler_zones::SampleZoneSpec) {}

    /// Remove the zone at `index`, handing back its sample and name.
    #[must_use = "return displaced media to its owner thread"]
    fn remove_sample_zone(&mut self, _index: usize) -> InstrumentMediaOwners {
        InstrumentMediaOwners::default()
    }

    /// The names and places of the zones, for display (not for the audio
    /// thread: it allocates).
    fn sample_zones(&self) -> Vec<(String, sampler_zones::SampleZoneSpec)> {
        Vec::new()
    }
}

/// Factory function to create an instrument by kind.
pub fn create_instrument(kind: InstrumentKind, sample_rate: f32) -> Box<dyn Instrument> {
    match kind {
        InstrumentKind::SubtractiveSynth => wrap(SubtractiveSynth::new(sample_rate)),
        InstrumentKind::WavetableSynth => wrap(WavetableSynth::new(sample_rate)),
        InstrumentKind::FmSynth => wrap(FmSynth::new(sample_rate)),
        InstrumentKind::PluckedString => wrap(PluckedString::new(sample_rate)),
        InstrumentKind::AnalogDrums => wrap(AnalogDrums::new(sample_rate)),
        InstrumentKind::Mallets => wrap(mallets::Mallets::new(sample_rate)),
        InstrumentKind::HybridSynth => wrap(hybrid::HybridSynth::new(sample_rate)),
        InstrumentKind::GranularSynth => wrap(granular::GranularSynth::new(sample_rate)),
        InstrumentKind::Grid => wrap(grid::GridSynth::new(sample_rate)),
        InstrumentKind::Sampler => wrap(Sampler::new(sample_rate)),
        InstrumentKind::DrumRack => wrap(DrumRack::new(sample_rate)),
    }
}

/// A Grid instrument playing `patch`, its volume already set.
pub fn create_grid(
    patch: &foniq_core::grid::GridPatch,
    sample_rate: f32,
    params: &[f32],
) -> Box<dyn Instrument> {
    let mut synth = grid::GridSynth::with_patch(patch, sample_rate);
    for (index, &value) in params.iter().take(grid::param::COUNT).enumerate() {
        synth.set_param(index, value);
    }
    wrap(synth)
}

fn wrap<T: Instrument + 'static>(instrument: T) -> Box<dyn Instrument> {
    Box::new(midi_fx::MidiFxInstrument::new(instrument))
}

#[cfg(test)]
#[path = "hostile_input_tests.rs"]
mod hostile_input_tests;
#[cfg(test)]
#[path = "pitch_bend_tests.rs"]
mod pitch_bend_tests;
#[cfg(test)]
#[path = "reset_tests.rs"]
mod reset_tests;
#[cfg(test)]
#[path = "rest_tests.rs"]
mod rest_tests;
