use serde::{Deserialize, Serialize};

/// Position in samples (absolute frame count).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct SampleTime(pub u64);

impl SampleTime {}

/// The same instant counted at another sample rate, to the nearest frame.
pub fn frames_at_rate(frames: u64, from_rate: u32, to_rate: u32) -> u64 {
    if from_rate == to_rate || from_rate == 0 {
        return frames;
    }
    let (from, to) = (u128::from(from_rate), u128::from(to_rate));
    // A value past the last frame stops there instead of wrapping to a
    // small one.
    u64::try_from((u128::from(frames) * to + from / 2) / from).unwrap_or(u64::MAX)
}

/// A 4/4 bar, which Perform and Clip editors count in. Arrange follows its
/// [`crate::meter::MeterMap`].
pub const BEATS_PER_BAR: f64 = 4.0;

/// The finest musical resolution recorded and captured MIDI lands on.
pub const TICKS_PER_BEAT: f64 = 960.0;

/// Musical position in beats (quarter notes).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
pub struct MusicalTime(pub f64);

impl MusicalTime {
    pub fn bar(self, beats_per_bar: f64) -> f64 {
        self.0 / beats_per_bar
    }

    /// A length as whole bars plus leftover beats of `signature`, such as
    /// "1 bar 2 beats"; 6/8 reads a bar of six eighths as "1 bar".
    pub fn length_label_in(self, signature: crate::meter::TimeSignature) -> String {
        let unit = signature.beat_length();
        let hundredths = (self.0.max(0.0) / unit * 100.0).round() as u64;
        let per_bar = u64::from(signature.numerator()) * 100;
        let bars = (hundredths / per_bar) as f64;
        let rest = (hundredths % per_bar) as f64 / 100.0;
        let plural = |count: f64, unit: &str| {
            format!("{count} {unit}{}", if count == 1.0 { "" } else { "s" })
        };
        match (bars > 0.0, rest > 0.0) {
            (true, true) => format!("{} {}", plural(bars, "bar"), plural(rest, "beat")),
            (true, false) => plural(bars, "bar"),
            (false, _) => plural(rest, "beat"),
        }
    }

    /// A length as whole bars, beats and sixteenths of `signature`, such as
    /// "4.0.0", as Ableton reads lengths. The last field stays in sixteenth
    /// notes whatever the beat unit.
    pub fn bars_beats_sixteenths_in(self, signature: crate::meter::TimeSignature) -> String {
        let sixteenths = (self.0.max(0.0) * 4.0).round() as u64;
        let per_beat = ((signature.beat_length() * 4.0).round() as u64).max(1);
        let per_bar = per_beat * u64::from(signature.numerator());
        format!(
            "{}.{}.{}",
            sixteenths / per_bar,
            sixteenths % per_bar / per_beat,
            sixteenths % per_beat
        )
    }
}

/// Converts between musical time and sample time at a fixed tempo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TempoMap {
    pub bpm: f64,
    pub sample_rate: u32,
}

impl TempoMap {
    pub fn new(bpm: f64, sample_rate: u32) -> Self {
        Self { bpm, sample_rate }
    }

    /// Seconds per beat at the current tempo.
    pub fn seconds_per_beat(&self) -> f64 {
        60.0 / self.bpm
    }

    /// Samples per beat at the current tempo and sample rate.
    pub fn samples_per_beat(&self) -> f64 {
        self.seconds_per_beat() * self.sample_rate as f64
    }

    /// Convert musical time (beats) to its nearest sample.
    pub fn musical_to_sample(&self, musical: MusicalTime) -> SampleTime {
        let samples = musical.0 * self.samples_per_beat();
        SampleTime(samples.round() as u64)
    }

    /// Convert sample time to musical time (beats).
    pub fn sample_to_musical(&self, sample: SampleTime) -> MusicalTime {
        let beats = sample.0 as f64 / self.samples_per_beat();
        MusicalTime(beats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_at_rate_keeps_the_instant_to_the_nearest_frame() {
        assert_eq!(frames_at_rate(88_200, 44_100, 48_000), 96_000);
        assert_eq!(frames_at_rate(96_000, 48_000, 44_100), 88_200);
        assert_eq!(frames_at_rate(1, 44_100, 48_000), 1);
        assert_eq!(frames_at_rate(u64::MAX / 2, 48_000, 48_000), u64::MAX / 2);
    }

    #[test]
    fn length_labels_hide_float_error_in_the_leftover_beats() {
        let four_four = crate::meter::TimeSignature::FOUR_FOUR;
        let label = |beats| MusicalTime(beats).length_label_in(four_four);
        assert_eq!(label(4.1), "1 bar 0.1 beats");
        assert_eq!(label(12.3), "3 bars 0.3 beats");
        assert_eq!(label(4.0 + 1.0 / 3.0), "1 bar 0.33 beats");
    }

    #[test]
    fn lengths_read_in_the_bars_and_beats_of_their_signature() {
        use crate::meter::TimeSignature;
        let six_eight = TimeSignature::new(6, 8).unwrap();
        let three_four = TimeSignature::new(3, 4).unwrap();
        assert_eq!(MusicalTime(3.0).length_label_in(six_eight), "1 bar");
        assert_eq!(MusicalTime(4.0).length_label_in(six_eight), "1 bar 2 beats");
        assert_eq!(MusicalTime(6.0).length_label_in(three_four), "2 bars");
        assert_eq!(
            MusicalTime(7.0).bars_beats_sixteenths_in(three_four),
            "2.1.0"
        );
        assert_eq!(
            MusicalTime(3.75).bars_beats_sixteenths_in(six_eight),
            "1.1.1"
        );
    }

    #[test]
    fn tempo_map_120bpm() {
        let tm = TempoMap::new(120.0, 44_100);
        assert!((tm.seconds_per_beat() - 0.5).abs() < 1e-10);
        assert!((tm.samples_per_beat() - 22_050.0).abs() < 1e-6);
    }

    #[test]
    fn tempo_map_roundtrip() {
        let tm = TempoMap::new(140.0, 48_000);
        let musical = MusicalTime(4.0);
        let sample = tm.musical_to_sample(musical);
        let back = tm.sample_to_musical(sample);
        let tolerance = 0.5 / tm.samples_per_beat();
        assert!((back.0 - musical.0).abs() < tolerance);
    }

    #[test]
    fn tempo_map_beat_one_at_120bpm() {
        let tm = TempoMap::new(120.0, 44_100);
        // 1 beat at 120 BPM = 0.5 seconds = 22050 samples
        let st = tm.musical_to_sample(MusicalTime(1.0));
        assert_eq!(st.0, 22_050);
    }

    #[test]
    fn a_beat_lands_on_its_nearest_sample() {
        // 20_353.85 samples per beat.
        let tm = TempoMap::new(130.0, 44_100);
        assert_eq!(tm.musical_to_sample(MusicalTime(1.0)).0, 20_354);
    }
    #[test]
    fn frames_at_rate_stops_at_the_last_frame_instead_of_wrapping() {
        assert_eq!(frames_at_rate(u64::MAX, 44_100, 96_000), u64::MAX);
        assert_eq!(frames_at_rate(u64::MAX, 1, 2), u64::MAX);
    }
}
