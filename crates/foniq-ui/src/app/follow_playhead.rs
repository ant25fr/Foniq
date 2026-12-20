//! The Follow switch of the transport: while the song plays, Arrange
//! scrolls so the playhead stays in view, as Live's Follow does.

use super::*;

/// How far inside the left edge a page turn puts the playhead, as a share
/// of what the window shows.
const PAGE_MARGIN: f64 = 0.05;

/// Where Arrange should scroll to show `playhead`, or `None` when it already
/// shows it. The view pages: it jumps so the playhead sits near the left
/// edge instead of creeping along with it.
pub(super) fn scroll_to_show(
    scroll_offset_beats: f64,
    visible_beats: f64,
    playhead_beats: f64,
) -> Option<f64> {
    if !playhead_beats.is_finite() || !scroll_offset_beats.is_finite() || visible_beats <= 0.0 {
        return None;
    }
    let shown = scroll_offset_beats..scroll_offset_beats + visible_beats;
    if shown.contains(&playhead_beats) {
        return None;
    }
    Some((playhead_beats - visible_beats * PAGE_MARGIN).max(0.0))
}

impl App {
    /// Called on every tick: follows the playhead only while the song plays
    /// and Arrange is on screen, and leaves a drag that scrolls the view
    /// at the edge to itself.
    pub(super) fn follow_playhead_while_playing(&mut self) {
        if !self.state.follow_playhead
            || !self.state.transport.is_playing()
            || self.state.arrangement.edit_drag.is_active()
        {
            return;
        }
        self.follow_playhead_in_view();
    }

    /// Scrolls Arrange to the playhead when it is out of view.
    pub(super) fn follow_playhead_in_view(&mut self) {
        if !self.timeline_on_screen() {
            return;
        }
        let width = self.arrange_lane_width();
        let viewport = &mut self.state.view.viewport;
        let visible = viewport.geometry().visible_beats(width);
        let Some(target) = scroll_to_show(
            viewport.scroll_offset_beats,
            visible,
            self.state.transport.position_beats(),
        ) else {
            return;
        };
        // Not held to the song's end: a take recorded past it is followed too.
        viewport.scroll_offset_beats = target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playhead_in_view_leaves_the_scroll_alone() {
        assert_eq!(scroll_to_show(0.0, 32.0, 10.0), None);
        assert_eq!(scroll_to_show(16.0, 32.0, 16.0), None);
    }

    #[test]
    fn a_playhead_past_the_right_edge_turns_the_page() {
        let target = scroll_to_show(0.0, 32.0, 32.0).expect("scrolls");
        assert!((target - 30.4).abs() < 1e-9, "{target}");
    }

    #[test]
    fn a_playhead_that_looped_back_before_the_left_edge_scrolls_back() {
        assert_eq!(scroll_to_show(64.0, 32.0, 0.0), Some(0.0));
    }

    #[test]
    fn nothing_that_is_not_a_number_moves_the_view() {
        assert_eq!(scroll_to_show(0.0, 32.0, f64::NAN), None);
        assert_eq!(scroll_to_show(f64::NAN, 32.0, 5.0), None);
        assert_eq!(scroll_to_show(0.0, 0.0, 5.0), None);
    }

    mod on_screen {
        use crate::app::test_support::app;
        use crate::state::PlaybackPhase;

        fn playing_far_ahead() -> crate::app::App {
            let mut app = app();
            app.state.view.workspace = crate::state::Workspace::Arrange;
            app.state.transport.playback = PlaybackPhase::Playing;
            let per_beat = app.state.transport.samples_per_beat();
            app.state.transport.position_samples = (500.0 * per_beat) as u64;
            app
        }

        #[test]
        fn a_playing_song_drags_the_view_along() {
            let mut app = playing_far_ahead();
            app.follow_playhead_while_playing();
            assert!(app.state.view.viewport.scroll_offset_beats > 400.0);
        }

        #[test]
        fn with_follow_off_the_view_stays_put() {
            let mut app = playing_far_ahead();
            let _ = app.update(crate::message::Message::ToggleFollowPlayhead);
            assert!(!app.state.follow_playhead);
            app.follow_playhead_while_playing();
            assert_eq!(app.state.view.viewport.scroll_offset_beats, 0.0);
        }

        #[test]
        fn a_stopped_song_does_not_scroll_until_follow_is_switched_on() {
            let mut app = playing_far_ahead();
            app.state.transport.playback = PlaybackPhase::Stopped;
            app.follow_playhead_while_playing();
            assert_eq!(app.state.view.viewport.scroll_offset_beats, 0.0);
            app.state.follow_playhead = false;
            let _ = app.update(crate::message::Message::ToggleFollowPlayhead);
            assert!(app.state.follow_playhead);
            assert!(app.state.view.viewport.scroll_offset_beats > 400.0);
        }
    }
}
