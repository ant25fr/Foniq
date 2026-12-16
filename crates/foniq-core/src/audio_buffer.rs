/// Decoded audio data shared immutably between threads via Arc.
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    /// Per-channel sample data: channels[ch][sample_idx]
    pub channels: Vec<Vec<f32>>,
    pub sample_rate: u32,
}

impl DecodedAudio {
    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    pub fn num_frames(&self) -> usize {
        self.channels.first().map_or(0, |c| c.len())
    }

    pub fn duration_seconds(&self) -> f64 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.num_frames() as f64 / self.sample_rate as f64
    }

    /// Get a sample, returning 0.0 if out of bounds.
    pub fn sample(&self, channel: usize, frame: usize) -> f32 {
        self.channels
            .get(channel)
            .and_then(|ch| ch.get(frame).copied())
            .unwrap_or(0.0)
    }

    /// Read a fractional frame with linear interpolation and no allocation.
    pub fn sample_linear(&self, channel: usize, frame: f64) -> f32 {
        if !frame.is_finite() || frame < 0.0 {
            return 0.0;
        }
        let floor = frame.floor() as usize;
        let mix = (frame - floor as f64) as f32;
        let start = self.sample(channel, floor);
        if mix <= f32::EPSILON {
            return start;
        }
        let end = self.sample(channel, floor.saturating_add(1));
        start + (end - start) * mix
    }

    /// Read a fractional frame through the four nearest samples (Catmull-Rom
    /// cubic), with no allocation. Far smoother than [`Self::sample_linear`]
    /// when a Clip is played at another speed or pitch: linear interpolation
    /// dulls the highs and folds aliasing back into the audible band. A whole
    /// frame is returned as it is.
    pub fn sample_cubic(&self, channel: usize, frame: f64) -> f32 {
        if !frame.is_finite() || frame < 0.0 {
            return 0.0;
        }
        let floor = frame.floor() as usize;
        let t = (frame - floor as f64) as f32;
        let y1 = self.sample(channel, floor);
        if t <= f32::EPSILON {
            return y1;
        }
        let y2 = self.sample(channel, floor.saturating_add(1));
        // Before the first frame the line through the first two is carried on,
        // so a Clip's start neither swings nor bends a ramp.
        let y0 = if floor == 0 {
            2.0 * y1 - y2
        } else {
            self.sample(channel, floor - 1)
        };
        let y3 = self.sample(channel, floor.saturating_add(2));
        let a = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
        let b = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c = -0.5 * y0 + 0.5 * y2;
        ((a * t + b) * t + c) * t + y1
    }

    /// Read a fractional frame through windowed-sinc interpolation, the
    /// highest quality ([`crate::sinc`]): it keeps the highs that linear and
    /// cubic reading dull. Call [`crate::sinc::prepare`] first, off the audio
    /// thread.
    pub fn sample_sinc(&self, channel: usize, frame: f64) -> f32 {
        match self.channels.get(channel) {
            Some(samples) => crate::sinc::read(samples, frame),
            None => 0.0,
        }
    }

    /// [`Self::sample_sinc`] for a source read `rate` frames at a time: past
    /// normal speed it low-passes so the highs do not fold back as aliasing.
    pub fn sample_sinc_at_rate(&self, channel: usize, frame: f64, rate: f64) -> f32 {
        match self.channels.get(channel) {
            Some(samples) => crate::sinc::read_filtered(samples, frame, rate),
            None => 0.0,
        }
    }

    /// A frame read through a [`crate::sinc::FilterWindow`] worked out once
    /// for all channels.
    pub fn sample_filtered(&self, channel: usize, window: &crate::sinc::FilterWindow) -> f32 {
        match self.channels.get(channel) {
            Some(samples) => window.apply(samples),
            None => 0.0,
        }
    }

    /// Get peak amplitude for a range of frames (for waveform rendering).
    pub fn peak_in_range(&self, channel: usize, start: usize, end: usize) -> (f32, f32) {
        let ch = match self.channels.get(channel) {
            Some(ch) => ch,
            None => return (0.0, 0.0),
        };
        let start = start.min(ch.len());
        let end = end.min(ch.len());
        if start >= end {
            return (0.0, 0.0);
        }
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        for &s in &ch[start..end] {
            if s < min {
                min = s;
            }
            if s > max {
                max = s;
            }
        }
        (min, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_audio_basics() {
        let audio = DecodedAudio {
            channels: vec![vec![0.0, 0.5, -0.5, 1.0], vec![0.0, -0.5, 0.5, -1.0]],
            sample_rate: 44_100,
        };
        assert_eq!(audio.num_channels(), 2);
        assert_eq!(audio.num_frames(), 4);
        assert!((audio.duration_seconds() - 4.0 / 44_100.0).abs() < 1e-10);
    }

    #[test]
    fn a_zero_sample_rate_has_no_duration() {
        let audio = DecodedAudio {
            channels: vec![vec![0.0; 10]],
            sample_rate: 0,
        };
        assert_eq!(audio.duration_seconds(), 0.0);
    }

    #[test]
    fn decoded_audio_sample_out_of_bounds() {
        let audio = DecodedAudio {
            channels: vec![vec![1.0]],
            sample_rate: 44_100,
        };
        assert_eq!(audio.sample(0, 0), 1.0);
        assert_eq!(audio.sample(0, 999), 0.0);
        assert_eq!(audio.sample(5, 0), 0.0);
    }

    #[test]
    fn decoded_audio_linearly_interpolates_fractional_frames() {
        let audio = DecodedAudio {
            channels: vec![vec![0.0, 1.0, 0.0]],
            sample_rate: 44_100,
        };
        assert_eq!(audio.sample_linear(0, 0.5), 0.5);
        assert_eq!(audio.sample_linear(0, 1.25), 0.75);
        assert_eq!(audio.sample_linear(0, -1.0), 0.0);
    }

    #[test]
    fn cubic_reading_keeps_whole_frames_and_follows_a_curve_better_than_linear() {
        let sine: Vec<f32> = (0..64)
            .map(|n| (n as f32 * 0.4).sin())
            .collect();
        let audio = DecodedAudio {
            channels: vec![sine],
            sample_rate: 48_000,
        };
        assert_eq!(audio.sample_cubic(0, 10.0), audio.sample(0, 10));
        assert_eq!(audio.sample_cubic(0, -1.0), 0.0);
        assert_eq!(audio.sample_cubic(0, f64::NAN), 0.0);
        let (mut linear, mut cubic) = (0.0_f32, 0.0_f32);
        for step in 0..400 {
            let frame = 5.0 + f64::from(step) * 0.1234;
            let truth = (frame as f32 * 0.4).sin();
            linear = linear.max((audio.sample_linear(0, frame) - truth).abs());
            cubic = cubic.max((audio.sample_cubic(0, frame) - truth).abs());
        }
        assert!(cubic < linear / 10.0, "cubic {cubic} linear {linear}");
    }

    #[test]
    fn cubic_reading_carries_the_first_slope_on_and_ends_in_silence() {
        let audio = DecodedAudio {
            channels: vec![vec![1.0, 1.0, 1.0]],
            sample_rate: 48_000,
        };
        assert_eq!(audio.sample_cubic(0, 0.5), 1.0);
        assert!(audio.sample_cubic(0, 100.5).abs() < 1e-6);
    }

    #[test]
    fn decoded_audio_peak_range() {
        let audio = DecodedAudio {
            channels: vec![vec![0.0, 0.5, -0.8, 0.3, -0.1]],
            sample_rate: 44_100,
        };
        let (min, max) = audio.peak_in_range(0, 1, 4);
        assert!((min - (-0.8)).abs() < 1e-10);
        assert!((max - 0.5).abs() < 1e-10);
    }

    #[test]
    fn decoded_audio_peak_empty_range() {
        let audio = DecodedAudio {
            channels: vec![vec![1.0, 2.0]],
            sample_rate: 44_100,
        };
        assert_eq!(audio.peak_in_range(0, 5, 10), (0.0, 0.0));
        assert_eq!(audio.peak_in_range(3, 0, 1), (0.0, 0.0));
    }
}
