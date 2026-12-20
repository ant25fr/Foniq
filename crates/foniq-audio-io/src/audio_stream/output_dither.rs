//! Last stage of the output: a device that takes whole numbers (16 or 24 bits)
//! gets the mix rounded to them. Rounding alone leaves distortion that follows
//! the music and is heard in quiet passages and fades; a little triangular
//! noise one step wide turns it into a steady, much less audible hiss.

use cpal::SampleFormat;

/// How many bits of a device format are heard as steps, or `None` where the
/// steps are too fine to matter (floats, 32 bits and more).
pub(super) fn dither_bits(format: SampleFormat) -> Option<u32> {
    match format {
        SampleFormat::I8 | SampleFormat::U8 => Some(8),
        SampleFormat::I16 | SampleFormat::U16 => Some(16),
        SampleFormat::I24 => Some(24),
        _ => None,
    }
}

/// Triangular dither for one output, with no allocation.
#[derive(Debug, Clone)]
pub(super) struct OutputDither {
    state: u64,
    /// One step of the device format, in the mix's own scale (full scale 1).
    step: f32,
}

impl OutputDither {
    pub(super) fn new(bits: u32) -> Self {
        Self {
            state: 0x5176_7AF1_D1B7_3C25,
            step: 1.0 / (1u64 << (bits.clamp(2, 31) - 1)) as f32,
        }
    }

    /// Uniform in 0..1.
    fn draw(&mut self) -> f32 {
        // SplitMix64: cheap, and good enough for noise nobody listens to.
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = (self.state ^ (self.state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) >> 40) as f32 / (1u32 << 24) as f32
    }

    /// Keeps the block inside full scale and adds the noise. Exact silence
    /// stays silent, so an idle output does not hiss.
    pub(super) fn apply(&mut self, block: &mut [f32]) {
        for sample in block {
            if *sample == 0.0 {
                continue;
            }
            let noise = (self.draw() - self.draw()) * self.step;
            *sample = (*sample + noise).clamp(-1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_formats_with_audible_steps_are_dithered() {
        assert_eq!(dither_bits(SampleFormat::I16), Some(16));
        assert_eq!(dither_bits(SampleFormat::I24), Some(24));
        assert_eq!(dither_bits(SampleFormat::F32), None);
        assert_eq!(dither_bits(SampleFormat::I32), None);
    }

    #[test]
    fn silence_stays_silent_and_noise_is_at_most_one_step() {
        let mut dither = OutputDither::new(16);
        let mut silence = [0.0_f32; 256];
        dither.apply(&mut silence);
        assert!(silence.iter().all(|&sample| sample == 0.0));
        let mut tone = [0.25_f32; 4096];
        dither.apply(&mut tone);
        let step = 1.0 / 32_768.0;
        assert!(tone
            .iter()
            .all(|&sample| (sample - 0.25).abs() <= step * 1.001));
        let mean = tone.iter().map(|&sample| sample - 0.25).sum::<f32>() / tone.len() as f32;
        assert!(mean.abs() < step * 0.1, "the noise has a bias: {mean}");
        assert!(tone.iter().any(|&sample| sample != 0.25));
    }

    #[test]
    fn the_output_never_leaves_full_scale() {
        let mut dither = OutputDither::new(16);
        let mut loud = [3.0, -3.0, 1.0, -1.0, f32::MAX, f32::MIN];
        dither.apply(&mut loud);
        assert!(loud.iter().all(|sample| (-1.0..=1.0).contains(sample)));
    }
}
