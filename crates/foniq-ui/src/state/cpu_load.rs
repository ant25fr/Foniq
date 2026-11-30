//! The load shown on the control bar: an average that changes twice a second,
//! so the figure can be read, where the measure itself moves with every
//! buffer.

use std::time::{Duration, Instant};

/// The time the average takes to follow most of a change.
const SETTLE: Duration = Duration::from_millis(1_000);
/// How often the shown figure may change.
const SHOWN_EVERY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, Default)]
pub struct CpuLoad {
    mean: f32,
    /// When the last measure came, and when the figure last changed.
    measured_at: Option<Instant>,
    shown_at: Option<Instant>,
}

impl CpuLoad {
    /// Takes a measure at `now`; the figure to show from now on, or `None`
    /// to keep the one shown.
    pub fn take(&mut self, measured: f32, now: Instant) -> Option<f32> {
        let measured = if measured.is_finite() {
            measured.max(0.0)
        } else {
            0.0
        };
        self.mean = match self.measured_at {
            Some(then) => {
                let seconds = now.saturating_duration_since(then).as_secs_f32();
                let kept = (-seconds / SETTLE.as_secs_f32()).exp();
                measured + (self.mean - measured) * kept
            }
            None => measured,
        };
        self.measured_at = Some(now);
        let due = self
            .shown_at
            .is_none_or(|then| now.saturating_duration_since(then) >= SHOWN_EVERY);
        due.then(|| {
            self.shown_at = Some(now);
            self.mean
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_figure_starts_at_once_then_changes_twice_a_second() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut load = CpuLoad::default();
        assert_eq!(load.take(40.0, start), Some(40.0));
        for ms in (16..500).step_by(16) {
            assert_eq!(load.take(80.0, at(ms)), None, "{ms}");
        }
        let shown = load.take(80.0, at(500)).unwrap();
        assert!((50.0..65.0).contains(&shown), "{shown}");
    }

    #[test]
    fn a_jittering_measure_shows_a_steady_figure() {
        let start = Instant::now();
        let mut load = CpuLoad::default();
        let mut shown = Vec::new();
        for turn in 0..600u64 {
            let measured = if turn % 2 == 0 { 30.0 } else { 60.0 };
            shown.extend(load.take(measured, start + Duration::from_millis(turn * 16)));
        }
        // After it settles, within a point of the middle.
        for value in &shown[8..] {
            assert!((value - 45.0).abs() < 1.0, "{shown:?}");
        }
        assert!(shown.len() <= 20, "{}", shown.len());
    }

    #[test]
    fn nonsense_measures_count_as_nothing() {
        let mut load = CpuLoad::default();
        assert_eq!(load.take(f32::NAN, Instant::now()), Some(0.0));
    }
}
