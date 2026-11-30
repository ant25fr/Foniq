//! Says when a sandboxed plugin is too slow to be heard: its block plays
//! silent, which nothing else shows.

use std::time::{Duration, Instant};

use foniq_plugin_host::gui::PluginGuiKey;

use super::App;

/// The shortest pause between two messages about late plugins.
const BETWEEN_MESSAGES: Duration = Duration::from_secs(1);

impl App {
    pub(super) fn poll_late_plugins(&mut self) {
        let counts: Vec<_> = self
            .plugin_remote_handles
            .iter()
            .map(|(key, child)| (*key, child.silent_blocks()))
            .collect();
        self.observe_silent_blocks(&counts, Instant::now());
    }

    /// Takes each sandboxed plugin's count of silent blocks, naming the
    /// track of one whose count has grown.
    pub(super) fn observe_silent_blocks(&mut self, counts: &[(PluginGuiKey, u64)], now: Instant) {
        if self
            .late_plugins_said_at
            .is_some_and(|at| now.saturating_duration_since(at) < BETWEEN_MESSAGES)
        {
            return;
        }
        for &(key, count) in counts {
            // A plugin reloaded in the same place starts counting again.
            let seen = self.silent_blocks_said.insert(key, count).unwrap_or(0);
            if count <= seen {
                continue;
            }
            let track_id = match key {
                PluginGuiKey::Instrument { track_id } | PluginGuiKey::Effect { track_id, .. } => {
                    track_id
                }
            };
            let track = self
                .state
                .find_track(track_id)
                .map_or("a removed track", |track| track.name.as_str());
            self.state.status_text =
                format!("A sandboxed plugin on {track} was too slow: {count} silent blocks so far");
            self.late_plugins_said_at = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use foniq_core::id::TrackId;

    use super::*;
    use crate::state::ProjectTrack;

    #[test]
    fn a_growing_count_of_silent_blocks_is_said_once_a_second() {
        let mut app = super::super::test_support::app();
        let track = ProjectTrack::new(TrackId::new(), "Pads".into(), 0);
        let key = PluginGuiKey::Instrument { track_id: track.id };
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let start = Instant::now();
        app.state.status_text = "Ready".into();

        app.observe_silent_blocks(&[(key, 0)], start);
        assert_eq!(app.state.status_text, "Ready");
        app.observe_silent_blocks(&[(key, 3)], start);
        assert_eq!(
            app.state.status_text,
            "A sandboxed plugin on Pads was too slow: 3 silent blocks so far"
        );
        app.observe_silent_blocks(&[(key, 9)], start + Duration::from_millis(200));
        assert!(app.state.status_text.contains("3 silent"));
        app.observe_silent_blocks(&[(key, 9)], start + Duration::from_secs(2));
        assert!(app.state.status_text.contains("9 silent"));
        app.state.status_text = "Ready".into();
        app.observe_silent_blocks(&[(key, 9)], start + Duration::from_secs(4));
        assert_eq!(app.state.status_text, "Ready");
    }
}
