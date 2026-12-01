//! Perform plays Clips only. A project made with Sections opens as Clips: one
//! row per Section, one Clip per track that plays in it. The Sections stay in
//! the project file, so nothing is lost.

use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::MidiNote;
use foniq_project::PerformLayout;

use crate::domains::perform::{LauncherClip, Section};
use crate::state::{ArrangementTimeline, TrackTimelineContent, UiNoteClip};

use super::*;

/// The note Clip playing what a track's `clips` play over `length` beats,
/// when one of them alone does not already.
fn one_note_clip(clips: &[UiNoteClip], length: f64) -> Option<UiNoteClip> {
    let first = clips.first()?;
    if clips.len() == 1 && first.position_beats == 0.0 && first.duration_beats == length {
        return Some(first.clone());
    }
    let mut notes: Vec<MidiNote> = Vec::new();
    for clip in clips {
        for note in &clip.notes {
            for at in clip.note_occurrences(note.start_beat) {
                let start = clip.position_beats + at;
                if (0.0..clip.duration_beats).contains(&at) && start < length {
                    notes.push(MidiNote {
                        start_beat: start,
                        duration_beats: note
                            .duration_beats
                            .min(clip.duration_beats - at)
                            .min(length - start),
                        ..*note
                    });
                }
            }
        }
    }
    notes.sort_by(|a, b| {
        a.start_beat
            .total_cmp(&b.start_beat)
            .then(a.pitch.cmp(&b.pitch))
    });
    Some(UiNoteClip {
        notes,
        selected_notes: Default::default(),
        position_beats: 0.0,
        duration_beats: length,
        start_marker_beats: 0.0,
        loop_enabled: true,
        loop_start_beats: 0.0,
        loop_end_beats: length,
        ..first.clone()
    })
}

/// The Clips of `section`'s tracks on `row`, and how many tracks played more
/// than a Clip can hold: several audio clips, or one starting late.
fn clips_of(section: &Section, order: &[TrackId], row: u32) -> (Vec<LauncherClip>, usize) {
    let mut clips = Vec::new();
    let mut shortened = 0;
    for &track_id in order {
        let Some(content) = section.timeline.get(track_id) else {
            continue;
        };
        let id = ClipId::new();
        let mut part = TrackTimelineContent {
            automation: content.automation.clone(),
            ..Default::default()
        };
        if let Some(mut notes) = one_note_clip(&content.note_clips, section.length_beats) {
            notes.id = id;
            part.note_clips.push(notes);
        } else if let Some(audio) = content.clips.iter().min_by_key(|clip| clip.position) {
            if content.clips.len() > 1 || audio.position > 0 {
                shortened += 1;
            }
            let mut audio = audio.clone();
            audio.id = id;
            audio.position = 0;
            part.clips.push(audio);
        } else {
            continue;
        }
        let mut timeline = ArrangementTimeline::default();
        *timeline.ensure(track_id) = part;
        clips.push(LauncherClip {
            id,
            track_id,
            row,
            timeline: Arc::new(timeline),
            launch: Default::default(),
        });
    }
    (clips, shortened)
}

impl App {
    /// Shows the project just opened as Clips, turning its Sections into them
    /// when it has no Clips yet.
    pub(super) fn adopt_clip_layout(&mut self) {
        if self.state.perform.layout == PerformLayout::Clips {
            return;
        }
        let mut sections: Vec<&Section> = self.state.perform.sections.sections.iter().collect();
        sections.sort_by_key(|section| section.slot);
        let order: Vec<TrackId> = self
            .state
            .project_tracks
            .tracks
            .iter()
            .map(|track| track.id)
            .collect();
        let mut made = Vec::new();
        let mut shortened = 0;
        if self.state.perform.clips.clips.is_empty() {
            for (row, section) in sections.into_iter().enumerate() {
                let (clips, cut) = clips_of(section, &order, row as u32);
                made.extend(clips);
                shortened += cut;
            }
        }
        self.state.perform.layout = PerformLayout::Clips;
        if !made.is_empty() {
            let count = made.len();
            self.state.perform.clip_editor.selected = made.first().map(|clip| clip.id);
            Arc::make_mut(&mut self.state.perform.clips)
                .clips
                .extend(made);
            self.mark_project_dirty();
            self.state.status_text = match shortened {
                0 => format!("Sections opened as {count} Clips, one row each"),
                cut => format!(
                    "Sections opened as {count} Clips; {cut} kept only their first audio clip"
                ),
            };
        }
        self.state
            .perform
            .sync_selected_timeline_editor(self.state.arrangement.selected_track);
    }
}

#[cfg(test)]
#[path = "perform_clips_adoption_tests.rs"]
mod tests;
