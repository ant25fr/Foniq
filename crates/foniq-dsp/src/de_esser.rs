//! DeEsser: the band of a voice's "s" sounds turned down only while it is
//! loud, as Cubase's DeEsser does. The band is taken out by a band-pass and
//! put back attenuated, so with nothing to reduce the signal passes exactly.

use crate::glide::Glide;
use foniq_core::effect::{DynamicsMeter, EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::quiet::Quiet;
use crate::rbj::Biquad;

pub mod param {
    pub const FREQUENCY: usize = 0;
    pub const THRESHOLD: usize = 1;
    pub const RANGE: usize = 2;
    pub const WIDTH: usize = 3;
    pub const RELEASE: usize = 4;
    pub const OUTPUT: usize = 5;
    /// On, the output is the band the detector hears, to set Frequency and
    /// Width by ear.
    pub const LISTEN: usize = 6;
    pub const COUNT: usize = 7;
}

pub static DE_ESSER_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Frequency",
        min: 2_000.0,
        max: 12_000.0,
        default: 6_000.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Threshold",
        min: -60.0,
        max: 0.0,
        default: -30.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Range",
        min: 0.0,
        max: 24.0,
        default: 8.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Width",
        min: 0.5,
        max: 4.0,
        default: 1.4,
        unit: "Q",
    },
    ParamDescriptor {
        name: "Release",
        min: 5.0,
        max: 250.0,
        default: 60.0,
        unit: "ms",
    },
    ParamDescriptor {
        name: "Output",
        min: -24.0,
        max: 12.0,
        default: 0.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Listen",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    },
];

/// How much of the excess over the threshold is taken off.
const SLOPE: f32 = 0.8;
const ATTACK_SECONDS: f32 = 0.000_5;

fn value(params: &[f32], index: usize) -> f32 {
    params
        .get(index)
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(DE_ESSER_PARAMS[index].default)
}

/// The response at `hz`, in dB, with the band at its full Range: the most
/// the device takes off, for its plot.
pub fn reduction_db(params: &[f32], hz: f32) -> f32 {
    let rate = 48_000.0;
    let mut band = Biquad::default();
    band.bandpass(
        value(params, param::FREQUENCY),
        value(params, param::WIDTH),
        rate,
    );
    let (re, im) = band.response_at(hz, rate);
    let cut = 1.0 - 10f32.powf(-value(params, param::RANGE) / 20.0);
    let (re, im) = (1.0 - cut * re, -cut * im);
    20.0 * (re * re + im * im).sqrt().max(1e-6).log10()
}

/// The reduction for a band level of `level_db`, in dB.
pub fn reduction_for(params: &[f32], level_db: f32) -> f32 {
    ((level_db - value(params, param::THRESHOLD)) * SLOPE).clamp(0.0, value(params, param::RANGE))
}

pub struct DeEsserEffect {
    params: [f32; param::COUNT],
    rate: f32,
    bands: [Biquad; 2],
    envelope: f32,
    dirty: bool,
    /// Output and Listen as they glide to their knobs.
    knobs: Glide<2>,
    /// The deepest reduction since the meter was last read, in dB.
    meter: DynamicsMeter,
    quiet: Quiet,
}

impl DeEsserEffect {
    pub fn new(sample_rate: f32) -> Self {
        let rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            params: std::array::from_fn(|index| DE_ESSER_PARAMS[index].default),
            rate,
            bands: [Biquad::default(); 2],
            envelope: 0.0,
            dirty: true,
            knobs: Glide::new(rate),
            meter: DynamicsMeter::default(),
            quiet: Quiet::default(),
        }
    }
}

impl AudioEffect for DeEsserEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn take_dynamics_meter(&mut self) -> Option<DynamicsMeter> {
        let meter = self.meter;
        self.meter.peak_reduction_db = [0.0; 2];
        self.meter.detector_peak = [0.0; 2];
        Some(meter)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::DeEsser
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        DE_ESSER_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = DE_ESSER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        self.params[index] = if index == param::LISTEN {
            value.round()
        } else {
            value
        };
        self.dirty |= matches!(index, param::FREQUENCY | param::WIDTH);
        self.quiet.wake();
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let heard_nothing = Quiet::silence(buffer);
        if self.quiet.rests(heard_nothing, 0.3, self.rate) {
            self.knobs.reset();
            return;
        }
        if self.dirty {
            for band in &mut self.bands {
                band.bandpass(
                    self.params[param::FREQUENCY],
                    self.params[param::WIDTH],
                    self.rate,
                );
            }
            self.dirty = false;
        }
        let attack = 1.0 - (-1.0 / (ATTACK_SECONDS * self.rate)).exp();
        let release = 1.0 - (-1.0 / (self.params[param::RELEASE] / 1_000.0 * self.rate)).exp();
        let output = 10f32.powf(self.params[param::OUTPUT] / 20.0);
        let used = channels.min(2);
        let listening = if self.params[param::LISTEN] >= 0.5 {
            1.0
        } else {
            0.0
        };
        let mut deepest = 0.0f32;
        let mut heard = 0.0f32;
        for frame in buffer.chunks_exact_mut(channels) {
            let mut band = [0.0f32; 2];
            let mut loudest = 0.0f32;
            for channel in 0..used {
                let dry = if frame[channel].is_finite() {
                    frame[channel].clamp(-1.0e6, 1.0e6)
                } else {
                    0.0
                };
                frame[channel] = dry;
                band[channel] = self.bands[channel].process(dry);
                loudest = loudest.max(band[channel].abs());
            }
            // Both channels follow one detector, so the image holds.
            let ease = if loudest > self.envelope {
                attack
            } else {
                release
            };
            self.envelope += (loudest - self.envelope) * ease;
            let level_db = 20.0 * self.envelope.max(1e-9).log10();
            let cut = reduction_for(&self.params, level_db);
            let keep = 10f32.powf(-cut / 20.0);
            deepest = deepest.max(cut);
            heard = heard.max(loudest);
            let [output, listen] = self.knobs.frame([output, listening]);
            for channel in 0..used {
                // Listening, the band alone, as the detector hears it.
                let eased = frame[channel] - band[channel] * (1.0 - keep);
                let value = (eased + (band[channel] - eased) * listen) * output;
                frame[channel] = if value.is_finite() { value } else { 0.0 };
            }
        }
        let meter = &mut self.meter;
        meter.current_reduction_db = [deepest; 2];
        meter.peak_reduction_db = [meter.peak_reduction_db[0].max(deepest); 2];
        meter.detector_peak = [meter.detector_peak[0].max(heard); 2];
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.knobs.reset();
        self.meter = DynamicsMeter::default();
        for band in &mut self.bands {
            band.clear();
        }
        self.envelope = 0.0;
        self.quiet.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// The level of a tone at `hz` and `amplitude` once through the device.
    fn through(hz: f32, amplitude: f32) -> f32 {
        let mut de_esser = DeEsserEffect::new(RATE);
        let mut buffer: Vec<f32> = (0..24_000)
            .flat_map(|i| [amplitude * (i as f32 * std::f32::consts::TAU * hz / RATE).sin(); 2])
            .collect();
        de_esser.process(&mut buffer, 2);
        let left: Vec<f32> = buffer[24_000..].iter().step_by(2).copied().collect();
        2.0 * crate::rbj::level_at(&left, hz, RATE) / left.len() as f32
    }

    #[test]
    fn a_loud_sibilant_is_turned_down_and_a_quiet_one_is_not() {
        let loud = through(6_000.0, 0.5);
        assert!(loud < 0.5 * 10f32.powf(-6.0 / 20.0), "{loud}");
        let quiet = through(6_000.0, 0.005);
        assert!((quiet / 0.005 - 1.0).abs() < 0.02, "{quiet}");
    }

    #[test]
    fn the_voice_below_the_band_passes_even_when_loud() {
        let body = through(300.0, 0.5);
        assert!((body / 0.5 - 1.0).abs() < 0.05, "{body}");
    }

    #[test]
    fn the_plot_cuts_the_range_at_the_frequency_and_nothing_far_away() {
        let params: Vec<f32> = DE_ESSER_PARAMS.iter().map(|d| d.default).collect();
        assert!((reduction_db(&params, 6_000.0) + 8.0).abs() < 0.1);
        assert!(reduction_db(&params, 200.0).abs() < 0.2);
        assert_eq!(reduction_for(&params, -40.0), 0.0);
        assert_eq!(reduction_for(&params, 0.0), 8.0);
    }

    #[test]
    fn listen_gives_the_band_alone_and_the_meter_reads_the_reduction() {
        let mut de_esser = DeEsserEffect::new(RATE);
        de_esser.set_param(param::LISTEN, 1.0);
        let tone = |hz: f32| -> Vec<f32> {
            (0..24_000)
                .flat_map(|i| [0.5 * (i as f32 * std::f32::consts::TAU * hz / RATE).sin(); 2])
                .collect()
        };
        let mut sibilant = tone(6_000.0);
        de_esser.process(&mut sibilant, 2);
        let mut body = tone(300.0);
        de_esser.reset();
        de_esser.process(&mut body, 2);
        let peak = |buffer: &[f32]| buffer[24_000..].iter().fold(0.0f32, |a, s| a.max(s.abs()));
        assert!(
            peak(&sibilant) > 0.3,
            "the band passes: {}",
            peak(&sibilant)
        );
        assert!(peak(&body) < 0.05, "the rest does not: {}", peak(&body));

        let mut de_esser = DeEsserEffect::new(RATE);
        let mut sibilant = tone(6_000.0);
        de_esser.process(&mut sibilant, 2);
        let meter = de_esser.take_dynamics_meter().unwrap();
        assert!(meter.peak_reduction_db[0] > 4.0, "{meter:?}");
        // Reading it empties the peaks.
        assert_eq!(
            de_esser.take_dynamics_meter().unwrap().peak_reduction_db,
            [0.0; 2]
        );
    }
}
