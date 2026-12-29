//! Vocoder: splits the signal (the modulator, a voice or a drum) into bands,
//! follows the level of each, and lets a carrier through the same bands at
//! those levels. The carrier is noise, a sawtooth, or the sidechain, as in
//! Live's Vocoder.

use crate::glide::Glide;
use foniq_core::effect::{EffectType, ParamDescriptor, ScopeMeter, SCOPE_SLICES};
use foniq_core::routing::{ExternalInputBlock, ExternalInputDescriptor, ExternalInputId};

use crate::effect::AudioEffect;
use crate::quiet::Quiet;
use crate::rbj::Biquad;

pub mod param {
    pub const CARRIER: usize = 0;
    pub const PITCH: usize = 1;
    pub const BANDS: usize = 2;
    pub const LOW: usize = 3;
    pub const HIGH: usize = 4;
    pub const FORMANT: usize = 5;
    pub const ATTACK: usize = 6;
    pub const RELEASE: usize = 7;
    pub const MIX: usize = 8;
    pub const GAIN: usize = 9;
    pub const COUNT: usize = 10;
}

/// The values of [`param::CARRIER`].
pub mod carrier {
    pub const NOISE: usize = 0;
    pub const SAW: usize = 1;
    pub const SIDECHAIN: usize = 2;
}

pub const MAX_BANDS: usize = 32;
const _: () = assert!(MAX_BANDS <= SCOPE_SLICES);
/// The level, in dB under full scale, that a band's reading of 0 stands for.
pub const BAND_LEVEL_FLOOR_DB: f32 = -60.0;

/// A band's envelope as a reading byte: 0 is [`BAND_LEVEL_FLOOR_DB`] or less,
/// 255 full scale. The envelope is about half the peak of what the band
/// passes, so it is doubled to read as that peak.
pub fn band_level_byte(envelope: f32) -> u8 {
    let level = envelope * 2.0;
    if !(level.is_finite() && level > 0.0) {
        return 0;
    }
    let db = 20.0 * level.log10();
    ((db - BAND_LEVEL_FLOOR_DB) / -BAND_LEVEL_FLOOR_DB * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}
const SIDECHAIN: ExternalInputId = ExternalInputId(0);
/// Silence after which every band has died away.
const REST_SECONDS: f32 = 1.5;

const fn descriptor(
    name: &'static str,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
) -> ParamDescriptor {
    ParamDescriptor {
        name,
        min,
        max,
        default,
        unit,
    }
}

pub static VOCODER_PARAMS: &[ParamDescriptor] = &[
    descriptor("Carrier", 0.0, 2.0, carrier::SAW as f32, ""),
    descriptor("Pitch", 24.0, 96.0, 48.0, "st"),
    descriptor("Bands", 4.0, MAX_BANDS as f32, 16.0, ""),
    descriptor("Low", 60.0, 1_000.0, 120.0, "Hz"),
    descriptor("High", 2_000.0, 16_000.0, 8_000.0, "Hz"),
    descriptor("Formant", -12.0, 12.0, 0.0, "st"),
    descriptor("Attack", 0.5, 100.0, 3.0, "ms"),
    descriptor("Release", 5.0, 500.0, 60.0, "ms"),
    descriptor("Mix", 0.0, 1.0, 1.0, ""),
    descriptor("Gain", -24.0, 24.0, 0.0, "dB"),
];

/// Where the carrier's noise starts, at creation and at every reset.
const NOISE_SEED: u32 = 0x1234_5679;

pub struct VocoderEffect {
    params: [f32; param::COUNT],
    sample_rate: f32,
    modulator: [Biquad; MAX_BANDS],
    carrier: [Biquad; MAX_BANDS],
    envelope: [f32; MAX_BANDS],
    /// How much each band is raised, so that all bands together keep the
    /// level of the modulator.
    makeup: f32,
    /// Mix and makeup as they glide to their knobs.
    knobs: Glide<2>,
    bands: usize,
    dirty: bool,
    phase: f32,
    noise: u32,
    inputs: [ExternalInputDescriptor; 1],
    quiet: Quiet,
}

impl VocoderEffect {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            params: std::array::from_fn(|index| VOCODER_PARAMS[index].default),
            sample_rate,
            modulator: [Biquad::default(); MAX_BANDS],
            carrier: [Biquad::default(); MAX_BANDS],
            envelope: [0.0; MAX_BANDS],
            makeup: 1.0,
            knobs: Glide::new(sample_rate),
            bands: 16,
            dirty: true,
            phase: 0.0,
            noise: NOISE_SEED,
            inputs: [ExternalInputDescriptor {
                id: SIDECHAIN,
                name: "Carrier".into(),
                channels: 2,
            }],
            quiet: Quiet::default(),
        }
    }

    /// The bands' centres, evenly spaced in pitch from Low to High.
    pub fn band_frequencies(&self) -> impl Iterator<Item = f32> + '_ {
        let bands = self.params[param::BANDS]
            .round()
            .clamp(4.0, MAX_BANDS as f32) as usize;
        let low = self.params[param::LOW];
        let high = self.params[param::HIGH].max(low * 2.0);
        let ratio = (high / low).powf(1.0 / (bands - 1) as f32);
        (0..bands).map(move |band| low * ratio.powi(band as i32))
    }

    fn tune(&mut self) {
        let rate = self.sample_rate;
        let frequencies: [f32; MAX_BANDS] = {
            let mut out = [0.0; MAX_BANDS];
            for (slot, frequency) in out.iter_mut().zip(self.band_frequencies()) {
                *slot = frequency;
            }
            out
        };
        let bands = self.band_frequencies().count();
        let spacing = if bands > 1 {
            frequencies[1] / frequencies[0]
        } else {
            2.0
        };
        // Neighbouring bands cross where each is half down.
        let q = spacing.sqrt() / (spacing - 1.0);
        let shift = 2f32.powf(self.params[param::FORMANT] / 12.0);
        let filters = self.modulator.iter_mut().zip(self.carrier.iter_mut());
        for ((modulator, carrier), &frequency) in filters.zip(&frequencies).take(bands) {
            modulator.bandpass(frequency, q, rate);
            carrier.bandpass(frequency * shift, q, rate);
        }
        self.envelope[bands..].fill(0.0);
        self.bands = bands;
        // A band passes about 1/q of a flat spectrum; the envelope of a band
        // is about half its peak.
        self.makeup = 2.0 * q.sqrt() * 10f32.powf(self.params[param::GAIN] / 20.0);
        self.dirty = false;
    }

    fn noise(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// A sawtooth at the Pitch, its corners rounded off to keep aliasing down.
    fn saw(&mut self) -> f32 {
        let hz = 440.0 * 2f32.powf((self.params[param::PITCH] - 69.0) / 12.0);
        let step = (hz / self.sample_rate).min(0.45);
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let mut value = 2.0 * self.phase - 1.0;
        let t = self.phase;
        if t < step {
            let x = t / step;
            value -= x + x - x * x - 1.0;
        } else if t > 1.0 - step {
            let x = (t - 1.0) / step;
            value -= x * x + x + x + 1.0;
        }
        value
    }

    fn coefficient(&self, milliseconds: f32) -> f32 {
        1.0 - (-1.0 / (milliseconds.max(0.1) / 1000.0 * self.sample_rate)).exp()
    }
}

impl AudioEffect for VocoderEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Vocoder
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        VOCODER_PARAMS
    }

    fn external_inputs(&self) -> &[ExternalInputDescriptor] {
        &self.inputs
    }

    /// The level each band of the modulator holds, for the bands drawn on its
    /// card: `peaks[band]` is [`band_level_byte`] of its envelope (the bands
    /// in use first, the rest 0) and `head` says how many bands are in use,
    /// so a reading made under other settings is told from the current one.
    fn take_scope(&mut self) -> Option<ScopeMeter> {
        let mut scope = ScopeMeter {
            peaks: [0; SCOPE_SLICES],
            head: self.bands as u8,
        };
        for (peak, envelope) in scope.peaks.iter_mut().zip(&self.envelope).take(self.bands) {
            *peak = band_level_byte(*envelope);
        }
        Some(scope)
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = VOCODER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        if self.params[index] != value {
            self.params[index] = value;
            self.dirty = true;
            self.quiet.wake();
        }
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        self.process_with_inputs(buffer, channels, &[]);
    }

    fn process_with_inputs(
        &mut self,
        buffer: &mut [f32],
        channels: usize,
        inputs: &[ExternalInputBlock<'_>],
    ) {
        if channels == 0 {
            return;
        }
        // Without its modulator a vocoder says nothing, whatever the carrier.
        let heard_nothing = Quiet::silence(buffer);
        if self
            .quiet
            .rests(heard_nothing, REST_SECONDS, self.sample_rate)
        {
            // What the bands still hold is all but gone: let the card read
            // silence rather than a frozen level.
            self.envelope = [0.0; MAX_BANDS];
            self.knobs.reset();
            return;
        }
        if self.dirty {
            self.tune();
        }
        let source = self.params[param::CARRIER].round() as usize;
        let sidechain = inputs
            .iter()
            .find(|input| input.id == SIDECHAIN && input.connected && input.channels > 0);
        let attack = self.coefficient(self.params[param::ATTACK]);
        let release = self.coefficient(self.params[param::RELEASE]);
        let mix = self.params[param::MIX];
        let finite = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
        for (index, frame) in buffer.chunks_exact_mut(channels).enumerate() {
            let heard =
                frame.iter().take(2).map(|s| finite(*s)).sum::<f32>() / frame.len().min(2) as f32;
            let carried = match (source, sidechain) {
                (carrier::NOISE, _) => self.noise(),
                (carrier::SIDECHAIN, Some(input)) => {
                    let at = index * input.channels;
                    input
                        .samples
                        .get(at..at + input.channels)
                        .map_or(0.0, |frame| {
                            frame.iter().map(|s| finite(*s)).sum::<f32>() / input.channels as f32
                        })
                }
                // Without a sidechain, the sawtooth carries.
                _ => self.saw(),
            };
            let mut wet = 0.0;
            for band in 0..self.bands {
                let level = self.modulator[band].process(heard).abs();
                let envelope = &mut self.envelope[band];
                let rate = if level > *envelope { attack } else { release };
                *envelope += (level - *envelope) * rate;
                if *envelope < 1e-12 {
                    *envelope = 0.0;
                }
                wet += self.carrier[band].process(carried) * *envelope;
            }
            let [mix, makeup] = self.knobs.frame([mix, self.makeup]);
            let wet = wet * makeup;
            for sample in frame.iter_mut().take(2) {
                *sample = finite(*sample) * (1.0 - mix) + wet * mix;
            }
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.quiet.wake();
        self.envelope = [0.0; MAX_BANDS];
        self.knobs.reset();
        // The carrier starts over too, so a restart sounds as the first start.
        self.phase = 0.0;
        self.noise = NOISE_SEED;
        self.modulator.iter_mut().for_each(Biquad::clear);
        self.carrier.iter_mut().for_each(Biquad::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    /// One second of a 300 Hz tone through a vocoder set by `edits`.
    fn vocoded(edits: &[(usize, f32)], hz: f32) -> Vec<f32> {
        let mut vocoder = VocoderEffect::new(RATE);
        for &(index, value) in edits {
            vocoder.set_param(index, value);
        }
        let mut buffer: Vec<f32> = (0..RATE as usize)
            .flat_map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * hz / RATE).sin() * 0.3;
                [s, s]
            })
            .collect();
        vocoder.process(&mut buffer, 2);
        buffer.split_off(buffer.len() / 2)
    }

    #[test]
    fn a_dry_mix_passes_the_signal_untouched() {
        let output = vocoded(&[(param::MIX, 0.0)], 300.0);
        let peak = output.iter().fold(0.0f32, |top, s| top.max(s.abs()));
        assert!((peak - 0.3).abs() < 1e-3, "{peak}");
    }

    #[test]
    fn the_carrier_comes_through_at_the_level_of_the_modulator() {
        for source in [carrier::NOISE, carrier::SAW] {
            let output = vocoded(&[(param::CARRIER, source as f32)], 300.0);
            let level = rms(&output);
            // The tone is 0.21 RMS: the vocoded sound stays in its range.
            assert!((0.02..0.6).contains(&level), "{source}: {level}");
        }
    }

    #[test]
    fn the_carrier_sounds_only_in_the_bands_the_modulator_fills() {
        let output = vocoded(&[(param::CARRIER, carrier::NOISE as f32)], 300.0);
        let mono: Vec<f32> = output.iter().step_by(2).copied().collect();
        let near = crate::rbj::level_at(&mono, 300.0, RATE);
        let far = crate::rbj::level_at(&mono, 5_000.0, RATE);
        assert!(near > 10.0 * far, "{near} {far}");
    }

    fn tone(seconds: f32, hz: f32) -> Vec<f32> {
        (0..(RATE * seconds) as usize)
            .flat_map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * hz / RATE).sin() * 0.5;
                [s, s]
            })
            .collect()
    }

    #[test]
    fn the_bands_report_the_level_of_the_modulator_they_hear() {
        let mut vocoder = VocoderEffect::new(RATE);
        let mut buffer = tone(0.5, 1_000.0);
        vocoder.process(&mut buffer, 2);
        let scope = vocoder.take_scope().expect("a reading");
        assert_eq!(usize::from(scope.head), vocoder.bands);
        let centres: Vec<f32> = vocoder.band_frequencies().collect();
        let nearest = (0..centres.len())
            .min_by(|a, b| {
                (centres[*a] / 1_000.0)
                    .ln()
                    .abs()
                    .total_cmp(&(centres[*b] / 1_000.0).ln().abs())
            })
            .unwrap();
        let loudest = (0..centres.len())
            .max_by_key(|band| scope.peaks[*band])
            .unwrap();
        assert!(
            loudest.abs_diff(nearest) <= 1,
            "{loudest} against {nearest}"
        );
        // A band far from the tone reads far under the one it fills.
        let far = scope.peaks[0].max(scope.peaks[centres.len() - 1]);
        assert!(scope.peaks[loudest] > far + 60, "{scope:?}");
        // Bands past those in use read nothing.
        assert!(scope.peaks[centres.len()..].iter().all(|p| *p == 0));
    }

    #[test]
    fn the_reading_follows_the_number_of_bands_and_falls_silent_as_the_bands_die_away() {
        let mut vocoder = VocoderEffect::new(RATE);
        vocoder.set_param(param::BANDS, 8.0);
        let mut buffer = tone(0.3, 500.0);
        vocoder.process(&mut buffer, 2);
        assert_eq!(vocoder.take_scope().unwrap().head, 8);
        assert!(vocoder.take_scope().unwrap().peaks.iter().any(|p| *p > 0));
        // Silence long enough for the bands to die away: every band reads 0.
        vocoder.set_param(param::RELEASE, 5.0);
        let mut quiet = vec![0.0f32; 2 * RATE as usize];
        vocoder.process(&mut quiet, 2);
        assert!(vocoder.take_scope().unwrap().peaks.iter().all(|p| *p == 0));
    }

    #[test]
    fn a_band_reading_is_in_range_for_any_envelope() {
        assert_eq!(band_level_byte(0.0), 0);
        assert_eq!(band_level_byte(f32::NAN), 0);
        assert_eq!(band_level_byte(-1.0), 0);
        assert_eq!(band_level_byte(f32::INFINITY), 0);
        assert_eq!(band_level_byte(0.5), 255);
        assert_eq!(band_level_byte(1.0e6), 255);
        // 6 dB under full scale sits 10% under the top.
        assert!((i32::from(band_level_byte(0.25)) - 230).abs() <= 1);
    }

    #[test]
    fn silence_stays_silent_whatever_the_carrier() {
        let mut vocoder = VocoderEffect::new(RATE);
        vocoder.set_param(param::CARRIER, carrier::NOISE as f32);
        let mut buffer = vec![0.0; 4_096];
        for _ in 0..30 {
            buffer.fill(0.0);
            vocoder.process(&mut buffer, 2);
            assert!(buffer.iter().all(|sample| *sample == 0.0));
        }
    }

    #[test]
    fn a_reset_vocoder_sounds_as_a_new_one_does() {
        for carrier in [
            carrier::NOISE as f32,
            carrier::SAW as f32,
            carrier::SIDECHAIN as f32,
        ] {
            let play = |vocoder: &mut VocoderEffect| {
                let mut buffer: Vec<f32> = (0..4_096)
                    .flat_map(|i| {
                        let s = (i as f32 * 0.05).sin() * 0.4;
                        [s, s]
                    })
                    .collect();
                vocoder.process(&mut buffer, 2);
                buffer
            };
            let mut used = VocoderEffect::new(RATE);
            used.set_param(param::CARRIER, carrier);
            play(&mut used);
            used.reset();
            let mut fresh = VocoderEffect::new(RATE);
            fresh.set_param(param::CARRIER, carrier);
            assert_eq!(play(&mut used), play(&mut fresh), "carrier {carrier}");
        }
    }
}
