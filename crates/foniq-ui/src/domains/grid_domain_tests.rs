use super::*;
use crate::domains::test_support::RecordingEngine;
use crate::state::ProjectTrack;

fn grid_track() -> (Arc<ProjectTracksState>, GridTarget) {
    let mut track = ProjectTrack::new_instrument(
        TrackId::new(),
        "Grid".into(),
        foniq_core::midi::TrackKind::Midi,
        0,
    );
    track.has_instrument = true;
    track.instrument_kind = Some(InstrumentKind::Grid);
    track.grid = Some(GridPatch::instrument());
    let target = GridTarget {
        track_id: track.id,
        effect_id: None,
    };
    let mut tracks = ProjectTracksState::default();
    tracks.tracks.push(track);
    (Arc::new(tracks), target)
}

#[test]
fn a_knob_reaches_the_running_instrument_and_wiring_rebuilds_it() {
    let (mut tracks, target) = grid_track();
    let mut engine = RecordingEngine::default();
    let mut editor = GridEditorState::default();

    let rebuilt = editor.update(
        GridMsg::Edit(
            target,
            GridEdit::SetParams {
                id: 2,
                values: vec![(1, 500.0)],
            },
        ),
        &mut engine,
        &mut tracks,
        48_000,
    );
    assert!(!rebuilt);
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::SetInstrumentParam { value, .. }] if *value == 500.0
    ));

    engine.0.clear();
    let rebuilt = editor.update(
        GridMsg::Edit(target, GridEdit::Add(ModuleKind::Noise)),
        &mut engine,
        &mut tracks,
        48_000,
    );
    assert!(rebuilt);
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::SetInstrument { .. }]
    ));
}

#[test]
fn moving_a_module_leaves_the_engine_alone() {
    let (mut tracks, target) = grid_track();
    let mut engine = RecordingEngine::default();
    GridEditorState::default().update(
        GridMsg::Edit(
            target,
            GridEdit::Move {
                id: 0,
                x: 90.0,
                y: 90.0,
            },
        ),
        &mut engine,
        &mut tracks,
        48_000,
    );
    assert!(engine.0.is_empty());
    let patch = patch_of(&tracks, target).unwrap();
    assert_eq!(patch.module(0).map(|m| (m.x, m.y)), Some((90.0, 90.0)));
}

#[test]
fn only_a_real_change_counts_as_an_edit() {
    let (tracks, target) = grid_track();
    let same = GridMsg::Edit(target, GridEdit::Load(0));
    assert!(same.edited(&tracks).is_none(), "already the Init patch");
    assert!(GridMsg::Edit(target, GridEdit::Remove(0))
        .edited(&tracks)
        .is_none());
    assert!(GridMsg::Close.edited(&tracks).is_none());
}

#[test]
fn an_added_module_takes_a_free_place() {
    let patch = GridPatch::instrument();
    let (x, y) = free_place(&patch);
    assert!(patch
        .modules
        .iter()
        .all(|m| (m.x - x).abs() >= 100.0 || (m.y - y).abs() >= 100.0));
}

#[test]
fn a_module_is_added_where_the_editor_is_looking() {
    let (mut tracks, target) = grid_track();
    let mut engine = RecordingEngine::default();
    let mut editor = GridEditorState::default();
    // The view was moved far to the right and down.
    editor.seen.lock().unwrap().push(Looked {
        fits: 0,
        target,
        area: iced::Rectangle::new(
            iced::Point::new(2_000.0, 1_500.0),
            iced::Size::new(900.0, 500.0),
        ),
    });
    let before = patch_of(&tracks, target).unwrap().modules.len();
    editor.update(
        GridMsg::Edit(target, GridEdit::Add(ModuleKind::Lfo)),
        &mut engine,
        &mut tracks,
        48_000,
    );
    let patch = patch_of(&tracks, target).unwrap();
    assert_eq!(patch.modules.len(), before + 1);
    let added = patch.modules.last().unwrap();
    assert!(added.x >= 2_000.0 && added.x < 2_900.0, "x {}", added.x);
    assert!(added.y >= 1_500.0 && added.y < 2_000.0, "y {}", added.y);

    // Another patch's view says nothing of this one.
    let mut other = GridEditorState::default();
    other.seen.lock().unwrap().push(Looked {
        fits: 0,
        target: GridTarget {
            track_id: TrackId::new(),
            effect_id: None,
        },
        area: iced::Rectangle::new(
            iced::Point::new(2_000.0, 1_500.0),
            iced::Size::new(900.0, 500.0),
        ),
    });
    other.update(
        GridMsg::Edit(target, GridEdit::Add(ModuleKind::Lfo)),
        &mut engine,
        &mut tracks,
        48_000,
    );
    let moved_away = patch_of(&tracks, target).unwrap().modules.last().unwrap();
    assert!(moved_away.x < 1_000.0);
}

#[test]
fn each_patch_keeps_its_own_view_and_fit_is_counted_for_one_only() {
    let (mut tracks, target) = grid_track();
    let other = GridTarget {
        track_id: TrackId::new(),
        effect_id: None,
    };
    let mut editor = GridEditorState::default();
    let area = iced::Rectangle::new(iced::Point::ORIGIN, iced::Size::new(900.0, 500.0));
    for target in [target, other] {
        editor.seen.lock().unwrap().push(Looked {
            target,
            area,
            fits: 0,
        });
    }
    editor.update(
        GridMsg::Fit(target),
        &mut RecordingEngine::default(),
        &mut tracks,
        48_000,
    );
    let fits: Vec<u32> = editor.seen.lock().unwrap().iter().map(|l| l.fits).collect();
    assert_eq!(fits, [1, 0]);
}

#[test]
fn a_depth_reaches_the_running_instrument_without_rebuilding_it() {
    let (mut tracks, target) = grid_track();
    let mut engine = RecordingEngine::default();
    let mut editor = GridEditorState::default();
    let mut send = |editor: &mut GridEditorState, engine: &mut RecordingEngine, edit| {
        editor.update(GridMsg::Edit(target, edit), engine, &mut tracks, 48_000)
    };
    send(&mut editor, &mut engine, GridEdit::Add(ModuleKind::Lfo));
    // The LFO is the instrument's sixth module; its filter the third.
    let wired = send(
        &mut editor,
        &mut engine,
        GridEdit::Modulate {
            from: 5,
            output: 0,
            to: 2,
            param: 1,
        },
    );
    assert!(wired);

    engine.0.clear();
    let rebuilt = send(
        &mut editor,
        &mut engine,
        GridEdit::SetDepth {
            to: 2,
            param: 1,
            amount: 0.5,
        },
    );
    assert!(!rebuilt);
    let index = foniq_core::grid::amount_param(2, 1);
    assert!(matches!(
        engine.0.as_slice(),
        [EngineCommand::SetInstrumentParam { param_index, value, .. }]
            if *param_index == index && *value == 0.5
    ));
}
