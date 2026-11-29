//! Moving an automated mixer control by hand suspends its lane.

use std::sync::Arc;

use vibez_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};
use vibez_core::id::TrackId;

use crate::domains::arrangement::ArrangementMsg;
use crate::message::Message;
use crate::state::ProjectTrack;

fn app_with_lanes(targets: &[AutomationTarget]) -> (super::App, TrackId, TrackId) {
    let mut app = super::super::test_support::app();
    let ids = ["Keys", "Bass"].map(|name| {
        let track = ProjectTrack::new(TrackId::new(), name.into(), 0);
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        id
    });
    for target in targets {
        let mut lane = AutomationLane::new(*target);
        lane.insert_point(AutomationPoint {
            beat: 0.0,
            value: 0.25,
            curve: 0.0,
        });
        app.state.arrange_content_mut(ids[0]).automation.push(lane);
    }
    (app, ids[0], ids[1])
}

#[test]
fn a_fader_moved_by_hand_takes_over_its_lane_only() {
    let (mut app, keys, bass) = app_with_lanes(&[AutomationTarget::TrackGain]);
    let overridden =
        |app: &super::App, id, target| app.state.automation_ui.is_overridden(id, target);

    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackPan(keys, 0.8)));
    assert!(!overridden(&app, keys, AutomationTarget::TrackGain));
    assert!(
        !overridden(&app, keys, AutomationTarget::TrackPan),
        "no pan lane"
    );

    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
        bass, 0.4,
    )));
    assert!(
        !overridden(&app, bass, AutomationTarget::TrackGain),
        "no lane"
    );

    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
        keys, 0.4,
    )));
    assert!(overridden(&app, keys, AutomationTarget::TrackGain));
}

#[test]
fn a_render_plays_what_was_taken_back_by_hand() {
    use crate::domains::automation::AutomationMsg;
    use vibez_engine::render::BounceMode;

    let targets = [AutomationTarget::TrackGain, AutomationTarget::TrackPan];
    let (mut app, keys, _) = app_with_lanes(&targets);
    let rendered = |app: &super::App, mode| {
        let request = app.offline_render_request(mode, (0, 512));
        let track = request.tracks.iter().find(|t| t.id == keys).unwrap();
        let lanes: Vec<_> = track.automation.iter().map(|lane| lane.target).collect();
        (track.gain, lanes)
    };

    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
        keys, 0.4,
    )));
    for mode in [BounceMode::Master, BounceMode::Track(keys)] {
        assert_eq!(
            rendered(&app, mode),
            (0.4, vec![AutomationTarget::TrackPan])
        );
    }

    let _ = app.update(Message::Automation(AutomationMsg::ReenableAutomation {
        track_id: keys,
        target: AutomationTarget::TrackGain,
    }));
    assert_eq!(rendered(&app, BounceMode::Master).1, targets);
}

#[test]
fn a_lane_playing_in_a_section_not_shown_is_taken_over_too() {
    use crate::domains::perform::Section;

    let (mut app, _, bass) = app_with_lanes(&[AutomationTarget::TrackGain]);
    let mut section = Section::new(0);
    let id = section.id;
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.25,
        curve: 0.0,
    });
    Arc::make_mut(&mut section.timeline)
        .ensure(bass)
        .automation
        .push(lane);
    Arc::make_mut(&mut app.state.perform.sections).insert(section);
    app.state.perform.playing_section = Some(id);

    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
        bass, 0.4,
    )));

    assert!(app
        .state
        .automation_ui
        .is_overridden(bass, AutomationTarget::TrackGain));
}

/// A volume lane for `track` in a timeline of its own.
fn automate(timeline: &mut Arc<crate::state::ArrangementTimeline>, track: TrackId) {
    let mut lane = AutomationLane::new(AutomationTarget::TrackGain);
    lane.insert_point(AutomationPoint {
        beat: 0.0,
        value: 0.25,
        curve: 0.0,
    });
    Arc::make_mut(timeline).ensure(track).automation.push(lane);
}

fn taken_over_after_a_move(app: &mut super::App, track: TrackId) -> bool {
    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
        track, 0.4,
    )));
    app.state
        .automation_ui
        .is_overridden(track, AutomationTarget::TrackGain)
}

#[test]
fn a_lane_of_a_section_waiting_to_start_is_taken_over() {
    use crate::domains::perform::Section;

    for sent in [false, true] {
        let (mut app, _, bass) = app_with_lanes(&[AutomationTarget::TrackGain]);
        let mut section = Section::new(0);
        let id = section.id;
        automate(&mut section.timeline, bass);
        Arc::make_mut(&mut app.state.perform.sections).insert(section);
        if sent {
            app.state.perform.sent_section = Some(id);
        } else {
            app.state.perform.queued_section = Some(id);
        }

        assert!(taken_over_after_a_move(&mut app, bass), "sent: {sent}");
    }
}

#[test]
fn a_lane_of_a_clip_waiting_to_launch_is_taken_over() {
    use crate::domains::perform::LauncherClip;
    use vibez_core::id::ClipId;

    // Held by the engine, then only sent to it.
    for pending in [false, true] {
        let (mut app, _, bass) = app_with_lanes(&[AutomationTarget::TrackGain]);
        let mut clip = LauncherClip {
            id: ClipId::new(),
            track_id: bass,
            row: 0,
            timeline: Default::default(),
            launch: Default::default(),
        };
        automate(&mut clip.timeline, bass);
        if pending {
            app.state.perform.clip_editor.pending.insert(1, clip);
        } else {
            app.state
                .perform
                .clip_editor
                .queued
                .insert(bass, Some(clip.id));
            Arc::make_mut(&mut app.state.perform.clips).clips.push(clip);
        }

        assert!(
            taken_over_after_a_move(&mut app, bass),
            "pending: {pending}"
        );
    }
}

#[test]
fn channels_moved_together_each_take_over() {
    let (mut app, keys, bass) = app_with_lanes(&[AutomationTarget::TrackGain]);
    app.state.arrangement.selected_channels = vec![keys, bass];
    let _ = app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
        bass, 0.4,
    )));
    assert!(app
        .state
        .automation_ui
        .is_overridden(keys, AutomationTarget::TrackGain));
}
