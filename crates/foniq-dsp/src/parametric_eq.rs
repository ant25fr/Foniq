//! Parametric EQ of up to 24 bands. Each band is a bell, a shelf, a cut or a
//! notch; hears the stereo signal, one side of it, or its middle or its sides;
//! and is either fixed or dynamic, its gain following the level of the band
//! it works on.
//!
//! Nothing enabled passes the signal exactly.

use crate::glide::Glide;
use std::sync::OnceLock;

use foniq_core::effect::{EffectType, ParamDescriptor};

use crate::effect::AudioEffect;
use crate::parametric_eq_spectral::{self, Spectral};
use crate::rbj::Biquad;

pub const BANDS: usize = 24;
pub const PER_BAND: usize = 11;
pub const OUTPUT: usize = 0;
/// Where the per-band Spectral switches start: after every band's own
/// parameters, so those keep their places.
pub const SPECTRAL_BASE: usize = 1 + BANDS * PER_BAND;
pub const COUNT: usize = SPECTRAL_BASE + BANDS;

/// The index of band `band`'s Spectral switch: its response is applied to the
/// spectrum, with the same shape and no phase shift, at the cost of
/// [`crate::parametric_eq_spectral::LATENCY`] samples of compensated latency.
pub const fn spectral_param(band: usize) -> usize {
    SPECTRAL_BASE + band
}

/// What each of a band's parameters is, as its offset in the band.
pub mod field {
    pub const ENABLED: usize = 0;
    pub const KIND: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const GAIN: usize = 3;
    pub const Q: usize = 4;
    pub const CHANNEL: usize = 5;
    pub const MODE: usize = 6;
    pub const THRESHOLD: usize = 7;
    pub const RANGE: usize = 8;
    pub const ATTACK: usize = 9;
    pub const RELEASE: usize = 10;
}

/// The index of `field` in band `band`.
pub const fn band_param(band: usize, field: usize) -> usize {
    1 + band * PER_BAND + field
}

/// The shapes a band takes.
pub const KINDS: [&str; 6] = [
    "Bell",
    "Low shelf",
    "High shelf",
    "Low cut",
    "High cut",
    "Notch",
];
/// What a band hears.
pub const CHANNELS: [&str; 5] = ["Stereo", "Left", "Right", "Mid", "Side"];
/// How a band's gain is set.
pub const MODES: [&str; 2] = ["Static", "Dynamic"];

const FIELD_NAMES: [&str; PER_BAND] = [
    "On",
    "Type",
    "Freq",
    "Gain",
    "Q",
    "Channel",
    "Mode",
    "Threshold",
    "Range",
    "Attack",
    "Release",
];

fn band_descriptor(band: usize, field: usize) -> ParamDescriptor {
    // Bands start spread over the spectrum, 20 Hz to 20 kHz.
    let spread = 20.0 * 1_000.0_f32.powf(band as f32 / (BANDS - 1) as f32);
    let name: &'static str = Box::leak(format!("B{} {}", band + 1, FIELD_NAMES[field]).into());
    let (min, max, default, unit) = match field {
        field::ENABLED => (0.0, 1.0, 0.0, ""),
        field::KIND => (0.0, (KINDS.len() - 1) as f32, 0.0, ""),
        field::FREQUENCY => (10.0, 22_000.0, spread.round(), "Hz"),
        field::GAIN => (-24.0, 24.0, 0.0, "dB"),
        field::Q => (0.1, 18.0, 1.0, ""),
        field::CHANNEL => (0.0, (CHANNELS.len() - 1) as f32, 0.0, ""),
        field::MODE => (0.0, (MODES.len() - 1) as f32, 0.0, ""),
        field::THRESHOLD => (-60.0, 0.0, -24.0, "dB"),
        field::RANGE => (-24.0, 24.0, -6.0, "dB"),
        field::ATTACK => (0.1, 200.0, 10.0, "ms"),
        _ => (5.0, 2_000.0, 120.0, "ms"),
    };
    ParamDescriptor {
        name,
        min,
        max,
        default,
        unit,
    }
}

/// Every parameter: the output gain, then the bands one after the other.
pub fn params() -> &'static [ParamDescriptor] {
    static PARAMS: OnceLock<Vec<ParamDescriptor>> = OnceLock::new();
    PARAMS.get_or_init(|| {
        let mut all = vec![ParamDescriptor {
            name: "Output",
            min: -24.0,
            max: 24.0,
            default: 0.0,
            unit: "dB",
        }];
        for band in 0..BANDS {
            for field in 0..PER_BAND {
                all.push(band_descriptor(band, field));
            }
        }
        for band in 0..BANDS {
            let name: &'static str = Box::leak(format!("B{} Spectral", band + 1).into());
            all.push(ParamDescriptor {
                name,
                min: 0.0,
                max: 1.0,
                default: 0.0,
                unit: "",
            });
        }
        all
    })
}

fn is_discrete(field: usize) -> bool {
    matches!(
        field,
        field::ENABLED | field::KIND | field::CHANNEL | field::MODE
    )
}

fn value(params: &[f32], band: usize, field: usize) -> f32 {
    params
        .get(band_param(band, field))
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or_else(|| band_descriptor(band, field).default)
}

/// The filter a band's settings ask for, at `gain_db`.
fn configure(filter: &mut Biquad, kind: usize, frequency: f32, q: f32, gain_db: f32, rate: f32) {
    match kind {
        1 => filter.low_shelf(frequency, gain_db, rate),
        2 => filter.high_shelf(frequency, gain_db, rate),
        3 => filter.highpass(frequency, q, rate),
        4 => filter.lowpass(frequency, q, rate),
        5 => filter.notch(frequency, q, rate),
        _ => filter.peaking(frequency, q, gain_db, rate),
    }
}

/// Whether the band's kind has a gain a level can move.
fn has_gain(kind: usize) -> bool {
    kind <= 2
}

/// The response of band `band` alone at `hz`, in dB, at its set gain; 0 while
/// it is off.
pub fn band_response_db(params: &[f32], band: usize, hz: f32) -> f32 {
    if band >= BANDS || value(params, band, field::ENABLED) < 0.5 {
        return 0.0;
    }
    let rate = 48_000.0;
    let mut filter = Biquad::default();
    configure(
        &mut filter,
        // Rounded as the effect rounds it, so the plot draws what is heard.
        value(params, band, field::KIND).round() as usize,
        value(params, band, field::FREQUENCY),
        value(params, band, field::Q),
        value(params, band, field::GAIN),
        rate,
    );
    20.0 * filter.magnitude_at(hz, rate).max(1e-6).log10()
}

/// The response of the enabled bands at `hz`, in dB, with each at its set
/// gain: what a plot draws.
pub fn response_db(params: &[f32], hz: f32) -> f32 {
    let total: f32 = (0..BANDS)
        .map(|band| band_response_db(params, band, hz))
        .sum();
    total + value_output(params)
}

fn value_output(params: &[f32]) -> f32 {
    params
        .first()
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

/// Samples between two moves of a dynamic band's gain.
const GAIN_STEP: usize = 16;

#[derive(Clone, Copy, Default)]
struct BandState {
    filters: [Biquad; 2],
    detectors: [Biquad; 2],
    /// The level of the band, linear.
    envelope: f32,
    /// The gain the filters are set to now.
    gain_db: f32,
    /// Samples since a dynamic band's gain last followed its level, counted
    /// across blocks so their size changes nothing.
    since_update: usize,
}

pub struct ParametricEqEffect {
    params: Vec<f32>,
    rate: f32,
    bands: Vec<BandState>,
    dirty: [bool; BANDS],
    output: f32,
    /// Output as it glides to its knob.
    glide: Glide<1>,
    /// The spectral stage, there while the effect reports its latency.
    spectral: Option<Box<Spectral>>,
    spectral_dirty: bool,
}

impl ParametricEqEffect {
    pub fn new(sample_rate: f32) -> Self {
        let rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            params: params().iter().map(|p| p.default).collect(),
            rate,
            bands: vec![BandState::default(); BANDS],
            dirty: [true; BANDS],
            output: 1.0,
            glide: Glide::new(rate),
            spectral: None,
            spectral_dirty: true,
        }
    }

    /// Whether band `band` is set to Spectral.
    fn is_spectral(&self, band: usize) -> bool {
        self.params[spectral_param(band)] >= 0.5
    }

    /// Whether any enabled band asks for the spectral stage.
    fn wants_spectral(&self) -> bool {
        (0..BANDS)
            .any(|band| self.band_value(band, field::ENABLED) >= 0.5 && self.is_spectral(band))
    }

    /// The curves of the spectral bands, as their filters would answer.
    fn rebuild_curves(&mut self) {
        let Some(mut spectral) = self.spectral.take() else {
            return;
        };
        spectral.curves.reset();
        for band in 0..BANDS {
            if self.band_value(band, field::ENABLED) < 0.5 || !self.is_spectral(band) {
                continue;
            }
            let kind = self.band_value(band, field::KIND) as usize;
            let channel = self.band_value(band, field::CHANNEL) as usize;
            let mut filter = Biquad::default();
            configure(
                &mut filter,
                kind,
                self.band_value(band, field::FREQUENCY),
                self.band_value(band, field::Q),
                self.band_value(band, field::GAIN),
                self.rate,
            );
            for bin in 0..parametric_eq_spectral::BIN_COUNT {
                let hz = parametric_eq_spectral::bin_hz(bin, self.rate);
                spectral
                    .curves
                    .apply(channel, bin, filter.magnitude_at(hz, self.rate));
            }
        }
        self.spectral = Some(spectral);
        self.spectral_dirty = false;
    }

    fn band_value(&self, band: usize, field: usize) -> f32 {
        self.params[band_param(band, field)]
    }

    fn set_filters(&mut self, band: usize, gain_db: f32) {
        let kind = self.band_value(band, field::KIND) as usize;
        let (frequency, q) = (
            self.band_value(band, field::FREQUENCY),
            self.band_value(band, field::Q),
        );
        let rate = self.rate;
        let state = &mut self.bands[band];
        for filter in &mut state.filters {
            configure(filter, kind, frequency, q, gain_db, rate);
        }
        state.gain_db = gain_db;
    }

    fn process_band(&mut self, band: usize, buffer: &mut [f32], channels: usize) {
        let kind = self.band_value(band, field::KIND) as usize;
        let channel = self.band_value(band, field::CHANNEL) as usize;
        let dynamic = self.band_value(band, field::MODE) >= 0.5 && has_gain(kind);
        let gain = self.band_value(band, field::GAIN);
        if self.dirty[band] {
            self.set_filters(
                band,
                if dynamic {
                    self.bands[band].gain_db
                } else {
                    gain
                },
            );
            let (frequency, q) = (
                self.band_value(band, field::FREQUENCY),
                self.band_value(band, field::Q),
            );
            let rate = self.rate;
            for detector in &mut self.bands[band].detectors {
                detector.bandpass(frequency, q, rate);
            }
            self.dirty[band] = false;
        }
        if !dynamic && self.bands[band].gain_db != gain {
            self.set_filters(band, gain);
        }
        let (threshold, range) = (
            self.band_value(band, field::THRESHOLD),
            self.band_value(band, field::RANGE),
        );
        let attack =
            1.0 - (-1.0 / (self.band_value(band, field::ATTACK) / 1_000.0 * self.rate)).exp();
        let release =
            1.0 - (-1.0 / (self.band_value(band, field::RELEASE) / 1_000.0 * self.rate)).exp();
        let stereo_pair = channels >= 2;
        // Which of the two lanes the band works on.
        let (use_first, use_second) = match channel {
            1 | 3 => (true, false),
            2 | 4 => (false, stereo_pair),
            _ => (true, stereo_pair),
        };
        if (channel == 2 || channel == 4) && !stereo_pair {
            return;
        }
        let state = &mut self.bands[band];
        let frames = buffer.len() / channels;
        let mut done = 0;
        while done < frames {
            let block = (frames - done).min(GAIN_STEP - state.since_update);
            let mut peak = 0.0_f32;
            for frame in done..done + block {
                let base = frame * channels;
                let (mut first, mut second) =
                    (buffer[base], buffer.get(base + 1).copied().unwrap_or(0.0));
                if !stereo_pair {
                    second = 0.0;
                }
                let mid_side = channel >= 3 && stereo_pair;
                if mid_side {
                    let (l, r) = (first, second);
                    first = (l + r) * 0.5;
                    second = (l - r) * 0.5;
                }
                if use_first {
                    if dynamic {
                        peak = peak.max(state.detectors[0].process(first).abs());
                    }
                    first = state.filters[0].process(first);
                }
                if use_second {
                    if dynamic {
                        peak = peak.max(state.detectors[1].process(second).abs());
                    }
                    second = state.filters[1].process(second);
                }
                if mid_side {
                    let (m, s) = (first, second);
                    first = m + s;
                    second = m - s;
                }
                buffer[base] = first;
                if stereo_pair {
                    buffer[base + 1] = second;
                }
                if dynamic {
                    let coefficient = if peak > state.envelope {
                        attack
                    } else {
                        release
                    };
                    state.envelope += (peak - state.envelope) * coefficient;
                    peak = 0.0;
                }
            }
            done += block;
            state.since_update = (state.since_update + block) % GAIN_STEP;
            if dynamic && state.since_update == 0 {
                // The gain follows the level, every few samples.
                let level_db = 20.0 * state.envelope.max(1e-6).log10();
                let amount = ((level_db - threshold) / 12.0).clamp(0.0, 1.0);
                let target = gain + range * amount;
                if (target - state.gain_db).abs() > 0.01 {
                    let (frequency, q) = (
                        self.params[band_param(band, field::FREQUENCY)],
                        self.params[band_param(band, field::Q)],
                    );
                    let rate = self.rate;
                    for filter in &mut state.filters {
                        configure(filter, kind, frequency, q, target, rate);
                    }
                    state.gain_db = target;
                }
            }
        }
    }
}

impl AudioEffect for ParametricEqEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.rate as u32)
    }

    fn effect_type(&self) -> EffectType {
        EffectType::ParametricEq
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        params()
    }

    /// The windows of the spectral stage delay the whole signal, and only
    /// while it is there.
    fn latency_samples(&self) -> u32 {
        if self.spectral.is_some() {
            parametric_eq_spectral::LATENCY
        } else {
            0
        }
    }

    /// Asked of the main thread when a band is first set to Spectral, or the
    /// last one is set back, so the engine learns the new latency.
    fn reconfiguration_requested(&self) -> bool {
        self.wants_spectral() != self.spectral.is_some()
    }

    fn reconfigure_on_main_thread(&mut self) -> Result<(), String> {
        self.spectral = self.wants_spectral().then(|| Box::new(Spectral::new()));
        self.spectral_dirty = true;
        Ok(())
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = params().get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let mut value = value.clamp(descriptor.min, descriptor.max);
        if index == OUTPUT {
            self.output = 10f32.powf(value / 20.0);
        } else {
            if index >= SPECTRAL_BASE {
                value = value.round();
            } else {
                let field = (index - 1) % PER_BAND;
                if is_discrete(field) {
                    value = value.round();
                }
                self.dirty[(index - 1) / PER_BAND] = true;
            }
            self.spectral_dirty = true;
        }
        self.params[index] = value;
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    /// A dynamic band opens at its own gain, not flat.
    fn settle(&mut self) {
        for (band, state) in self.bands.iter_mut().enumerate() {
            state.gain_db = self.params[band_param(band, field::GAIN)];
        }
        self.dirty = [true; BANDS];
        self.glide.reset();
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let whole = buffer.len() / channels * channels;
        let buffer = &mut buffer[..whole];
        let staged = self.spectral.is_some();
        for band in 0..BANDS {
            // Until the stage is there, a Spectral band runs as a filter.
            if self.band_value(band, field::ENABLED) >= 0.5 && !(staged && self.is_spectral(band)) {
                self.process_band(band, buffer, channels);
            }
        }
        if staged {
            if self.spectral_dirty {
                self.rebuild_curves();
            }
            if let Some(spectral) = self.spectral.as_mut() {
                spectral.process(buffer, channels);
            }
        }
        for frame in buffer.chunks_exact_mut(channels) {
            let [output] = self.glide.frame([self.output]);
            for sample in frame {
                *sample *= output;
            }
        }
    }

    fn reset(&mut self) {
        self.glide.reset();
        for (band, state) in self.bands.iter_mut().enumerate() {
            for filter in state.filters.iter_mut().chain(state.detectors.iter_mut()) {
                filter.clear();
            }
            state.envelope = 0.0;
            state.since_update = 0;
            // A dynamic band starts over from its own gain.
            state.gain_db = self.params[band_param(band, field::GAIN)];
        }
        if let Some(spectral) = self.spectral.as_mut() {
            spectral.reset();
        }
        self.dirty = [true; BANDS];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn tone(frequency: f32, amplitude: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .flat_map(|n| {
                let v = amplitude * (std::f32::consts::TAU * frequency * n as f32 / RATE).sin();
                [v, v]
            })
            .collect()
    }

    fn rms_of(buffer: &[f32], channel: usize) -> f32 {
        let tail: Vec<f32> = buffer
            .iter()
            .skip(channel)
            .step_by(2)
            .skip(4_800)
            .copied()
            .collect();
        (tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32).sqrt()
    }

    fn eq_with(settings: &[(usize, usize, f32)]) -> ParametricEqEffect {
        let mut eq = ParametricEqEffect::new(RATE);
        for &(band, field, value) in settings {
            assert!(eq.set_param(band_param(band, field), value));
        }
        eq
    }

    #[test]
    fn it_describes_every_parameter_and_starts_flat() {
        assert_eq!(params().len(), COUNT);
        let mut eq = ParametricEqEffect::new(RATE);
        let input = tone(1_000.0, 0.5, 4_800);
        let mut output = input.clone();
        eq.process(&mut output, 2);
        assert_eq!(output, input);
    }

    #[test]
    fn a_bell_lifts_its_own_frequency_by_its_gain() {
        let mut eq = eq_with(&[
            (3, field::ENABLED, 1.0),
            (3, field::FREQUENCY, 1_000.0),
            (3, field::GAIN, 6.0),
            (3, field::Q, 1.0),
        ]);
        let mut at = tone(1_000.0, 0.25, 24_000);
        let before = rms_of(&at, 0);
        eq.process(&mut at, 2);
        let lift = 20.0 * (rms_of(&at, 0) / before).log10();
        assert!((lift - 6.0).abs() < 0.3, "{lift}");
        let mut far = tone(8_000.0, 0.25, 24_000);
        let before = rms_of(&far, 0);
        eq.process(&mut far, 2);
        assert!((rms_of(&far, 0) / before - 1.0).abs() < 0.05);
    }

    #[test]
    fn each_kind_shapes_the_signal_where_it_should() {
        let at = |kind: f32, hz: f32| {
            let mut eq = eq_with(&[
                (0, field::ENABLED, 1.0),
                (0, field::KIND, kind),
                (0, field::FREQUENCY, 1_000.0),
                (0, field::GAIN, 12.0),
                (0, field::Q, 0.7),
            ]);
            let mut signal = tone(hz, 0.25, 24_000);
            let before = rms_of(&signal, 0);
            eq.process(&mut signal, 2);
            20.0 * (rms_of(&signal, 0) / before).log10()
        };
        assert!(at(1.0, 100.0) > 9.0 && at(1.0, 10_000.0).abs() < 1.0);
        assert!(at(2.0, 10_000.0) > 9.0 && at(2.0, 100.0).abs() < 1.0);
        assert!(at(3.0, 100.0) < -12.0 && at(3.0, 10_000.0).abs() < 1.0);
        assert!(at(4.0, 10_000.0) < -12.0 && at(4.0, 100.0).abs() < 1.0);
        assert!(at(5.0, 1_000.0) < -20.0 && at(5.0, 100.0).abs() < 1.0);
    }

    #[test]
    fn a_band_hears_the_channel_it_is_set_to() {
        let boost = |channel: f32| {
            let mut eq = eq_with(&[
                (0, field::ENABLED, 1.0),
                (0, field::FREQUENCY, 1_000.0),
                (0, field::GAIN, 9.0),
                (0, field::CHANNEL, channel),
            ]);
            // A centred tone: the same on both sides, so no side at all.
            let mut signal = tone(1_000.0, 0.25, 24_000);
            let before = rms_of(&signal, 0);
            eq.process(&mut signal, 2);
            (
                20.0 * (rms_of(&signal, 0) / before).log10(),
                20.0 * (rms_of(&signal, 1) / before).log10(),
            )
        };
        let (l, r) = boost(1.0);
        assert!(l > 7.0 && r.abs() < 0.3);
        let (l, r) = boost(2.0);
        assert!(r > 7.0 && l.abs() < 0.3);
        let (l, r) = boost(3.0);
        assert!(l > 7.0 && r > 7.0);
        // Nothing to lift on the side of a centred sound.
        let (l, r) = boost(4.0);
        assert!(l.abs() < 0.3 && r.abs() < 0.3);
    }

    #[test]
    fn a_dynamic_band_moves_only_while_the_level_is_over_its_threshold() {
        let settings = [
            (0, field::ENABLED, 1.0),
            (0, field::FREQUENCY, 1_000.0),
            (0, field::GAIN, 0.0),
            (0, field::MODE, 1.0),
            (0, field::THRESHOLD, -30.0),
            (0, field::RANGE, -12.0),
            (0, field::ATTACK, 1.0),
        ];
        let change = |amplitude: f32| {
            let mut eq = eq_with(&settings);
            let mut signal = tone(1_000.0, amplitude, 48_000);
            let before = rms_of(&signal, 0);
            eq.process(&mut signal, 2);
            20.0 * (rms_of(&signal, 0) / before).log10()
        };
        // 0.003 is 50 dB under full scale, under the threshold.
        assert!(change(0.003).abs() < 0.5);
        assert!(change(0.5) < -8.0);
    }

    #[test]
    fn it_survives_any_layout_and_hostile_values() {
        let mut eq = eq_with(&[
            (0, field::ENABLED, 1.0),
            (0, field::CHANNEL, 4.0),
            (1, field::ENABLED, 1.0),
            (1, field::MODE, 1.0),
            (2, field::ENABLED, 1.0),
            (2, field::CHANNEL, 2.0),
        ]);
        assert!(!eq.set_param(band_param(0, field::GAIN), f32::NAN));
        assert!(!eq.set_param(COUNT + 5, 1.0));
        for channels in [1, 2, 3, 6] {
            let mut buffer = vec![0.3; channels * 64 + channels - 1];
            eq.process(&mut buffer, channels);
            assert!(buffer.iter().all(|v| v.is_finite()));
        }
        eq.process(&mut [], 2);
        eq.process(&mut [0.1, 0.2], 0);
        eq.reset();
    }

    #[test]
    fn the_plot_matches_what_the_band_does() {
        let mut eq = eq_with(&[
            (0, field::ENABLED, 1.0),
            (0, field::FREQUENCY, 2_000.0),
            (0, field::GAIN, -9.0),
        ]);
        let params: Vec<f32> = (0..COUNT).map(|i| eq.get_param(i)).collect();
        assert!((response_db(&params, 2_000.0) + 9.0).abs() < 0.1);
        assert!(response_db(&params, 100.0).abs() < 0.5);
        let mut signal = tone(2_000.0, 0.25, 24_000);
        let before = rms_of(&signal, 0);
        eq.process(&mut signal, 2);
        let measured = 20.0 * (rms_of(&signal, 0) / before).log10();
        assert!((measured - response_db(&params, 2_000.0)).abs() < 0.3);
    }

    #[test]
    fn a_spectral_band_asks_for_latency_and_reports_it_once_the_stage_is_there() {
        let mut eq = eq_with(&[
            (0, field::ENABLED, 1.0),
            (0, field::FREQUENCY, 1_000.0),
            (0, field::GAIN, 6.0),
        ]);
        assert!(!eq.reconfiguration_requested());
        assert_eq!(eq.latency_samples(), 0);
        assert!(eq.set_param(spectral_param(0), 1.0));
        assert!(eq.reconfiguration_requested());
        // Until it is reconfigured the band still works as a filter.
        assert_eq!(eq.latency_samples(), 0);
        eq.reconfigure_on_main_thread().unwrap();
        assert!(!eq.reconfiguration_requested());
        assert_eq!(eq.latency_samples(), parametric_eq_spectral::LATENCY);
        assert!(eq.set_param(spectral_param(0), 0.0));
        assert!(eq.reconfiguration_requested());
        eq.reconfigure_on_main_thread().unwrap();
        assert_eq!(eq.latency_samples(), 0);
    }

    #[test]
    fn a_spectral_bell_lifts_its_frequency_like_the_filter_does_without_a_shift() {
        let settings = [
            (3, field::ENABLED, 1.0),
            (3, field::FREQUENCY, 1_000.0),
            (3, field::GAIN, 6.0),
            (3, field::Q, 1.0),
        ];
        let mut eq = eq_with(&settings);
        assert!(eq.set_param(spectral_param(3), 1.0));
        eq.reconfigure_on_main_thread().unwrap();
        let frames = 48_000;
        let mut at = tone(1_000.0, 0.25, frames);
        let before = rms_of(&at, 0);
        for block in at.chunks_mut(512 * 2) {
            eq.process(block, 2);
        }
        let lift = 20.0 * (rms_of(&at, 0) / before).log10();
        assert!((lift - 6.0).abs() < 0.5, "{lift}");
    }

    #[test]
    fn the_spectral_switches_leave_the_band_parameters_where_they_were() {
        assert_eq!(band_param(0, field::ENABLED), 1);
        assert_eq!(band_param(BANDS - 1, field::RELEASE), SPECTRAL_BASE - 1);
        assert_eq!(params().len(), COUNT);
        assert_eq!(params()[spectral_param(5)].name, "B6 Spectral");
    }

    #[test]
    fn a_dynamic_band_sounds_the_same_at_any_block_size_and_after_a_reset() {
        let build = || {
            let mut eq = ParametricEqEffect::new(RATE);
            for (field, value) in [
                (field::ENABLED, 1.0),
                (field::MODE, 1.0),
                (field::GAIN, 6.0),
                (field::THRESHOLD, -30.0),
                (field::RANGE, -12.0),
                (field::FREQUENCY, 500.0),
            ] {
                eq.set_param(band_param(0, field), value);
            }
            eq.settle();
            eq
        };
        let input = tone(500.0, 0.5, 4_000);
        let run = |eq: &mut ParametricEqEffect, block: usize| {
            let mut out = input.clone();
            for part in out.chunks_mut(2 * block) {
                eq.process(part, 2);
            }
            out
        };
        let whole = run(&mut build(), 512);
        assert_eq!(whole, run(&mut build(), 1));
        assert_eq!(whole, run(&mut build(), 37));
        let mut used = build();
        run(&mut used, 512);
        used.reset();
        assert_eq!(whole, run(&mut used, 512));
    }
}
