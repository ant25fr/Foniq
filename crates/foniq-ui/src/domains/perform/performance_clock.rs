//! Perform's beat count: the beats its clock has played, whatever tempo each
//! stretch had. The engine reports samples, which only equal beats at one
//! tempo; a scene or the transport changing it would otherwise move the
//! bar count of everything already played.

/// Stretches kept; older ones are merged away, which costs only the exactness
/// of a position played long ago.
const MAX_SEGMENTS: usize = 512;

/// One tempo stretch: from `samples`, `beats` already played, at `bpm`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Segment {
    samples: u64,
    beats: f64,
    bpm: f64,
}

#[derive(Debug, Clone, Default)]
pub struct PerformanceClock {
    segments: Vec<Segment>,
    last: u64,
}

impl PerformanceClock {
    /// The clock reached `samples` while the tempo was `bpm`.
    pub fn observe(&mut self, samples: u64, bpm: f64, sample_rate: u32) {
        if !bpm.is_finite() || bpm <= 0.0 || sample_rate == 0 {
            return;
        }
        // A smaller position is a new Perform session.
        if samples < self.last || self.segments.is_empty() {
            self.segments.clear();
            self.segments.push(Segment {
                samples: 0,
                beats: 0.0,
                bpm,
            });
        }
        self.last = samples;
        let Some(&tail) = self.segments.last() else {
            return;
        };
        if (tail.bpm - bpm).abs() > 1e-9 && samples >= tail.samples {
            let beats = tail.beats + beats_between(tail.samples, samples, tail.bpm, sample_rate);
            if self.segments.len() >= MAX_SEGMENTS {
                self.segments.remove(1);
            }
            self.segments.push(Segment {
                samples,
                beats,
                bpm,
            });
        }
    }

    /// The beats played by `samples`; at the fixed `bpm` when nothing was
    /// observed.
    pub fn beats_at(&self, samples: u64, bpm: f64, sample_rate: u32) -> f64 {
        let segment = self
            .segments
            .iter()
            .rev()
            .find(|segment| segment.samples <= samples);
        match segment {
            Some(segment) => {
                segment.beats + beats_between(segment.samples, samples, segment.bpm, sample_rate)
            }
            None => beats_between(0, samples, bpm, sample_rate),
        }
    }
}

fn beats_between(from: u64, to: u64, bpm: f64, sample_rate: u32) -> f64 {
    if sample_rate == 0 {
        return 0.0;
    }
    to.saturating_sub(from) as f64 / f64::from(sample_rate) * bpm / 60.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    #[test]
    fn at_one_tempo_it_is_samples_over_the_beat() {
        let mut clock = PerformanceClock::default();
        clock.observe(96_000, 120.0, RATE);
        assert!((clock.beats_at(96_000, 120.0, RATE) - 4.0).abs() < 1e-9);
        assert!((PerformanceClock::default().beats_at(96_000, 120.0, RATE) - 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_tempo_change_leaves_the_beats_already_played_alone() {
        let mut clock = PerformanceClock::default();
        clock.observe(48_000, 120.0, RATE);
        clock.observe(96_000, 120.0, RATE);
        // Two seconds at 120 are four beats; then 60 bpm for one second.
        clock.observe(96_001, 60.0, RATE);
        clock.observe(144_000, 60.0, RATE);
        assert!((clock.beats_at(96_000, 60.0, RATE) - 4.0).abs() < 1e-3);
        assert!((clock.beats_at(144_000, 60.0, RATE) - 5.0).abs() < 1e-3);
        // Counting everything at the current tempo would say 3 beats.
        assert!(clock.beats_at(144_000, 60.0, RATE) > 4.5);
    }

    #[test]
    fn a_new_session_starts_the_count_again() {
        let mut clock = PerformanceClock::default();
        clock.observe(96_000, 120.0, RATE);
        clock.observe(100, 90.0, RATE);
        assert!((clock.beats_at(48_000, 90.0, RATE) - 1.5).abs() < 1e-9);
    }

    #[test]
    fn nonsense_tempos_and_rates_change_nothing() {
        let mut clock = PerformanceClock::default();
        clock.observe(1_000, f64::NAN, RATE);
        clock.observe(1_000, 0.0, RATE);
        clock.observe(1_000, 120.0, 0);
        assert!(clock.segments.is_empty());
        assert_eq!(clock.beats_at(1_000, 120.0, 0), 0.0);
    }

    #[test]
    fn the_stretches_kept_are_bounded() {
        let mut clock = PerformanceClock::default();
        for step in 0..2_000u64 {
            clock.observe(step * 100, 100.0 + (step % 2) as f64, RATE);
        }
        assert!(clock.segments.len() <= MAX_SEGMENTS);
    }
}
