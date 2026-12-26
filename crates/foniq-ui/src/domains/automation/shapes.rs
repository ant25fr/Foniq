//! The patterns the automation pencil draws, as in the line tool of Cubase:
//! a freehand stroke, a straight line, or a sine or square wave whose period
//! is the grid step.

/// What a drag with the pencil draws.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DrawShape {
    #[default]
    Free,
    Line,
    Sine,
    Square,
}

impl DrawShape {
    pub const ALL: [Self; 4] = [Self::Free, Self::Line, Self::Sine, Self::Square];
}

impl std::fmt::Display for DrawShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::i18n::tr(match self {
            Self::Free => "draw-shape-free",
            Self::Line => "draw-shape-line",
            Self::Sine => "draw-shape-sine",
            Self::Square => "draw-shape-square",
        }))
    }
}

/// A drag never writes more waves than this: a longer one gets longer waves.
const MAX_CYCLES: f64 = 256.0;
const SINE_STEPS: f64 = 16.0;
/// How long before the next half wave a square one holds its level.
const EDGE_BEATS: f64 = 1.0 / 1024.0;

/// The points of a shape dragged from `from` to `to`, each a beat and a
/// value, in beat order. A wave swings between the value the drag started at
/// and the one it ended at. Empty for `Free`, which is the stroke itself,
/// and for a drag with no length.
pub fn shape_points(
    shape: DrawShape,
    from: (f64, f32),
    to: (f64, f32),
    period: f64,
) -> Vec<(f64, f32)> {
    let (start, end) = (from.0.min(to.0), from.0.max(to.0));
    let length = end - start;
    if !(length > 1e-6 && length.is_finite() && period > 0.0) {
        return Vec::new();
    }
    let period = period.max(length / MAX_CYCLES);
    let (first, second) = (from.1, to.1);
    match shape {
        DrawShape::Free => Vec::new(),
        DrawShape::Line if from.0 <= to.0 => vec![from, to],
        DrawShape::Line => vec![to, from],
        DrawShape::Sine => {
            let steps = (length / period * SINE_STEPS).ceil().max(1.0) as usize;
            let mid = (first + second) / 2.0;
            let swing = (second - first) / 2.0;
            (0..=steps)
                .map(|step| {
                    let at = (step as f64 * period / SINE_STEPS).min(length);
                    let turn = (at / period * std::f64::consts::TAU).cos() as f32;
                    (start + at, mid - swing * turn)
                })
                .collect()
        }
        DrawShape::Square => {
            let half = period / 2.0;
            let halves = (length / half - 1e-9).ceil().max(1.0) as usize;
            (0..halves)
                .flat_map(|index| {
                    let level = if index % 2 == 0 { first } else { second };
                    let left = start + index as f64 * half;
                    let right = (left + half - EDGE_BEATS).min(end);
                    [(left, level), (right.max(left), level)]
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_runs_in_beat_order_whichever_way_it_is_dragged() {
        let line = shape_points(DrawShape::Line, (4.0, 0.8), (1.0, 0.2), 1.0);
        assert_eq!(line, vec![(1.0, 0.2), (4.0, 0.8)]);
    }

    #[test]
    fn a_sine_swings_between_both_values_once_a_grid_step() {
        let wave = shape_points(DrawShape::Sine, (0.0, 0.2), (2.0, 0.8), 1.0);
        assert_eq!(wave.len(), 33);
        assert!((wave[0].1 - 0.2).abs() < 1e-6);
        assert!((wave[8].1 - 0.8).abs() < 1e-6);
        assert!((wave[16].1 - 0.2).abs() < 1e-6);
        assert!(wave.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn a_square_holds_each_level_for_half_a_step() {
        let wave = shape_points(DrawShape::Square, (0.0, 0.0), (1.0, 1.0), 1.0);
        let levels: Vec<f32> = wave.iter().map(|point| point.1).collect();
        assert_eq!(levels, vec![0.0, 0.0, 1.0, 1.0]);
        assert!(wave[1].0 < wave[2].0);
    }

    #[test]
    fn a_long_drag_on_a_fine_grid_stays_bounded() {
        let wave = shape_points(DrawShape::Sine, (0.0, 0.0), (100_000.0, 1.0), 0.001);
        assert!(wave.len() <= (MAX_CYCLES * SINE_STEPS) as usize + 2);
        assert!(shape_points(DrawShape::Line, (1.0, 0.0), (1.0, 1.0), 1.0).is_empty());
        assert!(shape_points(DrawShape::Line, (0.0, 0.0), (f64::NAN, 1.0), 1.0).is_empty());
    }
}
