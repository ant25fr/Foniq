//! Clip slot tests.

use super::*;
use foniq_core::clip_timeline::BeatClipTimeline;

#[test]
fn the_thumbnail_sits_beside_the_launch_button_inside_the_tile() {
    let size = Size::new(112.0, SLOT_HEIGHT);
    let (tile, plot) = (tile(size), thumbnail_plot(size));
    assert!(plot.x >= LAUNCH_W && plot.x + plot.width <= tile.x + tile.width);
    assert!(plot.y >= tile.y && plot.y + plot.height <= tile.y + tile.height);
}

#[test]
fn a_slot_launches_at_its_left_selects_in_the_middle_and_acts_at_its_right() {
    let width = 112.0;
    assert_eq!(control_at(4.0, width, true), Some(Control::Launch));
    assert_eq!(control_at(4.0, width, false), Some(Control::Launch));
    assert_eq!(control_at(40.0, width, true), None);
    for (x, control) in [
        (width - 45.0, Control::Record),
        (width - 27.0, Control::Loop),
        (width - 9.0, Control::Delete),
    ] {
        assert_eq!(control_at(x, width, true), Some(control), "{x}");
    }
    assert_eq!(control_at(width - 27.0, width, false), None);
    assert_eq!(control_at(width - 9.0, width, false), Some(Control::Record));
}

#[test]
fn the_selection_rings_a_slot_in_the_accent_with_or_without_a_clip() {
    assert_eq!(ring(Attention::Selected, true), Some(th::accent()));
    assert_eq!(ring(Attention::Selected, false), Some(th::accent()));
}

#[test]
fn an_empty_slot_shows_an_edge_only_under_the_pointer() {
    assert_eq!(ring(Attention::Idle, false), None);
    assert!(ring(Attention::Hovered, false).is_some());
    assert_eq!(ring(Attention::Hovered, true), None, "a clip needs no edge");
}

#[test]
fn the_progress_line_stays_inside_the_clip() {
    let film = body(Size::new(112.0, SLOT_HEIGHT));
    for progress in [0.0, 0.5, 1.0] {
        let line = progress_line(film, progress);
        assert!(line.x >= film.x && line.x + line.width <= film.x + film.width);
    }
}

#[test]
fn dense_loop_preview_spans_the_whole_clip_with_bounded_work() {
    // The shortest loop that plays as one.
    let shortest = BeatClipTimeline::MIN_START_GAP;
    let onsets = preview_onsets(
        BeatClipTimeline::new(0.0, 0.0, shortest, 16.0, true),
        0.0,
        64,
    );
    assert_eq!(onsets.len(), 64);
    assert_eq!(onsets[0], 0.0);
    assert!(onsets[63] > 15.5);
}

#[test]
fn preview_respects_start_marker_and_loop_repetitions() {
    let timeline = BeatClipTimeline::new(1.0, 0.0, 2.0, 4.0, true);
    assert_eq!(preview_onsets(timeline, 1.5, 64), vec![0.5, 2.5]);
    let once = BeatClipTimeline::new(1.0, 0.0, 2.0, 4.0, false);
    assert!(preview_onsets(once, 0.5, 64).is_empty());
}
