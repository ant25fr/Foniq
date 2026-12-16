//! How the editor frames the clip: the view, the scroll and the note area.

use super::*;

/// The piano roll and its velocity lane frame the loop, or the whole clip
/// when it does not loop, and scroll as far as the loop reaches.
pub(super) fn clip_editor_view(
    clip: Option<&PianoRollClipData>,
    total_beats: f64,
    stored: Option<StoredClipView>,
) -> ClipEditorView {
    let loop_span = clip
        .filter(|clip| clip.loop_enabled)
        .map(|clip| (clip.loop_start_beats, clip.loop_end_beats));
    framed_view(stored, loop_span, total_beats)
}

/// The view of a piano roll showing `total_beats` of content that loops
/// over `loop_span`, unless the producer stored one.
pub(crate) fn framed_view(
    stored: Option<StoredClipView>,
    loop_span: Option<(f64, f64)>,
    total_beats: f64,
) -> ClipEditorView {
    let total_beats = total_beats.max(1.0);
    ClipEditorView::framing(stored, loop_span, total_beats, total_beats)
}

pub(super) fn note_area_width(bounds: &Rectangle) -> f32 {
    (bounds.width - KEY_WIDTH).max(1.0)
}

/// The piano roll's zoom for `view` in a widget `width` wide, its key
/// column included.
pub(crate) fn view_geometry(view: ClipEditorView, width: f32) -> TimelineGeometry {
    view.geometry((width - KEY_WIDTH).max(1.0), KEY_WIDTH)
}

/// Default scroll_y to center on C3–C5 (musically useful range).
pub fn default_scroll_y(canvas_height: f32) -> f32 {
    let c4_row = (HIGH_NOTE - 60 - 1) as f32;
    let content_height = NUM_ROWS as f32 * KEY_HEIGHT;
    let visible = canvas_height - RULER_HEIGHT;
    (c4_row * KEY_HEIGHT - visible / 2.0).clamp(0.0, (content_height - visible).max(0.0))
}

/// The scroll that puts the pitches from `low` to `high` in the middle of the
/// grid.
pub fn framing_scroll_y(low: u8, high: u8, canvas_height: f32) -> f32 {
    // Rows count down from the highest pitch.
    let middle = (f32::from(low) + f32::from(high)) / 2.0;
    let row = f32::from(HIGH_NOTE) - 1.0 - middle;
    let visible = canvas_height - RULER_HEIGHT;
    clamp_scroll_y((row + 0.5) * KEY_HEIGHT - visible / 2.0, canvas_height)
}

/// Clamp scroll_y to valid range.
pub(super) fn clamp_scroll_y(scroll_y: f32, canvas_height: f32) -> f32 {
    let content_height = NUM_ROWS as f32 * KEY_HEIGHT;
    let visible = canvas_height - RULER_HEIGHT;
    scroll_y.clamp(0.0, (content_height - visible).max(0.0))
}
