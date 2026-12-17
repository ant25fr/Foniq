//! Effect processing and native ownership configuration.

use foniq_core::effect::{EffectType, ParamDescriptor};

use foniq_core::routing::{ExternalInputBlock, ExternalInputDescriptor};

pub trait AudioEffect: Send {
    fn take_dynamics_meter(&mut self) -> Option<foniq_core::effect::DynamicsMeter> {
        None
    }

    /// An analyser's measures, for the device that shows them.
    fn take_analysis(&mut self) -> Option<foniq_core::effect::AnalyzerMeter> {
        None
    }

    /// The input heard along the span this device shapes, for its plot.
    fn take_scope(&mut self) -> Option<foniq_core::effect::ScopeMeter> {
        None
    }

    /// The spectrum of each band after the effect, for a multi-band device's
    /// scopes.
    fn take_band_spectra(&mut self) -> Option<foniq_core::effect::BandSpectraMeter> {
        None
    }

    /// The key a key finder has lately heard.
    fn take_key_reading(&mut self) -> Option<foniq_core::effect::KeyMeter> {
        None
    }

    /// Native devices opt in so hosted adapters cannot be mistaken for a
    /// built-in merely because they share its fallback effect type.
    fn supports_level_meter(&self) -> bool {
        false
    }
    fn external_inputs(&self) -> &[ExternalInputDescriptor] {
        &[]
    }
    fn process_with_inputs(
        &mut self,
        buffer: &mut [f32],
        channels: usize,
        _inputs: &[ExternalInputBlock<'_>],
    ) {
        self.process(buffer, channels);
    }
    /// Finishes, on a thread that may block, what the settings just given
    /// still ask to be prepared, so the first block already sounds as they
    /// say. Never called on the audio thread.
    fn settle(&mut self) {}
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
    /// Whether the engine may stop calling the effect while the transport
    /// is stopped and it has heard and made only silence for a while. A
    /// plugin may make sound of its own (its window, its sequencer), so it
    /// is always called.
    fn may_sleep(&self) -> bool {
        true
    }

    /// How long the engine waits, the transport stopped and the effect
    /// silent, before it stops calling it: longer than the longest silence
    /// the effect can leave between two sounds of its own, such as the gap
    /// between a slow delay's echoes.
    fn rest_after_seconds(&self) -> f32 {
        4.0
    }
    fn effect_type(&self) -> EffectType;
    fn param_descriptors(&self) -> &'static [ParamDescriptor];
    fn set_param(&mut self, index: usize, value: f32) -> bool;
    /// Automation arrives already divided into control intervals by the
    /// engine, so a device that smooths manual changes applies it directly.
    fn set_automated_param(&mut self, index: usize, value: f32) -> bool {
        self.set_param(index, value)
    }
    fn get_param(&self, index: usize) -> f32;
    fn process(&mut self, buffer: &mut [f32], channels: usize);
    fn reset(&mut self);
    /// A cached diagnostic consumed without formatting or I/O in processing.
    fn take_processing_error(&mut self) -> Option<&'static str> {
        None
    }
    fn stop_processing(&mut self) {}
    /// End an isolated offline processing run on its render thread.
    /// Native effects need no lifecycle transition.
    fn finish_offline_processing(&mut self) {
        self.stop_processing();
    }
}
