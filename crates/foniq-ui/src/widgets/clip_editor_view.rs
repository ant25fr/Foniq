//! The stretch of time a clip editor shows, framed on its opening span
//! until the producer zooms, scrolls or frames the loop.

use iced::mouse::ScrollDelta;
use iced::Point;

use crate::timeline_geometry::{
    wheel_delta_pixels, zoom_factor_from_pixels, TimelineGeometry, TimelineViewport,
    FRAME_MARGIN_PIXELS,
};

/// What the producer last asked one clip editor to show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StoredClipView {
    /// A zoom and scroll of their own.
    Viewport(TimelineViewport),
    /// The loop, framed at whatever width the editor has (Ableton's Z).
    Loop,
}

/// One clip editor's horizontal view, resolved against the editor's width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ClipEditorView {
    stored: Option<StoredClipView>,
    opening: (f64, f64),
    loop_span: (f64, f64),
    content_beats: f64,
}

/// What a wheel turn over a clip editor asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WheelIntent {
    Zoom(f32),
    /// Pixels to scroll later in time (negative scrolls earlier).
    ScrollTime(f32),
    /// A plain vertical turn, which each editor reads its own way.
    Plain(f32),
}

/// The Arrange timeline's wheel, so one gesture zooms everywhere: Shift
/// zooms and a sideways swipe scrolls in time.
pub(crate) fn wheel_intent(delta: ScrollDelta, shift: bool) -> WheelIntent {
    let (dx, dy) = wheel_delta_pixels(delta);
    if dx.abs() > dy.abs() {
        WheelIntent::ScrollTime(-dx)
    } else if shift && dy != 0.0 {
        WheelIntent::Zoom(zoom_factor_from_pixels(dy))
    } else {
        WheelIntent::Plain(dy)
    }
}

impl ClipEditorView {
    /// `stored` is the producer's view of this clip, if any; until then the
    /// editor frames `opening`, and [`StoredClipView::Loop`] frames
    /// `loop_span`. Scrolling reaches the later of `content_beats` and
    /// either span.
    pub(crate) fn new(
        stored: Option<StoredClipView>,
        opening: (f64, f64),
        loop_span: (f64, f64),
        content_beats: f64,
    ) -> Self {
        Self {
            stored,
            opening,
            loop_span,
            content_beats: content_beats.max(opening.1).max(loop_span.1),
        }
    }

    /// Opens on `loop_span` while the clip loops, otherwise on the clip
    /// from its start, and frames the same span for the loop.
    pub(crate) fn framing(
        stored: Option<StoredClipView>,
        loop_span: Option<(f64, f64)>,
        clip_beats: f64,
        content_beats: f64,
    ) -> Self {
        let shown = loop_span
            .filter(|(start, end)| end > start)
            .unwrap_or((0.0, clip_beats));
        Self::new(stored, shown, shown, content_beats)
    }

    /// `width` is the time area's width, excluding any fixed header.
    pub(crate) fn viewport(self, width: f32) -> TimelineViewport {
        let framed = |(start, end): (f64, f64)| {
            let mut viewport = TimelineViewport::default();
            viewport.frame(start, end, width);
            viewport
        };
        match self.stored {
            Some(StoredClipView::Viewport(viewport)) => viewport,
            Some(StoredClipView::Loop) => framed(self.loop_span),
            None => framed(self.opening),
        }
    }

    /// The framing to store when a marker drag begins: the frame follows
    /// the loop, so dragging the loop would otherwise move the editor
    /// under the pointer.
    pub(crate) fn pin(self, width: f32) -> Option<TimelineViewport> {
        (!matches!(self.stored, Some(StoredClipView::Viewport(_)))).then(|| self.viewport(width))
    }

    pub(crate) fn geometry(self, width: f32, origin_x: f32) -> TimelineGeometry {
        self.viewport(width).geometry().with_origin(origin_x)
    }

    /// `anchor_x` is measured from the start of the time area.
    pub(crate) fn zoomed(self, factor: f32, anchor_x: f32, width: f32) -> TimelineViewport {
        let mut viewport = self.viewport(width);
        viewport.zoom_around(factor, anchor_x, self.scroll_extent(viewport), width);
        viewport
    }

    pub(crate) fn scrolled(self, pixels: f32, width: f32) -> TimelineViewport {
        let mut viewport = self.viewport(width);
        let delta = viewport.geometry().beats_for_width(pixels);
        viewport.scroll_by(delta, self.scroll_extent(viewport), width);
        viewport
    }

    /// The scrollbar of this view across `width`: where its thumb sits as
    /// fractions of the bar, or `None` while everything that can be reached
    /// is already in view.
    pub(crate) fn scrollbar(self, width: f32) -> Option<ScrollThumb> {
        let viewport = self.viewport(width);
        let visible = viewport.geometry().beats_for_width(width);
        let reach = viewport.max_scroll(self.scroll_extent(viewport), width);
        let length = reach + visible;
        // Written so that a number that is not one shows no bar.
        let scrolls = reach > 1e-6 && length > 0.0 && length.is_finite();
        scrolls.then(|| ScrollThumb {
            start: (viewport.scroll_offset_beats / length).clamp(0.0, 1.0) as f32,
            end: ((viewport.scroll_offset_beats + visible) / length).clamp(0.0, 1.0) as f32,
            length_beats: length,
        })
    }

    /// The view after the thumb of a bar `width` wide moved `pixels` from
    /// the view `from` it was grabbed at.
    pub(crate) fn scrolled_by_thumb(
        self,
        from: TimelineViewport,
        pixels: f32,
        width: f32,
    ) -> TimelineViewport {
        let visible = from.geometry().beats_for_width(width);
        let reach = from.max_scroll(self.scroll_extent(from), width);
        let mut viewport = from;
        let delta = f64::from(pixels) / f64::from(width.max(1.0)) * (reach + visible);
        viewport.scroll_by(delta, self.scroll_extent(from), width);
        viewport
    }

    /// The framing margin stays reachable past the content end, so the
    /// first scroll from a loop framed at the end does not jump.
    fn scroll_extent(self, viewport: TimelineViewport) -> f64 {
        self.content_beats + viewport.geometry().beats_for_width(FRAME_MARGIN_PIXELS)
    }
}

/// Where the thumb of a clip editor's scrollbar sits: the part of the bar,
/// as fractions of its width, that the view covers of what can be reached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScrollThumb {
    pub start: f32,
    pub end: f32,
    /// What the whole bar stands for, in beats.
    pub length_beats: f64,
}

/// A drag along a clip editor's ruler, zooming and panning as the Arrange
/// ruler does, held inside the editor's content.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RulerZoom {
    view: ClipEditorView,
    start: TimelineViewport,
    grabbed_beat: f64,
    pressed_y: f32,
}

impl RulerZoom {
    /// `at` is measured from the start of the time area.
    pub(crate) fn begin(view: ClipEditorView, at: Point, width: f32) -> Self {
        let start = view.viewport(width);
        Self {
            view,
            start,
            grabbed_beat: start.geometry().x_to_beat(at.x),
            pressed_y: at.y,
        }
    }

    pub(crate) fn drag_to(self, to: Point, width: f32) -> TimelineViewport {
        let mut viewport = self
            .start
            .ruler_dragged(self.grabbed_beat, to.x, to.y - self.pressed_y);
        viewport.clamp(self.view.scroll_extent(viewport), width);
        viewport
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_editor_ruler_drag_zooms_and_pans_as_the_arrange_ruler_does() {
        let view = ClipEditorView::new(None, (0.0, 16.0), (0.0, 16.0), 64.0);
        let width = 600.0;
        let start = view.viewport(width);
        let pressed = Point::new(300.0, 10.0);
        let grabbed_beat = start.geometry().x_to_beat(pressed.x);

        let zoom = RulerZoom::begin(view, pressed, width);
        zoom.drag_to(Point::new(320.0, 40.0), width);
        let reached = zoom.drag_to(Point::new(340.0, 70.0), width);

        assert_eq!(reached, start.ruler_dragged(grabbed_beat, 340.0, 60.0));
    }

    /// A 64-beat clip, 600 pixels wide, zoomed to `zoom` from beat `scroll`.
    fn zoomed_view(zoom: f32, scroll: f64) -> ClipEditorView {
        ClipEditorView::new(
            Some(StoredClipView::Viewport(TimelineViewport::new(
                zoom, scroll,
            ))),
            (0.0, 64.0),
            (0.0, 64.0),
            64.0,
        )
    }

    #[test]
    fn there_is_no_scrollbar_while_everything_is_in_view() {
        let framed = ClipEditorView::new(None, (0.0, 16.0), (0.0, 16.0), 16.0);
        assert_eq!(framed.scrollbar(600.0), None);
    }

    #[test]
    fn a_zoomed_view_has_a_thumb_that_follows_the_scroll() {
        let width = 600.0;
        let start = zoomed_view(4.0, 0.0).scrollbar(width).expect("a bar");
        assert_eq!(start.start, 0.0);
        assert!(start.end > 0.0 && start.end < 0.5, "{start:?}");

        let middle = zoomed_view(4.0, 20.0).scrollbar(width).expect("a bar");
        assert!(middle.start > start.start && middle.end > start.end);
        // The thumb is as wide wherever it sits: the view is as wide.
        assert!(((middle.end - middle.start) - (start.end - start.start)).abs() < 1e-4);

        let last = zoomed_view(4.0, 10_000.0).scrollbar(width).expect("a bar");
        assert!((last.end - 1.0).abs() < 1e-4, "{last:?}");
    }

    #[test]
    fn the_more_it_is_zoomed_the_smaller_the_thumb() {
        let wide = zoomed_view(2.0, 0.0).scrollbar(600.0).expect("a bar");
        let narrow = zoomed_view(8.0, 0.0).scrollbar(600.0).expect("a bar");
        assert!(narrow.end < wide.end);
    }

    #[test]
    fn dragging_the_thumb_scrolls_in_proportion_and_stays_inside_the_content() {
        let width = 600.0;
        let view = zoomed_view(4.0, 8.0);
        let from = view.viewport(width);
        let thumb = view.scrollbar(width).expect("a bar");

        let moved = view.scrolled_by_thumb(from, 60.0, width);
        let beats = moved.scroll_offset_beats - from.scroll_offset_beats;
        // A tenth of the bar is a tenth of what the bar stands for.
        assert!((beats - thumb.length_beats / 10.0).abs() < 1e-6, "{beats}");
        // The thumb moved by the pixels the pointer did.
        let after = ClipEditorView::new(
            Some(StoredClipView::Viewport(moved)),
            (0.0, 64.0),
            (0.0, 64.0),
            64.0,
        )
        .scrollbar(width)
        .expect("a bar");
        assert!(((after.start - thumb.start) * width - 60.0).abs() < 0.5);

        // Past either end it stops there.
        assert_eq!(
            view.scrolled_by_thumb(from, -10_000.0, width)
                .scroll_offset_beats,
            0.0
        );
        let end = view.scrolled_by_thumb(from, 10_000.0, width);
        assert!(end.scroll_offset_beats > from.scroll_offset_beats);
        assert!(
            (end.scroll_offset_beats
                - from.max_scroll(
                    64.0 + from.geometry().beats_for_width(FRAME_MARGIN_PIXELS),
                    width
                ))
            .abs()
                < 1e-6
        );
    }

    #[test]
    fn hostile_widths_give_no_bar_and_no_panic() {
        for width in [0.0, -5.0, f32::NAN, f32::INFINITY, 1e-30] {
            let view = zoomed_view(4.0, 3.0);
            let _ = view.scrollbar(width);
            let _ = view.scrolled_by_thumb(view.viewport(600.0), 50.0, width);
        }
    }
}
