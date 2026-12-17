//! Perform plays Clips only. A project made with Sections opens as Clips: one
//! row per Section, one Clip per track that plays in it. The Sections stay in
//! the project file, so nothing is lost.

use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::MidiNote;
use foniq_core::midi_expression::{sort_controllers, ControllerEvent, MidiExpression};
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
    // A Clip switched off plays nothing, so adds nothing; when all are,
    // their notes are kept and the result stays switched off.
    let muted = clips.iter().all(|clip| clip.muted);
    let heard = || clips.iter().filter(move |clip| muted || !clip.muted);
    let mut notes: Vec<MidiNote> = Vec::new();
    for clip in heard() {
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
    // The wheels move with their notes, and each Clip lets go of them where
    // it ends.
    let mut controllers = Vec::new();
    for clip in heard() {
        let offset = clip.position_beats;
        let held = crate::domains::arrangement::visible_controllers(clip, 0.0, clip.duration_beats);
        if held.is_empty() {
            continue;
        }
        controllers.extend(held.into_iter().map(|event| ControllerEvent {
            beat: event.beat + offset,
            ..event
        }));
        controllers.extend(MidiExpression::AT_REST.map(|expression| ControllerEvent {
            beat: offset + clip.duration_beats,
            expression,
        }));
    }
    controllers.retain(|event| event.beat < length);
    sort_controllers(&mut controllers);
    Some(UiNoteClip {
        muted,
        controllers,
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
    pub(super) fn adopt_clip_layout(&mut self, saved: PerformLayout) {
        if saved == PerformLayout::Clips {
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
        self.state.perform.sync_selected_timeline_editor();
    }
}

#[cfg(test)]
#[path = "perform_clips_adoption_tests.rs"]
mod tests;

#[cfg(test)]
mod one_clip_tests {
    use super::*;

    fn clip(position_beats: f64, pitch: u8, muted: bool) -> UiNoteClip {
        UiNoteClip {
            controllers: vec![ControllerEvent {
                beat: 1.0,
                expression: MidiExpression::ModWheel(100),
            }],
            muted,
            id: ClipId::new(),
            name: String::new(),
            position_beats,
            duration_beats: 4.0,
            notes: vec![MidiNote {
                pitch,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 1.0,
                play: Default::default(),
            }],
            selected_notes: Default::default(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 4.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        }
    }

    #[test]
    fn a_muted_clip_adds_nothing_and_the_wheels_move_with_their_clip() {
        let joined = one_note_clip(&[clip(0.0, 60, true), clip(4.0, 62, false)], 16.0).unwrap();

        assert!(!joined.muted);
        assert_eq!(joined.notes.len(), 1);
        assert_eq!(joined.notes[0].pitch, 62);
        assert_eq!(joined.controllers[0].beat, 5.0);
        assert!(joined.controllers.iter().all(|event| event.beat >= 5.0));
    }
}
