//! Duplicate places a copy of the selection right after itself, as one block.

use std::collections::HashSet;

use foniq_core::id::TrackId;

use super::{ArrangementAction, ArrangementCtx, EngineHandle};
use crate::state::{ProjectTracksState, TimelineEditorState};

impl TimelineEditorState {
    /// The lanes a time selection edits, `None` standing for all of them. A
    /// box over several lanes records only the lane it started on, but it
    /// selected every clip it touched, so those clips name its other lanes.
    pub(super) fn selection_lanes(&self) -> Vec<Option<TrackId>> {
        let Some(anchor) = self.time_selection_track else {
            return vec![None];
        };
        let mut lanes = vec![Some(anchor)];
        for selection in &self.selected_clips {
            let lane = Some(selection.track_id());
            if !lanes.contains(&lane) {
                lanes.push(lane);
            }
        }
        lanes
    }

    pub(super) fn op_duplicate_selection(
        &mut self,
        project_tracks: &ProjectTracksState,
        engine: &mut impl EngineHandle,
        ctx: ArrangementCtx,
    ) -> ArrangementAction {
        let spb = ctx.samples_per_beat;
        if spb <= 0.0 {
            return ArrangementAction {
                status: Some("Can't duplicate clips without a valid project tempo".to_string()),
                ..Default::default()
            };
        }
        let edited = self.selection_lanes();
        let in_selection = |lane: TrackId| edited.contains(&None) || edited.contains(&Some(lane));
        let entries = self.collect_selected_clips(project_tracks, spb, in_selection);
        let lanes: Vec<TrackId> = project_tracks
            .tracks
            .iter()
            .map(|track| track.id)
            .filter(|lane| in_selection(*lane))
            .collect();
        let ranged =
            self.time_selection_active && self.selection_end_beats > self.selection_start_beats;
        let span = self.selection_span_beats(spb);
        let Some((start, end)) = span.filter(|_| !entries.is_empty()) else {
            return ArrangementAction::default();
        };

        if ranged {
            // Ableton replaces everything in a duplicated range, gaps
            // included, not only what the copies land on.
            let target = (end, end + (end - start));
            let ranges = lanes
                .into_iter()
                .map(|lane| (lane, target, HashSet::new()))
                .collect();
            self.overwrite_ranges(engine, ranges, spb);
        }
        let selected = self.place_clips(
            entries.into_iter().map(|entry| {
                let track_id = entry.source_track();
                (entry, track_id)
            }),
            start,
            end,
            engine,
            spb,
        );
        if ranged {
            self.selection_start_beats = end;
            self.selection_end_beats = end + (end - start);
        }
        let count = selected.len();
        self.selected_clips = selected;
        ArrangementAction {
            status: Some(if count == 1 {
                "Duplicated clip".to_string()
            } else {
                format!("Duplicated {count} clips")
            }),
            mark_dirty: true,
            ..Default::default()
        }
    }
}
