//! Where a file dropped with others lands: each was placed from its
//! estimated length, which may be unknown or wrong once decoded.

use foniq_core::id::TrackId;
use foniq_project::TimelineLocation;

use super::App;

/// The first position at or after `wanted` where `length` frames overlap none
/// of `taken`, each a start and a length.
fn first_free(wanted: u64, length: u64, mut taken: Vec<(u64, u64)>) -> u64 {
    taken.sort_unstable();
    taken.into_iter().fold(wanted, |at, (start, other)| {
        let end = start.saturating_add(other);
        if start < at.saturating_add(length) && end > at {
            end
        } else {
            at
        }
    })
}

/// Where the next file of an ordered drop starts: the end of the last one
/// landed, or `origin` for the first.
fn run_on(origin: u64, taken: &[(u64, u64)]) -> u64 {
    taken
        .iter()
        .map(|(start, length)| start.saturating_add(*length))
        .max()
        .unwrap_or(origin)
}

impl App {
    /// `wanted`, moved past the Clips the same drop already landed on this
    /// lane.
    pub(super) fn clear_of_batch(
        &self,
        location: TimelineLocation,
        track_id: TrackId,
        batch: Option<u64>,
        wanted: u64,
        length: u64,
    ) -> u64 {
        // A drop whose files land in order starts at its origin and runs on
        // from where the last one really ended, whatever lengths were guessed.
        let origin = batch.and_then(|batch| self.state.browser.drop_origins.get(&batch).copied());
        let Some(landed) = batch.and_then(|batch| self.state.browser.drop_batches.get(&batch))
        else {
            return origin.unwrap_or(wanted);
        };
        let content = match location {
            TimelineLocation::Section(id) if self.state.perform.selected_section == Some(id) => {
                self.state
                    .perform
                    .section_editor
                    .editor()
                    .timeline
                    .get(track_id)
            }
            TimelineLocation::Section(id) => self
                .state
                .perform
                .sections
                .by_id(id)
                .and_then(|section| section.timeline.get(track_id)),
            _ => self.state.arrange_content(track_id),
        };
        let taken = content.map_or_else(Vec::new, |content| {
            content
                .clips
                .iter()
                .filter(|clip| landed.contains(&clip.id))
                .map(|clip| (clip.position, clip.duration))
                .collect()
        });
        match origin {
            Some(origin) => run_on(origin, &taken),
            None => first_free(wanted, length, taken),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_moves_past_what_its_drop_already_holds() {
        assert_eq!(first_free(0, 100, Vec::new()), 0);
        // Two lengths unknown: both asked for the same place.
        assert_eq!(first_free(0, 100, vec![(0, 300)]), 300);
        // Past one it meets the next.
        assert_eq!(first_free(0, 100, vec![(300, 200), (0, 300)]), 500);
        // A gap wide enough is taken, as is room before a later Clip.
        assert_eq!(first_free(100, 100, vec![(0, 100), (200, 50)]), 100);
        assert_eq!(first_free(0, 100, vec![(100, 50)]), 0);
    }

    #[test]
    fn an_ordered_drop_runs_on_from_the_real_end_of_the_last_file() {
        assert_eq!(run_on(500, &[]), 500);
        assert_eq!(run_on(500, &[(500, 300)]), 800);
        // The end of the last one, not the first free gap.
        assert_eq!(run_on(500, &[(500, 300), (800, 40)]), 840);
    }
}
