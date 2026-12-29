//! Effect ownership, bypass and bounded per-insert meter observation.

use foniq_core::id::EffectId;
use foniq_dsp::effect::AudioEffect;

pub struct EffectSlot {
    pub id: EffectId,
    pub effect: Box<dyn AudioEffect>,
    pub bypass: bool,
    pub levels: crate::metering::EffectMeterState,
}
impl EffectSlot {
    pub(crate) fn observe_input(
        &mut self,
        samples: &[f32],
        channels: usize,
        generation: Option<u64>,
    ) {
        if let Some(generation) = generation.filter(|_| self.effect.supports_level_meter()) {
            self.levels.observe_input(samples, channels, generation);
        }
    }

    pub(crate) fn observe_output(
        &mut self,
        samples: &[f32],
        channels: usize,
        generation: Option<u64>,
    ) {
        if let Some(generation) = generation.filter(|_| self.effect.supports_level_meter()) {
            self.levels.observe_output(samples, channels, generation);
        }
    }
}

/// Frames an insert takes to come in or go out when its bypass changes.
const BYPASS_FADE_FRAMES: u32 = 64;

/// Where the change between an insert's processed and dry signal stands.
pub(crate) struct WetSwitch<'a> {
    pub was: &'a mut Option<bool>,
    pub warmup: &'a mut u32,
    pub fade_in: &'a mut u32,
    pub fade_out: &'a mut u32,
}

impl WetSwitch<'_> {
    /// Takes note of the insert's bypass before it runs. Returns whether the
    /// effect runs over the next frames: a bypassed one still does while it
    /// fades out.
    pub(crate) fn follow(&mut self, slot: &mut EffectSlot, device_latency: u32) -> bool {
        if self.was.is_some_and(|was| was != slot.bypass) {
            if slot.bypass {
                // From wherever the blend had come to.
                *self.fade_out = if *self.warmup > 0 {
                    0
                } else {
                    BYPASS_FADE_FRAMES - *self.fade_in
                };
                *self.warmup = 0;
                *self.fade_in = 0;
            } else {
                // Stopped wet DSP must not replay input from before bypass.
                slot.effect.reset();
                *self.warmup = device_latency;
                *self.fade_in = BYPASS_FADE_FRAMES;
                *self.fade_out = 0;
            }
        }
        *self.was = Some(slot.bypass);
        !slot.bypass || *self.fade_out > 0
    }

    /// Mixes the processed `samples` with the `dry` ones over `frames`.
    pub(crate) fn blend(
        &mut self,
        bypass: bool,
        samples: &mut [f32],
        dry: &[f32],
        channels: usize,
        frames: std::ops::Range<usize>,
    ) {
        for frame in frames {
            let wet = if bypass {
                *self.fade_out = self.fade_out.saturating_sub(1);
                *self.fade_out as f32 / BYPASS_FADE_FRAMES as f32
            } else if *self.warmup > 0 {
                *self.warmup -= 1;
                0.0
            } else if *self.fade_in > 0 {
                let wet = 1.0 - *self.fade_in as f32 / BYPASS_FADE_FRAMES as f32;
                *self.fade_in -= 1;
                wet
            } else {
                1.0
            };
            if wet < 1.0 {
                for channel in 0..channels {
                    let sample = frame * channels + channel;
                    samples[sample] = dry[sample] * (1.0 - wet) + samples[sample] * wet;
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MeterSide {
    Input,
    Output,
}

impl crate::mixer::EngineTrack {
    /// The graph renders a slot's audio itself instead of through
    /// [`EffectSlot::process`], so it observes that slot's meters by id.
    pub(crate) fn observe_effect(
        &mut self,
        effect_id: EffectId,
        side: MeterSide,
        samples: &[f32],
        channels: usize,
        generation: Option<u64>,
    ) {
        if generation.is_none() {
            return;
        }
        if let Some(slot) = self.effects.iter_mut().find(|slot| slot.id == effect_id) {
            match side {
                MeterSide::Input => slot.observe_input(samples, channels, generation),
                MeterSide::Output => slot.observe_output(samples, channels, generation),
            }
        }
    }
}
