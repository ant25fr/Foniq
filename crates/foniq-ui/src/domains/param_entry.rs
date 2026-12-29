//! Typed entry for built-in device parameters: how each value reads and
//! what typed text means, with one entry open across all devices.

use foniq_core::device_preset::DevicePresetKind;
use foniq_core::effect::{EffectType, ParamDescriptor};
use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;

use crate::domains::device_params::DeviceSlot;

/// How a stored parameter value is shown and typed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamFormat {
    Decibels,
    /// A linear amplitude shown in decibels, where 0 is "-inf". Typed
    /// levels below `floor_db` are refused rather than read as silence.
    Amplitude {
        floor_db: f32,
    },
    /// A Drive amount, stored 0..1, shown as the gain it puts into the
    /// shaper.
    PreGain,
    /// A Reverb room size, stored 0..1, shown as the seconds its tail
    /// takes to fall 60 dB.
    DecayTime,
    Hertz,
    /// A whole divider of the device's sample rate, shown as the rate it
    /// leaves, or as a fraction when the sample rate is not known.
    RateDivider {
        host_rate: Option<u32>,
    },
    Milliseconds,
    /// Milliseconds, where values below `auto_below` read and type as
    /// "Auto".
    AutoMilliseconds {
        auto_below: f32,
    },
    /// Stored in seconds, shown in milliseconds below one second.
    Seconds,
    /// Stored 0..1, shown 0..100 %.
    Percent,
    Ratio,
    /// A MIDI note, shown and typed by name ("C4", "F#2") or number.
    Note,
    /// Stored -1..1, shown as the mixer shows pan ("C", "L50", "R30").
    Pan,
    /// A choice stored as its place in this list, shown and typed by name.
    Names(&'static [&'static str]),
    Number {
        decimals: u8,
        unit: &'static str,
    },
    /// A choice, switch or ratio the device holds in whole steps of this
    /// size. Only the wheel uses it; see [`wheel_format`].
    Stepped(f32),
}

impl ParamFormat {
    pub fn for_descriptor(descriptor: &ParamDescriptor) -> Self {
        match descriptor.unit {
            "dB" => Self::Decibels,
            "Hz" => Self::Hertz,
            "ms" => Self::Milliseconds,
            "s" => Self::Seconds,
            ":1" => Self::Ratio,
            "note" => Self::Note,
            "" | "%" if descriptor.min == 0.0 && descriptor.max <= 1.0 => Self::Percent,
            unit @ ("deg" | "bit") => Self::Number { decimals: 0, unit },
            unit => Self::Number { decimals: 2, unit },
        }
    }

    /// The value with its unit, as shown under a control.
    pub fn format(self, value: f32) -> String {
        match self {
            Self::Amplitude { .. } if value <= 0.0 || !value.is_finite() => "-inf dB".into(),
            Self::Hertz if value >= 1000.0 => format!("{:.1} kHz", value / 1000.0),
            Self::RateDivider {
                host_rate: Some(rate),
            } => Self::Hertz.format(rate as f32 / value.round().max(1.0)),
            Self::RateDivider { host_rate: None } => format!("1/{}", self.edit_text(value)),
            Self::DecayTime => format!("{} s", self.edit_text(value)),
            // Its text for a second or more already says so.
            Self::Seconds if value >= 1.0 => self.edit_text(value),
            Self::Amplitude { .. }
            | Self::Decibels
            | Self::PreGain
            | Self::Seconds
            | Self::Hertz => {
                format!("{} {}", self.edit_text(value), self.unit(value))
            }
            Self::Milliseconds => format!("{} ms", self.edit_text(value)),
            Self::AutoMilliseconds { auto_below } if value < auto_below => "Auto".into(),
            Self::AutoMilliseconds { .. } => Self::Milliseconds.format(value),
            Self::Percent => format!("{} %", self.edit_text(value)),
            Self::Ratio => format!("{} :1", self.edit_text(value)),
            Self::Note | Self::Pan | Self::Names(_) => self.edit_text(value),
            Self::Number { unit: "", .. } | Self::Stepped(_) => self.edit_text(value),
            Self::Number { unit, .. } => format!("{} {unit}", self.edit_text(value)),
        }
    }

    /// The number alone, as it appears when typing starts.
    pub fn edit_text(self, value: f32) -> String {
        match self {
            Self::Amplitude { .. } if value <= 0.0 || !value.is_finite() => "-inf".into(),
            Self::Amplitude { .. } => format!("{:.1}", foniq_core::level::amplitude_to_db(value)),
            Self::Decibels => format!("{value:.1}"),
            Self::DecayTime => format!("{:.1}", foniq_dsp::reverb::decay_seconds(value)),
            Self::PreGain => format!(
                "{:.1}",
                foniq_core::level::amplitude_to_db(foniq_dsp::drive::drive_gain(value))
            ),
            Self::Hertz if value >= 1000.0 => format!("{:.2}k", value / 1000.0),
            Self::Hertz if value < 10.0 => format!("{value:.2}"),
            Self::Hertz => format!("{value:.0}"),
            Self::RateDivider {
                host_rate: Some(rate),
            } => Self::Hertz.edit_text(rate as f32 / value.round().max(1.0)),
            Self::RateDivider { host_rate: None } => format!("{:.0}", value.round()),
            Self::Milliseconds => format!("{value:.1}"),
            Self::AutoMilliseconds { auto_below } if value < auto_below => "Auto".into(),
            Self::AutoMilliseconds { .. } => Self::Milliseconds.edit_text(value),
            Self::Seconds if value < 1.0 => format!("{:.0}", value * 1000.0),
            // A bare number reads back as milliseconds.
            Self::Seconds => format!("{value:.2} s"),
            Self::Percent => format!("{:.0}", value * 100.0),
            Self::Ratio => format!("{value:.1}"),
            Self::Note => foniq_core::midi::pitch_name(value.round().clamp(0.0, 127.0) as u8),
            Self::Names(names) => names
                .get(value.round().max(0.0) as usize)
                .copied()
                .unwrap_or_default()
                .to_string(),
            Self::Pan => match (value * 100.0).round() {
                side if side < 0.0 => format!("L{:.0}", -side),
                side if side > 0.0 => format!("R{side:.0}"),
                _ => "C".into(),
            },
            Self::Number { decimals, .. } => format!("{value:.*}", decimals as usize),
            Self::Stepped(_) => format!("{value}"),
        }
    }

    /// Whether a wheel notch moves this value one whole step.
    pub fn is_stepped(self) -> bool {
        matches!(
            self,
            Self::Names(_) | Self::Note | Self::RateDivider { .. } | Self::Stepped(_)
        ) || matches!(self, Self::Number { decimals: 0, .. })
    }

    /// The value after `notches` of the mouse wheel (negative turns down),
    /// moving by what the control shows: a decibel for levels, a whole step
    /// for choices and counts, a twelfth of an octave for frequencies and
    /// long times, a share of the range otherwise. `fine` slows it. The
    /// result is rounded to what the control can display, so a notch always
    /// changes the reading and never skips one.
    pub fn wheel(self, value: f32, min: f32, max: f32, notches: f32, fine: bool) -> f32 {
        let range = (max - min).max(f32::EPSILON);
        let slow = if fine { 0.2 } else { 1.0 };
        let linear = |unit: f32, step: f32| {
            let step = (step * slow).max(unit);
            snap(value + notches * step, unit)
        };
        // A twelfth of an octave, but never less than `unit`, the smallest
        // change the reading can show there.
        let log = |unit: f32| {
            if value <= 0.0 || notches == 0.0 {
                return value;
            }
            let target = value * (notches * slow / 12.0).exp2();
            let least = value + notches.clamp(-1.0, 1.0) * unit;
            if notches > 0.0 {
                target.max(least)
            } else {
                target.min(least)
            }
        };
        let moved = match self {
            Self::Amplitude { floor_db } => {
                if value <= 0.0 && notches <= 0.0 {
                    return min.max(0.0);
                }
                // Silence sits one step under the floor.
                let db = if value <= 0.0 {
                    floor_db - slow
                } else {
                    foniq_core::level::amplitude_to_db(value)
                };
                let next = snap(db + notches * slow, 0.1);
                if next < floor_db {
                    return min.max(0.0);
                }
                foniq_core::level::db_to_amplitude(next)
            }
            Self::Names(_) | Self::Note | Self::RateDivider { .. } => linear(1.0, 1.0),
            Self::Number { decimals, .. } => {
                let unit = 10f32.powi(-i32::from(decimals));
                linear(unit, snap(range / 100.0, unit))
            }
            Self::Stepped(step) => snap(value + notches * step, step),
            Self::Percent => linear(0.01, 0.01_f32.max(range / 100.0)),
            Self::Pan => linear(0.01, 0.02),
            Self::Decibels => linear(0.1, (range / 100.0).clamp(0.1, 1.0)),
            Self::Ratio => linear(0.1, (range / 100.0).max(0.1)),
            Self::PreGain => {
                let decibels =
                    foniq_core::level::amplitude_to_db(foniq_dsp::drive::drive_gain(value));
                let next = snap(decibels + notches * 0.5 * slow, 0.1).max(0.0);
                foniq_dsp::drive::amount_for_gain(foniq_core::level::db_to_amplitude(next))
            }
            Self::DecayTime => {
                let seconds = foniq_dsp::reverb::decay_seconds(value);
                let step = (seconds * 0.06 * slow).max(0.1);
                foniq_dsp::reverb::room_for_decay(seconds + notches * step)
            }
            // Above a kilohertz the reading shows hundreds.
            Self::Hertz if min > 0.0 => log(if value < 10.0 {
                0.01
            } else if value < 1000.0 {
                1.0
            } else {
                100.0
            }),
            Self::Hertz => {
                let least = if value.abs() >= 1000.0 { 100.0 } else { 1.0 };
                linear(1.0, (range / 100.0).max(least))
            }
            Self::Seconds if min > 0.0 && max / min >= 20.0 => {
                log(if value < 1.0 { 0.001 } else { 0.01 })
            }
            Self::Milliseconds if min > 0.0 && max / min >= 20.0 => log(0.1),
            Self::Milliseconds => linear(0.1, range / 100.0),
            Self::Seconds => linear(0.001, range / 100.0),
            _ => linear(0.0, range / 100.0),
        };
        moved.clamp(min, max)
    }

    fn unit(self, value: f32) -> &'static str {
        match self {
            Self::Hertz => "Hz",
            Self::Seconds if value < 1.0 => "ms",
            Self::Seconds => "s",
            _ => "dB",
        }
    }

    /// The stored value typed text means, or `None` when it is not a
    /// number in `min..=max`. A unit may follow the number; a "k" suffix on
    /// frequencies means kHz, and times are milliseconds unless "s" follows.
    pub fn parse(self, text: &str, min: f32, max: f32) -> Option<f32> {
        let text = text.trim().to_ascii_lowercase();
        if matches!(self, Self::Note) {
            if let Some(pitch) = note_from_name(&text) {
                return (min..=max).contains(&pitch).then_some(pitch);
            }
        }
        if matches!(self, Self::Pan) {
            return parse_pan(&text).filter(|value| (min..=max).contains(value));
        }
        if let Self::Names(names) = self {
            return names
                .iter()
                .position(|name| name.to_ascii_lowercase() == text)
                .map(|index| index as f32)
                .filter(|value| (min..=max).contains(value));
        }
        if matches!(self, Self::AutoMilliseconds { .. }) && text == "auto" {
            return Some(min);
        }
        if matches!(self, Self::Amplitude { .. }) && matches!(text.as_str(), "-inf" | "-∞") {
            return Some(0.0);
        }
        // A decimal comma would otherwise cut the number short.
        let mut text = text.replace(',', ".");
        // A rate divider reads "1/8": typed back, it is 8 and not 1.
        if matches!(self, Self::RateDivider { host_rate: None }) {
            if let Some(divider) = text.strip_prefix("1/") {
                text = divider.trim().to_string();
            }
        }
        let split = text
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
            .unwrap_or(text.len());
        let number = text[..split].parse::<f32>().ok()?;
        let suffix = text[split..].trim();
        if !number.is_finite() {
            return None;
        }
        let value = match self {
            Self::Amplitude { floor_db } => {
                let ceiling_db = foniq_core::level::amplitude_to_db(max);
                return (floor_db..=ceiling_db)
                    .contains(&number)
                    .then(|| foniq_core::level::db_to_amplitude(number).clamp(min, max));
            }
            Self::DecayTime => {
                let range =
                    foniq_dsp::reverb::decay_seconds(min)..=foniq_dsp::reverb::decay_seconds(max);
                return range
                    .contains(&number)
                    .then(|| foniq_dsp::reverb::room_for_decay(number).clamp(min, max));
            }
            Self::PreGain => {
                let ceiling_db =
                    foniq_core::level::amplitude_to_db(foniq_dsp::drive::drive_gain(max));
                return (0.0..=ceiling_db).contains(&number).then(|| {
                    foniq_dsp::drive::amount_for_gain(foniq_core::level::db_to_amplitude(number))
                        .clamp(min, max)
                });
            }
            Self::RateDivider {
                host_rate: Some(rate),
            } => {
                let hertz = if suffix.starts_with('k') {
                    number * 1000.0
                } else {
                    number
                };
                if hertz <= 0.0 {
                    return None;
                }
                (rate as f32 / hertz).round()
            }
            Self::RateDivider { host_rate: None } => number.round(),
            Self::Hertz if suffix.starts_with('k') => number * 1000.0,
            Self::Seconds if suffix.starts_with('s') => number,
            Self::Seconds => number / 1000.0,
            Self::Percent => number / 100.0,
            Self::Milliseconds | Self::AutoMilliseconds { .. } if suffix.starts_with('s') => {
                number * 1000.0
            }
            _ => number,
        };
        (min..=max).contains(&value).then_some(value)
    }
}

/// `value` rounded to a multiple of `unit` (none when `unit` is zero).
fn snap(value: f32, unit: f32) -> f32 {
    if unit > 0.0 {
        (value / unit).round() * unit
    } else {
        value
    }
}

/// "C", a side and a share ("L50", "50 R"), or a signed share ("-25").
fn parse_pan(text: &str) -> Option<f32> {
    if text == "c" {
        return Some(0.0);
    }
    let side = match (text.contains('l'), text.contains('r')) {
        (true, false) => -1.0,
        (false, true) => 1.0,
        (false, false) => 0.0,
        (true, true) => return None,
    };
    let number = text.replace(['l', 'r'], "").replace(',', ".");
    let share = number
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|share| share.is_finite())?;
    Some(if side == 0.0 {
        share / 100.0
    } else if share >= 0.0 {
        side * share / 100.0
    } else {
        return None;
    })
}

/// The format the wheel steps a parameter by: [`param_format`], except for
/// the choices, switches and ratios that read as plain numbers but that the
/// device holds in whole steps.
pub fn wheel_format(
    kind: DevicePresetKind,
    index: usize,
    descriptor: &ParamDescriptor,
    host_rate: Option<u32>,
) -> ParamFormat {
    let format = param_format(kind, index, descriptor, host_rate);
    if matches!(format, ParamFormat::Names(_)) {
        return format;
    }
    match step_of(kind, index, descriptor.name) {
        Some(step) => ParamFormat::Stepped(step),
        None => format,
    }
}

/// The step a parameter moves in, when it only takes whole steps.
fn step_of(kind: DevicePresetKind, index: usize, name: &str) -> Option<f32> {
    use EffectType as E;
    use InstrumentKind as I;
    let whole = match kind {
        DevicePresetKind::Instrument(I::SubtractiveSynth) => {
            foniq_instruments::synth::is_whole(index)
        }
        DevicePresetKind::Instrument(I::WavetableSynth) => {
            foniq_instruments::wavetable::is_whole(index)
        }
        DevicePresetKind::Instrument(I::FmSynth) => {
            if foniq_instruments::fm_params::is_ratio(index) {
                return Some(0.5);
            }
            foniq_instruments::fm::is_whole(index)
        }
        DevicePresetKind::Instrument(I::Sampler) => foniq_instruments::sampler::is_whole(index),
        DevicePresetKind::Instrument(I::HybridSynth) => foniq_instruments::hybrid::is_whole(index),
        DevicePresetKind::Instrument(I::GranularSynth) => {
            foniq_instruments::granular::is_whole(index)
        }
        DevicePresetKind::Instrument(I::Mallets) => {
            index == foniq_instruments::mallets::param::VOICES
        }
        DevicePresetKind::Instrument(I::PluckedString) => {
            index == foniq_instruments::plucked::param::VOICES
        }
        DevicePresetKind::Instrument(I::Grid) => {
            matches!(name, "Pitch" | "Fine" | "LFO Shape")
        }
        DevicePresetKind::Effect(effect) => match effect {
            E::Gain => matches!(name, "L Polarity" | "R Polarity"),
            E::Filter => matches!(name, "Type" | "Slope" | "Mod Source" | "Sync"),
            E::Eq => name == "Audition",
            // Band parameters are named "B3 Type" and so on.
            E::ParametricEq => name.split_once(' ').is_some_and(|(_, field)| {
                matches!(field, "On" | "Type" | "Channel" | "Mode" | "Spectral")
            }),
            E::Limiter => matches!(name, "Quality" | "True Peak"),
            E::DeEsser => name == "Listen",
            E::Drive => matches!(
                name,
                "Character" | "Oversampling" | "Pre Filter" | "Post Filter"
            ),
            E::Saturator => matches!(name, "Auto Gain" | "DC Removal"),
            E::Bitcrush => matches!(name, "Rounding" | "Dither" | "Post LP Enabled"),
            E::Delay => matches!(
                name,
                "Sync"
                    | "Left Division"
                    | "Left Modifier"
                    | "Routing"
                    | "L/R Link"
                    | "Right Division"
                    | "Right Modifier"
                    | "Feedback HP Enabled"
                    | "Feedback LP Enabled"
                    | "Time Change"
            ),
            E::Echo => matches!(name, "Sync" | "Mode" | "Tape Character"),
            E::Reverb => matches!(name, "Pre-delay Sync" | "Freeze"),
            E::Phaser => matches!(name, "Stages" | "FB Polarity" | "LFO Shape" | "Sync"),
            E::AutoPan => matches!(name, "Mode" | "Sync" | "Retrigger"),
            E::Tremolo => name == "Sync",
            E::KeyFinder => matches!(name, "Profile" | "Auto Tune"),
            E::Imager => name == "Solo",
            E::KeyMatch => matches!(name, "Mode" | "Key" | "Scale"),
            E::Distortion => name == "Type",
            _ => false,
        },
        _ => false,
    };
    whole.then_some(1.0)
}

/// The format a built-in effect parameter uses. Devices whose stored value
/// differs from how it reads add their parameter here.
/// `host_rate` is the sample rate the device runs at, for values that read
/// as a share of it.
pub fn param_format(
    kind: DevicePresetKind,
    index: usize,
    descriptor: &ParamDescriptor,
    host_rate: Option<u32>,
) -> ParamFormat {
    match (kind, index) {
        // Choices the picture cards pick by name: a rack, an automation
        // lane and a typed value name them too.
        (DevicePresetKind::Effect(EffectType::Convolution), _) if descriptor.name == "Space" => {
            ParamFormat::Names(&foniq_dsp::convolution::SPACES)
        }
        (DevicePresetKind::Effect(EffectType::Cabinet), _) if descriptor.name == "Cabinet" => {
            ParamFormat::Names(&foniq_dsp::cabinet::MODELS)
        }
        (DevicePresetKind::Effect(EffectType::Imager), _) if descriptor.name == "Solo" => {
            ParamFormat::Names(&foniq_dsp::imager::SOLO_NAMES)
        }
        (DevicePresetKind::Effect(EffectType::Distortion), _) if descriptor.name == "Type" => {
            ParamFormat::Names(&foniq_dsp::distortion::TYPE_NAMES)
        }
        (DevicePresetKind::Effect(EffectType::KeyMatch), index) => match index {
            foniq_dsp::key_match::param::MODE => {
                ParamFormat::Names(&foniq_dsp::key_match::MODE_NAMES)
            }
            foniq_dsp::key_match::param::KEY => {
                ParamFormat::Names(&foniq_dsp::key_finder::NOTE_NAMES)
            }
            foniq_dsp::key_match::param::SCALE => {
                ParamFormat::Names(&foniq_dsp::key_match::SCALE_NAMES)
            }
            _ => ParamFormat::for_descriptor(descriptor),
        },
        (DevicePresetKind::Effect(EffectType::Vocoder), _) if descriptor.name == "Carrier" => {
            ParamFormat::Names(&["Noise", "Saw", "Sidechain"])
        }
        (DevicePresetKind::Instrument(InstrumentKind::Sampler), index) => {
            use foniq_instruments::sampler::param;
            match index {
                param::VOLUME => ParamFormat::Amplitude {
                    floor_db: crate::domains::gain::MIN_GAIN_DB,
                },
                param::TUNE => ParamFormat::Number {
                    decimals: 1,
                    unit: "st",
                },
                param::FINE => ParamFormat::Number {
                    decimals: 0,
                    unit: "ct",
                },
                param::SLICE_MODE => ParamFormat::Names(&crate::domains::sampler::SLICE_NAMES),
                param::SPEED => ParamFormat::Number {
                    decimals: 2,
                    unit: "x",
                },
                param::SLICE_COUNT | param::DENSITY => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                param::VELOCITY_LOW | param::VELOCITY_HIGH => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                param::FILTER_ENV => ParamFormat::Number {
                    decimals: 1,
                    unit: "oct",
                },
                param::PAN => ParamFormat::Pan,
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Instrument(InstrumentKind::Mallets), index) => {
            use foniq_instruments::mallets::{param, BODY_NAMES};
            match index {
                param::TYPE => ParamFormat::Names(&BODY_NAMES),
                param::TUNE => ParamFormat::Number {
                    decimals: 1,
                    unit: "st",
                },
                param::VOICES => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Instrument(InstrumentKind::HybridSynth), index) => {
            use foniq_instruments::hybrid::{envelope_mode, filter, oscillator, param, voice_mode};
            match index {
                param::OSCILLATOR => ParamFormat::Names(&oscillator::NAMES),
                param::FILTER => ParamFormat::Names(&filter::NAMES),
                param::ENV_MODE => ParamFormat::Names(&envelope_mode::NAMES),
                param::VOICE_MODE => ParamFormat::Names(&voice_mode::NAMES),
                param::TUNE => ParamFormat::Number {
                    decimals: 1,
                    unit: "st",
                },
                param::OCTAVE | param::VOICES => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                param::FILTER_ENV => ParamFormat::Number {
                    decimals: 1,
                    unit: "oct",
                },
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Instrument(InstrumentKind::GranularSynth), index) => {
            use foniq_instruments::granular::{filter_type, param, source};
            match index {
                param::SOURCE => ParamFormat::Names(&source::NAMES),
                param::FILTER_TYPE => ParamFormat::Names(&filter_type::NAMES),
                param::SCAN => ParamFormat::Number {
                    decimals: 2,
                    unit: "",
                },
                param::SIZE => ParamFormat::Number {
                    decimals: 0,
                    unit: "ms",
                },
                param::DENSITY => ParamFormat::Number {
                    decimals: 0,
                    unit: "/s",
                },
                param::JITTER => ParamFormat::Number {
                    decimals: 0,
                    unit: "ct",
                },
                param::TUNE => ParamFormat::Number {
                    decimals: 1,
                    unit: "st",
                },
                param::OCTAVE | param::VOICES => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                param::FILTER_ENV => ParamFormat::Number {
                    decimals: 1,
                    unit: "oct",
                },
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Instrument(InstrumentKind::PluckedString), index) => {
            use foniq_instruments::plucked::param;
            match index {
                param::VOICES => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                param::FINE => ParamFormat::Number {
                    decimals: 0,
                    unit: "ct",
                },
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Effect(foniq_core::effect::EffectType::Spyglass), index)
            if index == foniq_dsp::spyglass::param::VIEW =>
        {
            ParamFormat::Names(&foniq_dsp::spyglass::VIEW_NAMES)
        }
        (DevicePresetKind::Effect(foniq_core::effect::EffectType::Maximizer), index) => {
            use foniq_dsp::maximizer::param;
            match index {
                param::RELEASE_MS => ParamFormat::AutoMilliseconds {
                    auto_below: foniq_dsp::limiter::AUTO_RELEASE_BELOW_MS,
                },
                param::CHARACTER => ParamFormat::Names(&crate::domains::limiter::STYLE_NAMES),
                param::TRUE_PEAK | param::GAIN_MATCH => {
                    ParamFormat::Names(&crate::domains::maximizer::SWITCH_NAMES)
                }
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Effect(foniq_core::effect::EffectType::Duck), index) => {
            use crate::domains::duck::{BAND_NAMES, TRIGGER_NAMES};
            use foniq_dsp::duck::{param, CURVE_NAMES, RATE_NAMES};
            match index {
                param::TRIGGER => ParamFormat::Names(&TRIGGER_NAMES),
                param::RATE => ParamFormat::Names(&RATE_NAMES),
                param::CURVE => ParamFormat::Names(&CURVE_NAMES),
                param::BAND => ParamFormat::Names(&BAND_NAMES),
                // A share of the cycle, though it never reaches zero.
                param::LENGTH => ParamFormat::Percent,
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Instrument(InstrumentKind::FmSynth), index) => {
            use crate::domains::fm::{ALGORITHM_NAMES, DEST_NAMES, LFO_SHAPE_NAMES};
            use foniq_instruments::fm::{op, param};
            if index < param::ALGORITHM {
                return match index % op::COUNT {
                    op::RATIO | op::FINE => ParamFormat::Number {
                        decimals: 2,
                        unit: "",
                    },
                    _ => ParamFormat::for_descriptor(descriptor),
                };
            }
            match index {
                param::ALGORITHM => ParamFormat::Names(&ALGORITHM_NAMES),
                param::LFO_SHAPE => ParamFormat::Names(&LFO_SHAPE_NAMES),
                param::LFO_DEST => ParamFormat::Names(&DEST_NAMES),
                param::VOICES => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Instrument(InstrumentKind::WavetableSynth), index) => {
            use crate::domains::wavetable::{
                DEST_NAMES, FILTER_NAMES, LFO_SHAPE_NAMES, TABLE_NAMES,
            };
            use foniq_instruments::wavetable::param;
            use foniq_instruments::wavetable_params::osc;
            let whole = |unit| ParamFormat::Number { decimals: 0, unit };
            if index < param::FILTER_TYPE {
                return match index % osc::COUNT {
                    osc::TABLE => ParamFormat::Names(&TABLE_NAMES),
                    osc::DETUNE => whole("ct"),
                    osc::UNISON => whole(""),
                    osc::OCTAVE => whole("oct"),
                    _ => ParamFormat::for_descriptor(descriptor),
                };
            }
            match index {
                param::FILTER_TYPE => ParamFormat::Names(&FILTER_NAMES),
                param::LFO_SHAPE => ParamFormat::Names(&LFO_SHAPE_NAMES),
                param::LFO_DEST | param::ENV2_DEST => ParamFormat::Names(&DEST_NAMES),
                param::ENV2_AMOUNT => ParamFormat::Percent,
                param::VOICES => whole(""),
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Instrument(InstrumentKind::SubtractiveSynth), index) => {
            use foniq_instruments::synth::param;
            match index {
                param::VOLUME | param::LEVEL_2 | param::SUB | param::NOISE => {
                    ParamFormat::Amplitude {
                        floor_db: crate::domains::gain::MIN_GAIN_DB,
                    }
                }
                param::OCTAVE | param::OCTAVE_2 => ParamFormat::Number {
                    decimals: 0,
                    unit: "oct",
                },
                param::DETUNE | param::DETUNE_2 => ParamFormat::Number {
                    decimals: 1,
                    unit: "st",
                },
                param::FILTER_ENV => ParamFormat::Number {
                    decimals: 1,
                    unit: "oct",
                },
                param::VOICES => ParamFormat::Number {
                    decimals: 0,
                    unit: "",
                },
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Effect(EffectType::Saturator), index) => {
            use crate::domains::saturator::*;
            use foniq_dsp::saturator::param;
            match index {
                param::BIAS | param::ASYMMETRY => ParamFormat::Percent,
                param::SHAPE => ParamFormat::Names(&SHAPE_NAMES),
                param::PRE_FILTER => ParamFormat::Names(&PRE_FILTER_NAMES),
                param::POST_FILTER => ParamFormat::Names(&POST_FILTER_NAMES),
                param::QUALITY => ParamFormat::Names(&QUALITY_NAMES),
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Effect(EffectType::Limiter), index) => {
            use foniq_dsp::limiter::{param, AUTO_RELEASE_BELOW_MS};
            match index {
                param::RELEASE_MS => ParamFormat::AutoMilliseconds {
                    auto_below: AUTO_RELEASE_BELOW_MS,
                },
                param::STYLE => ParamFormat::Names(&crate::domains::limiter::STYLE_NAMES),
                _ => ParamFormat::for_descriptor(descriptor),
            }
        }
        (DevicePresetKind::Effect(EffectType::Echo), foniq_dsp::echo::param::GRID) => {
            ParamFormat::Names(&crate::domains::echo::GRID_NAMES)
        }
        (DevicePresetKind::Effect(EffectType::Gain), foniq_dsp::gain::param::GAIN) => {
            ParamFormat::Amplitude {
                floor_db: crate::domains::gain::MIN_GAIN_DB,
            }
        }
        (DevicePresetKind::Effect(EffectType::Drive), foniq_dsp::drive::param::AMOUNT) => {
            ParamFormat::PreGain
        }
        (DevicePresetKind::Effect(EffectType::Reverb), foniq_dsp::reverb::param::ROOM_SIZE) => {
            ParamFormat::DecayTime
        }
        (DevicePresetKind::Effect(EffectType::Bitcrush), foniq_dsp::bitcrush::param::SR_REDUCE) => {
            ParamFormat::RateDivider { host_rate }
        }
        (DevicePresetKind::Effect(EffectType::Drive), foniq_dsp::drive::param::OUTPUT) => {
            ParamFormat::Amplitude {
                floor_db: crate::domains::gain::MIN_GAIN_DB,
            }
        }
        _ => ParamFormat::for_descriptor(descriptor),
    }
}

/// The MIDI note a name like "c4", "f#2" or "db-1" means.
fn note_from_name(text: &str) -> Option<f32> {
    let mut chars = text.chars();
    let class = match chars.next()? {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (accidental, octave) = if let Some(octave) = rest.strip_prefix('#') {
        (1, octave)
    } else if let Some(octave) = rest.strip_prefix('b') {
        (-1, octave)
    } else {
        (0, rest)
    };
    let octave: i32 = octave.trim().parse().ok()?;
    Some(((octave + 1) * 12 + class + accidental) as f32)
}

#[derive(Debug, Clone)]
pub enum EntryMsg {
    Begin {
        track_id: TrackId,
        slot: DeviceSlot,
        index: usize,
        text: String,
    },
    Edit(String),
    Submit,
}

/// The one parameter being typed into.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueEntry {
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub index: usize,
    pub text: String,
    pub invalid: bool,
}

impl ValueEntry {
    pub fn is_for(&self, slot: DeviceSlot, index: usize) -> bool {
        self.slot == slot && self.index == index
    }
}

#[derive(Debug, PartialEq)]
pub enum EntryAction {
    None,
    SetParameter {
        track_id: TrackId,
        slot: DeviceSlot,
        index: usize,
        value: f32,
    },
}

/// Applies an entry message. `parse` reads the open entry's text for its
/// parameter; `current` is that parameter's stored value.
pub fn update(
    entry: &mut Option<ValueEntry>,
    message: EntryMsg,
    parse: impl FnOnce(&ValueEntry) -> Option<f32>,
    current: Option<f32>,
) -> EntryAction {
    match message {
        EntryMsg::Begin {
            track_id,
            slot,
            index,
            text,
        } => {
            *entry = Some(ValueEntry {
                track_id,
                slot,
                index,
                text,
                invalid: false,
            });
        }
        EntryMsg::Edit(text) => {
            if let Some(open) = entry {
                open.text = text;
                open.invalid = false;
            }
        }
        EntryMsg::Submit => {
            let Some(open) = entry.as_mut() else {
                return EntryAction::None;
            };
            let Some(value) = parse(open) else {
                open.invalid = true;
                return EntryAction::None;
            };
            let Some(open) = entry.take() else {
                return EntryAction::None;
            };
            if current != Some(value) {
                return EntryAction::SetParameter {
                    track_id: open.track_id,
                    slot: open.slot,
                    index: open.index,
                    value,
                };
            }
        }
    }
    EntryAction::None
}

#[cfg(test)]
#[path = "param_wheel_tests.rs"]
mod wheel_devices_tests;

#[cfg(test)]
#[path = "param_entry_tests.rs"]
mod tests;
