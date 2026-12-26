//! The part of a sample its waveform shows. Ctrl and a left click zooms in at
//! the pointer; held, moving up and down zooms and sideways scrolls.

/// Pointer travel that doubles or halves what is shown.
const DOUBLING_PX: f32 = 40.0;
/// Frames that stay in view at the closest zoom.
const CLOSEST_FRAMES: f32 = 32.0;

/// A stretch of the sample, as shares of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub from: f32,
    pub span: f32,
}

impl View {
    pub const WHOLE: Self = Self {
        from: 0.0,
        span: 1.0,
    };

    /// Where `position` in the sample falls across the plot: 0 at its left,
    /// 1 at its right, outside that when out of view.
    pub fn across(self, position: f32) -> f32 {
        (position - self.from) / self.span
    }

    /// The position in the sample shown `across` the plot.
    pub fn position(self, across: f32) -> f32 {
        self.from + across * self.span
    }

    /// The view `factor` times as close, with `anchor` shown `across` the
    /// plot, as near as the sample's ends allow. `frames` is its length.
    pub fn zoomed(self, factor: f32, anchor: f32, across: f32, frames: usize) -> Self {
        let closest = (CLOSEST_FRAMES / frames.max(1) as f32).min(1.0);
        let span = self.span / factor;
        if !span.is_finite() || !anchor.is_finite() || !across.is_finite() {
            return self;
        }
        let span = span.clamp(closest, 1.0);
        Self {
            from: (anchor - across * span).clamp(0.0, 1.0 - span),
            span,
        }
    }

    /// What a drag asks for: `up` pixels of zoom, with `anchor` kept under
    /// the pointer, now `across` the plot.
    pub fn dragged(self, up: f32, anchor: f32, across: f32, frames: usize) -> Self {
        self.zoomed((up / DOUBLING_PX).exp2(), anchor, across, frames)
    }

    pub fn is_whole(self) -> bool {
        self.span >= 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_point_under_the_pointer_stays_there() {
        let view = View::WHOLE.zoomed(4.0, 0.5, 0.5, 48_000);
        assert_eq!((view.from, view.span), (0.375, 0.25));
        assert_eq!(view.across(0.5), 0.5);
        assert_eq!(view.position(0.5), 0.5);
        let closer = view.dragged(DOUBLING_PX, 0.4, view.across(0.4), 48_000);
        assert!((closer.across(0.4) - view.across(0.4)).abs() < 1e-5);
        assert_eq!(closer.span, 0.125);
    }

    #[test]
    fn a_view_stays_inside_the_sample_at_any_zoom() {
        for factor in [0.0, 1e-30, 0.5, 2.0, 1e30, f32::INFINITY, f32::NAN] {
            for (anchor, across) in [(0.0, 1.0), (1.0, 0.0), (0.3, -50.0), (f32::NAN, 0.5)] {
                for frames in [0, 1, 48_000, usize::MAX] {
                    let view = View::WHOLE.zoomed(factor, anchor, across, frames);
                    assert!(view.span > 0.0 && view.span <= 1.0, "{view:?}");
                    assert!(view.from >= 0.0 && view.from + view.span <= 1.0 + 1e-6);
                }
            }
        }
        assert!(View::WHOLE.zoomed(0.5, 0.5, 0.5, 48_000).is_whole());
    }
}
