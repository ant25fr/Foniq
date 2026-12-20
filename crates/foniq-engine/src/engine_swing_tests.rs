//! Project Swing on Clip playback, heard through the renderer.

use super::*;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote};
use foniq_core::perform::{GrooveGrid, GrooveProfile, SwingAmount};
use graph_test_support::{graph_engine, routing_channel};

fn clip_engine(
    swing: SwingAmount,
    groove_grid: GrooveGrid,
) -> (AudioEngine, rtrb::Producer<EngineCommand>) {
    let track_id = TrackId::new();
    let (engine, mut commands, _events) =
        graph_engine(&[routing_channel(track_id), routing_channel(TrackId::MASTER)]);
    let clip_id = ClipId::new();
    commands.push(EngineCommand::SetSampleRate(8_000)).unwrap();
    commands.push(EngineCommand::SetBpm(120.0)).unwrap();
    commands
        .push(EngineCommand::SetProjectSwing(swing))
        .unwrap();
    commands.push(EngineCommand::add_track(track_id)).unwrap();
    commands
        .push(EngineCommand::set_built_in_instrument(
            track_id,
            InstrumentKind::SubtractiveSynth,
            8_000,
        ))
        .unwrap();
    commands
        .push(EngineCommand::AddNoteClip {
            track_id,
            insertion: crate::clip_insertion::PreparedNoteClipInsertion::new(
                clip_id,
                0.0,
                1.0,
                0.0,
                false,
                0.0,
                0.0,
                groove_grid,
            ),
        })
        .unwrap();
    commands
        .push(EngineCommand::AddNote {
            track_id,
            clip_id,
            insertion: crate::clip_insertion::PreparedNoteInsertion::new(MidiNote {
                pitch: 60,
                velocity: 100,
                start_beat: 0.25,
                duration_beats: 0.25,
                play: Default::default(),
            }),
        })
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    (engine, commands)
}

fn render_clip_with_swing(swing: SwingAmount, groove_grid: GrooveGrid) -> Vec<f32> {
    let (mut engine, _commands) = clip_engine(swing, groove_grid);
    let mut output = vec![0.0; 4_000 * 2];
    engine.process(&mut output, 2);
    output
}

#[test]
fn swing_does_not_change_clip_playback_when_its_grid_is_off() {
    assert_eq!(
        render_clip_with_swing(SwingAmount::STRAIGHT, GrooveGrid::Off),
        render_clip_with_swing(SwingAmount::new(0.75), GrooveGrid::Off)
    );
}

#[test]
fn swing_changes_opted_in_clip_playback_without_rewriting_notes() {
    assert_ne!(
        render_clip_with_swing(SwingAmount::STRAIGHT, GrooveGrid::Sixteenth),
        render_clip_with_swing(SwingAmount::new(0.75), GrooveGrid::Sixteenth)
    );
}

#[test]
fn lowering_swing_mid_pair_does_not_move_an_unsounded_clip_note_into_the_past() {
    let constant = render_clip_with_swing(SwingAmount::new(0.75), GrooveGrid::Sixteenth);
    let (mut engine, mut commands) = clip_engine(SwingAmount::new(0.75), GrooveGrid::Sixteenth);
    let mut before_change = vec![0.0; 1_200 * 2];
    engine.process(&mut before_change, 2);
    commands
        .push(EngineCommand::SetProjectSwing(SwingAmount::STRAIGHT))
        .unwrap();
    let mut after_change = vec![0.0; 2_800 * 2];
    engine.process(&mut after_change, 2);
    before_change.extend(after_change);

    assert_eq!(before_change, constant);
}

#[test]
fn engine_ships_the_versioned_mpc2000xl_profile() {
    assert_eq!(AudioEngine::groove_profile(), GrooveProfile::Mpc2000XlV1);
}
