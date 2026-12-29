//! Tremolo: the level rising and falling with an LFO, as Cubase's Tremolo
//! does, from a sine to a near square by Shape, the right channel's cycle
//! offset by Spread for a stereo movement.

use crate::glide::Glide;
use foniq_core::effect::{EffectType, ParamDescriptor};

use foniq_core::audio_context::DeviceAudioContext;

use crate::effect::AudioEffect;
use crate::quiet::Quiet;

pub mod param {
    pub const RATE: usize = 0;
    pub const DEPTH: usize = 1;
    pub const SHAPE: usize = 2;
    pub const SPREAD: usize = 3;
    pub const OUTPUT: usize = 4;
    /// 0 runs free at Rate; 1 to 7 lock one cycle to a note length of the
    /// song, a choice among [`super::SYNC_BEATS`].
    pub const SYNC: usize = 5;
    pub const COUNT: usize = 6;
}

pub static TREMOLO_PARAMS: &[ParamDescriptor] = &[
    ParamDescriptor {
        name: "Rate",
        min: 0.1,
        max: 20.0,
        default: 4.0,
        unit: "Hz",
    },
    ParamDescriptor {
        name: "Depth",
        min: 0.0,
        max: 1.0,
        default: 0.5,
        unit: "",
    },
    ParamDescriptor {
        name: "Shape",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
    },
    ParamDescriptor {
        name: "Spread",
        min: 0.0,
        max: 180.0,
        default: 0.0,
        unit: "deg",
    },
    ParamDescriptor {
        name: "Output",
        min: -24.0,
        max: 12.0,
        default: 0.0,
        unit: "dB",
    },
    ParamDescriptor {
        name: "Sync",
        min: 0.0,
        max: SYNC_BEATS.len() as f32,
        default: 0.0,
        unit: "",
    },
];

/// The beats one cycle lasts for each Sync choice after Free: 2 bars down to
/// a 16th note, as the Auto-Pan's.
pub const SYNC_BEATS: [f64; 7] = crate::auto_pan::SYNC_BEATS;

/// Cycles a second, free or locked to `bpm`.
pub fn rate_hz(params: &[f32], bpm: f64) -> f64 {
    let sync = params
        .get(param::SYNC)
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .round()
        .clamp(0.0, SYNC_BEATS.len() as f32) as usize;
    if sync == 0 {
        let free = params
            .get(param::RATE)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(TREMOLO_PARAMS[param::RATE].default);
        f64::from(free)
    } else {
        bpm.clamp(1.0, 1_000.0) / 60.0 / SYNC_BEATS[sync - 1]
    }
}

/// The level at `phase` (in cycles) for a Depth and a Shape: one at the
/// cycle's start, `1 - depth` half way.
pub fn level(depth: f32, shape: f32, phase: f64) -> f32 {
    let wave = (std::f64::consts::TAU * phase).cos() as f32;
    let hardness = 1.0 + 12.0 * shape.clamp(0.0, 1.0);
    let wave = (hardness * wave).tanh() / hardness.tanh();
    1.0 - depth.clamp(0.0, 1.0) * (0.5 - 0.5 * wave)
}

/// The levels of the left and right channels `seconds` into the cycle, as
/// the device plays them: for its plot.
pub fn levels_at(params: &[f32], bpm: f64, seconds: f32) -> [f32; 2] {
    let value = |index: usize| {
        params
            .get(index)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(TREMOLO_PARAMS[index].default)
    };
    let phase = rate_hz(params, bpm) * f64::from(seconds);
    let offset = f64::from(value(param::SPREAD) / 360.0);
    let (depth, shape) = (value(param::DEPTH), value(param::SHAPE));
    [
        level(depth, shape, phase),
        level(depth, shape, phase + offset),
    ]
}

pub struct TremoloEffect {
    params: [f32; param::COUNT],
    rate: f32,
    phase: f64,
    /// Depth as heard, eased so a turn of the knob does not click.
    depth: f32,
    /// Output gain as it glides to its knob.
    output: Glide<1>,
    bpm: f64,
    quiet: Quiet,
}

impl TremoloEffect {
    pub fn new(sample_rate: f32) -> Self {
        let rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        Self {
            params: std::array::from_fn(|index| TREMOLO_PARAMS[index].default),
            rate,
            phase: 0.0,
            depth: TREMOLO_PARAMS[param::DEPTH].default,
            output: Glide::new(rate),
            bpm: foniq_core::constants::DEFAULT_BPM,
            quiet: Quiet::default(),
        }
    }
}

impl AudioEffect for TremoloEffect {
    fn supports_level_meter(&self) -> bool {
        true
    }

    fn set_audio_context(&mut self, context: DeviceAudioContext) {
        if context.bpm.is_finite() && context.bpm > 0.0 {
            self.bpm = context.bpm;
        }
        // Locked to the song, the cycle is wherever the song position puts
        // it, through loops and jumps alike.
        let sync = self.params[param::SYNC].round() as usize;
        if context.playing && sync > 0 && context.sample_rate > 0 {
            let cycles = context.beats() / SYNC_BEATS[sync.min(SYNC_BEATS.len()) - 1];
            if cycles.is_finite() {
                self.phase = cycles.rem_euclid(1.0);
            }
        }
    }

    fn effect_type(&self) -> EffectType {
        EffectType::Tremolo
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        TREMOLO_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = TREMOLO_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = value.clamp(descriptor.min, descriptor.max);
        self.params[index] = if index == param::SYNC {
            value.round()
        } else {
            value
        };
        self.quiet.wake();
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn settle(&mut self) {
        self.depth = self.params[param::DEPTH];
        self.output.reset();
    }

    fn process(&mut self, buffer: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        let step = rate_hz(&self.params, self.bpm) / f64::from(self.rate);
        let heard_nothing = Quiet::silence(buffer);
        if self.quiet.rests(heard_nothing, 0.05, self.rate) {
            // The LFO runs on while the level has nothing to shape.
            let frames = (buffer.len() / channels) as f64;
            self.phase = (self.phase + step * frames).fract();
            self.output.reset();
            return;
        }
        let offset = f64::from(self.params[param::SPREAD] / 360.0);
        let shape = self.params[param::SHAPE];
        let output = 10f32.powf(self.params[param::OUTPUT] / 20.0);
        let target = self.params[param::DEPTH];
        let ease = 1.0 - (-1.0 / (0.01 * self.rate)).exp();
        for frame in buffer.chunks_exact_mut(channels) {
            self.depth += (target - self.depth) * ease;
            let [output] = self.output.frame([output]);
            let left = level(self.depth, shape, self.phase) * output;
            let right = level(self.depth, shape, self.phase + offset) * output;
            for (channel, sample) in frame.iter_mut().enumerate() {
                let gain = if channel % 2 == 0 { left } else { right };
                let value = *sample * gain;
                *sample = if value.is_finite() { value } else { 0.0 };
            }
            self.phase = (self.phase + step).fract();
        }
        self.quiet.note(heard_nothing, buffer, channels);
    }

    fn reset(&mut self) {
        self.phase = 0.0;
        self.depth = self.params[param::DEPTH];
        self.output.reset();
        self.quiet.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_dips_by_depth_half_way_through_the_cycle() {
        assert!((level(0.6, 0.0, 0.0) - 1.0).abs() < 1e-6);
        assert!((level(0.6, 0.0, 0.5) - 0.4).abs() < 1e-6);
        // A harder shape stays longer at either end.
        assert!(level(1.0, 1.0, 0.2) > level(1.0, 0.0, 0.2));
    }

    #[test]
    fn the_device_follows_its_plot_and_spreads_the_right_channel() {
        let mut tremolo = TremoloEffect::new(8_000.0);
        tremolo.set_param(param::RATE, 2.0);
        tremolo.set_param(param::SPREAD, 180.0);
        tremolo.reset();
        let mut buffer = vec![1.0f32; 2 * 8_000];
        tremolo.process(&mut buffer, 2);
        let params = tremolo.params;
        for frame in (0..8_000).step_by(250) {
            let [left, right] = levels_at(&params, 120.0, frame as f32 / 8_000.0);
            assert!((buffer[2 * frame] - left).abs() < 1e-3, "{frame}");
            assert!((buffer[2 * frame + 1] - right).abs() < 1e-3, "{frame}");
        }
        // Opposite phases: one channel high while the other dips.
        assert!((buffer[2 * 2_000] - 0.5).abs() < 1e-3);
        assert!((buffer[2 * 2_000 + 1] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn synced_it_runs_at_the_songs_note_length_and_follows_its_position() {
        let mut params = [0.0f32; param::COUNT];
        params[param::SYNC] = 4.0; // a beat
        assert!((rate_hz(&params, 120.0) - 2.0).abs() < 1e-9);
        params[param::SYNC] = 1.0; // the longest, two bars
        assert!((rate_hz(&params, 120.0) - 0.25).abs() < 1e-9);
        params[param::SYNC] = 0.0;
        params[param::RATE] = 5.0;
        assert_eq!(rate_hz(&params, 120.0), 5.0);
        // A hostile tempo or Sync stays finite.
        params[param::SYNC] = f32::NAN;
        assert!(rate_hz(&params, f64::NAN).is_finite());
        params[param::SYNC] = 99.0;
        assert!(rate_hz(&params, 1.0e12).is_finite());

        let mut tremolo = TremoloEffect::new(8_000.0);
        tremolo.set_param(param::SYNC, 4.0);
        tremolo.set_audio_context(DeviceAudioContext {
            musical_sample: 0,
            continuous_sample: 0,
            sample_rate: 8_000,
            bpm: 120.0,
            playing: true,
        });
        let mut buffer = vec![1.0f32; 2 * 4_000];
        tremolo.process(&mut buffer, 2);
        // One beat is half a second, 4000 samples: the level dips by Depth
        // half way through it.
        assert!((buffer[0] - 1.0).abs() < 1e-3);
        assert!((buffer[2 * 2_000] - 0.5).abs() < 1e-3, "{}", buffer[4_000]);
        // A jump of the song position moves the cycle with it.
        tremolo.set_audio_context(DeviceAudioContext {
            musical_sample: 2_000,
            continuous_sample: 0,
            sample_rate: 8_000,
            bpm: 120.0,
            playing: true,
        });
        let mut after = vec![1.0f32; 2];
        tremolo.process(&mut after, 2);
        assert!((after[0] - 0.5).abs() < 1e-3, "{}", after[0]);
    }

    #[test]
    fn resting_keeps_the_lfo_in_time_at_any_block_size() {
        let run = |block: usize| {
            let mut tremolo = TremoloEffect::new(8_000.0);
            tremolo.set_param(param::DEPTH, 1.0);
            tremolo.settle();
            let mut buffer = vec![0.0f32; 2 * 16_000];
            buffer[2 * 12_000..].fill(1.0);
            for part in buffer.chunks_mut(2 * block) {
                tremolo.process(part, 2);
            }
            buffer[2 * 12_000..].to_vec()
        };
        for (a, b) in run(1).iter().zip(run(4_000)) {
            assert!((a - b).abs() < 1e-3, "{a} {b}");
        }
    }
}
