use super::*;

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use super::{
        effective_detail_panel_height, focused_note_clip_for_track, raised_to_floor,
        single_selected_audio_clip_for_track, visible_note_clip_for_track,
    };
    use crate::state::{ArrangementSelection, TimelineEditorState};
    use foniq_core::id::{ClipId, TrackId};

    #[test]
    fn detail_panel_height_preserves_the_workspace_at_small_windows() {
        // A dragged height is clamped to the window's range, so it never
        // crushes the workspace card into a letterbox.
        assert_eq!(
            effective_detail_panel_height(Some(80.0), 900.0, 440.0, 180.0),
            180.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(280.0), 900.0, 440.0, 180.0),
            280.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(320.0), 520.0, 440.0, 180.0),
            180.0
        );
    }

    #[test]
    fn a_dragged_height_can_enlarge_the_rack_past_the_resting_composition() {
        // With the 440 px workspace minimum, the rack may grow to all the
        // room the window leaves below it: 900 - 94 - 440 = 366 px, past
        // the 35% resting cap of 315 px.
        assert_eq!(
            effective_detail_panel_height(Some(800.0), 900.0, 440.0, 180.0),
            366.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(800.0), 1_000.0, 440.0, 180.0),
            466.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(500.0), 1_200.0, 440.0, 180.0),
            500.0
        );
    }

    #[test]
    fn in_arrange_the_rack_grows_until_one_track_stays_visible() {
        // The Arrange workspace only needs its overview, ruler, one
        // marker row, one minimum lane, the master row, the time ruler and
        // the scrollbar: 34 + 36 + 20 + 68 + 26 + 20 + 15 = 219 px (the lane
        // grew from 62 to 68 for the Track Delay knob). A 900 px window then
        // leaves 900 - 94 - 219 = 587 px for the rack.
        let one_track = super::super::views_arrangement::ARRANGE_ONE_TRACK_VISIBLE_HEIGHT;
        assert_eq!(one_track, 219.0);
        assert_eq!(
            effective_detail_panel_height(Some(800.0), 900.0, one_track, 180.0),
            587.0
        );
        // The resting height still keeps the 35% composition: the 280 px
        // default fits under the 315 px cap.
        assert_eq!(
            effective_detail_panel_height(None, 900.0, one_track, 180.0),
            280.0
        );
        assert_eq!(
            effective_detail_panel_height(None, 900.0, one_track, 360.0),
            315.0
        );
    }

    #[test]
    fn detail_panel_cannot_recreate_the_crushed_perform_layout() {
        // Even at the drag maximum, a 1,032 px window keeps its chrome,
        // status bar, gaps and 440 px of workspace: 1,032 - 94 - 440 = 498 px.
        let height = effective_detail_panel_height(Some(900.0), 1_032.0, 440.0, 180.0);
        assert!((height - 498.0).abs() < 0.001);
    }

    #[test]
    fn until_dragged_the_panel_rests_at_the_default_grown_to_the_editor_s_preference() {
        assert_eq!(
            effective_detail_panel_height(None, 900.0, 440.0, 180.0),
            280.0
        );
        // The MIDI editor's 360 px preference yields to the window's bound.
        assert_eq!(
            effective_detail_panel_height(None, 900.0, 440.0, 360.0),
            315.0
        );
        assert_eq!(
            effective_detail_panel_height(None, 520.0, 440.0, 360.0),
            180.0
        );
        // 52 px chrome row, 26 px status bar and two 8 px gaps leave 440 px
        // for the workspace of a 760 px window above a 226 px detail card.
        assert_eq!(
            effective_detail_panel_height(None, 760.0, 440.0, 360.0),
            226.0
        );
        // The audio inspector's 260 px does not shrink the 280 px default.
        assert_eq!(
            effective_detail_panel_height(None, 900.0, 440.0, 260.0),
            280.0
        );
    }

    #[test]
    fn a_dragged_height_wins_over_the_open_editor_s_preference() {
        // The rack/piano-roll panel can be resized over its whole range even
        // while the piano roll (360 px preferred) or the audio inspector
        // (260 px) is open: the drag is no longer pinned from below.
        assert_eq!(
            effective_detail_panel_height(Some(200.0), 900.0, 440.0, 360.0),
            200.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(280.0), 900.0, 440.0, 360.0),
            280.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(420.0), 900.0, 440.0, 360.0),
            366.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(180.0), 900.0, 440.0, 260.0),
            180.0
        );
        assert_eq!(
            effective_detail_panel_height(Some(320.0), 900.0, 440.0, 260.0),
            320.0
        );
    }

    #[test]
    fn an_editor_s_floor_lifts_the_panel_but_never_past_the_maximum() {
        assert_eq!(raised_to_floor(280.0, 430.0, 628.0), 430.0);
        assert_eq!(raised_to_floor(500.0, 430.0, 628.0), 500.0);
        assert_eq!(raised_to_floor(280.0, 430.0, 366.0), 366.0);
        assert_eq!(raised_to_floor(200.0, 180.0, 628.0), 200.0);
    }

    #[test]
    fn audio_inspector_never_chooses_an_arbitrary_clip_from_multi_selection() {
        let track_id = TrackId::new();
        let first = ClipId::new();
        let second = ClipId::new();
        let mut editor = TimelineEditorState::default();
        editor
            .selected_clips
            .insert(ArrangementSelection::AudioClip {
                track_id,
                clip_id: first,
            });
        assert_eq!(
            single_selected_audio_clip_for_track(&editor, track_id),
            Some(first)
        );
        editor
            .selected_clips
            .insert(ArrangementSelection::AudioClip {
                track_id,
                clip_id: second,
            });
        assert_eq!(
            single_selected_audio_clip_for_track(&editor, track_id),
            None
        );
    }

    #[test]
    fn marquee_selected_note_clip_is_the_visible_piano_roll_clip() {
        let track_id = TrackId::new();
        let other_track = TrackId::new();
        let marquee_clip = ClipId::new();
        let explicit_clip = ClipId::new();
        let mut editor = TimelineEditorState::default();
        editor
            .selected_clips
            .insert(ArrangementSelection::NoteClip {
                track_id,
                clip_id: marquee_clip,
            });

        assert_eq!(
            visible_note_clip_for_track(&editor, track_id),
            Some(marquee_clip)
        );
        assert_eq!(visible_note_clip_for_track(&editor, other_track), None);

        editor.selected_note_clip = Some((track_id, explicit_clip));
        assert_eq!(
            visible_note_clip_for_track(&editor, track_id),
            Some(explicit_clip)
        );
    }

    #[test]
    fn arrangement_selection_does_not_focus_the_piano_roll_for_select_all() {
        let track_id = TrackId::new();
        let selected_clip = ClipId::new();
        let explicitly_open_clip = ClipId::new();
        let mut editor = TimelineEditorState::default();
        editor
            .selected_clips
            .insert(ArrangementSelection::NoteClip {
                track_id,
                clip_id: selected_clip,
            });

        // This is the state after the first arrangement Command+A. A
        // second press must remain arrangement select-all.
        assert_eq!(focused_note_clip_for_track(&editor, track_id), None);

        editor.selected_note_clip = Some((track_id, explicitly_open_clip));
        assert_eq!(
            focused_note_clip_for_track(&editor, track_id),
            Some(explicitly_open_clip)
        );
    }
}

#[cfg(test)]
mod clip_editor_zoom_tests {
    use std::sync::Arc;

    use foniq_core::id::TrackId;

    use crate::state::{ProjectTrack, SnapGrid, UiNoteClip};

    #[test]
    fn a_trimmed_note_clip_snaps_at_the_zoom_its_piano_roll_shows() {
        let mut app = crate::app::test_support::app();
        app.state.view.window_width = 1_052.0;
        let mut track = ProjectTrack::new(TrackId::new(), "MIDI".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        let track_id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        // The piano roll shows its content from beat 0 to beat 32, where
        // this Clip stops playing.
        let clip = UiNoteClip {
            name: "Trimmed".into(),
            start_marker_beats: 28.0,
            loop_end_beats: 32.0,
            ..UiNoteClip::test_clip(0.0, 4.0)
        };
        let clip_id = clip.id;
        app.state
            .arrange_content_mut(track_id)
            .note_clips
            .push(clip);
        app.state.arrangement.selected_track = Some(track_id);
        app.state.arrangement.selected_note_clip = Some((track_id, clip_id));

        assert_eq!(app.clip_editor_grid(), SnapGrid::EIGHTH);
    }
}

#[cfg(test)]
mod device_panel_height_tests {
    use std::sync::Arc;

    use foniq_core::id::TrackId;

    use crate::shell_layout::DEVICE_PANEL_HEIGHT;
    use crate::state::{DetailPanelTab, ProjectTrack, Workspace};

    #[test]
    fn the_devices_keep_one_height_whatever_the_workspace_or_the_drag() {
        let mut app = crate::app::test_support::app();
        app.state.view.window_width = 1600.0;
        app.state.view.window_height = 1000.0;
        let track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_height = Some(450.0);
        app.state.view.mix_detail_panel_height = Some(210.0);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        for workspace in [Workspace::Arrange, Workspace::Mix] {
            app.state.view.workspace = workspace;
            let shown = if workspace == Workspace::Mix {
                app.mix_column_height() - crate::shell_layout::PANE_GAP - app.mix_workspace_height()
            } else {
                app.effective_detail_height()
            };
            assert_eq!(shown, DEVICE_PANEL_HEIGHT, "{workspace:?}");
        }
        // The clip editor keeps the height dragged for it.
        app.state.view.workspace = Workspace::Arrange;
        app.state.view.detail_panel_tab = DetailPanelTab::Clip;
        assert_eq!(app.effective_detail_height(), 450.0);
    }
}

#[cfg(test)]
mod control_bar_rows_tests {
    use crate::state::Workspace;

    #[test]
    fn a_two_row_control_bar_leaves_arrange_its_visible_track() {
        let mut app = crate::app::test_support::app();
        app.state.view.workspace = Workspace::Arrange;
        app.state.view.window_height = 800.0;
        app.state.view.detail_panel_height = Some(800.0);
        app.state.view.window_width = 1776.0;
        let one_row = app.effective_detail_height();
        app.state.view.window_width = 1280.0;
        assert_eq!(
            one_row - app.effective_detail_height(),
            crate::app::views_control_bar_style::BAR_HEIGHT
        );
    }
}

#[cfg(test)]
mod analog_drum_label_tests {
    #[test]
    fn each_drum_names_its_own_key() {
        let labels = super::analog_drum_labels();
        assert_eq!(labels[0], "Kick");
        assert_eq!(labels[1], "");
        assert_eq!(labels[6], "Closed Hat");
        assert_eq!(labels.iter().filter(|label| !label.is_empty()).count(), 8);
    }
}
