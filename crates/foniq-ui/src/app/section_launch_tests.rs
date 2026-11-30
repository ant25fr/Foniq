//! Section launches through the engine's queue: deleting a Section that
//! waits there must cancel it, a resident source for a deleted Section must
//! not fire, and undo must refresh what is playing.

use std::sync::Arc;

use foniq_core::id::SectionId;
use foniq_core::perform::SectionLaunchQuantization;
use foniq_engine::commands::EngineCommand;
use foniq_engine::playback_source::PreparedSectionPlaybackSource;

use super::App;
use crate::domains::perform::{PerformMsg, Section};
use crate::domains::project::ProjectMsg;
use crate::message::{Message, ResidentSection};
use crate::state::Workspace;

fn app_with_command_ring() -> (App, rtrb::Consumer<EngineCommand>) {
    let mut app = super::test_support::app();
    let (commands, sent) = rtrb::RingBuffer::new(64);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );
    app.state.view.workspace = Workspace::Perform;
    app.state.perform.layout = foniq_project::PerformLayout::Sections;
    (app, sent)
}

fn drained(sent: &mut rtrb::Consumer<EngineCommand>) -> Vec<EngineCommand> {
    let mut commands = Vec::new();
    while let Ok(command) = sent.pop() {
        commands.push(command);
    }
    commands
}

#[test]
fn deleting_a_queued_section_cancels_the_engine_queue() {
    let (mut app, mut sent) = app_with_command_ring();
    let section = Section::new(0);
    let id = section.id;
    Arc::make_mut(&mut app.state.perform.sections).insert(section);
    app.state.perform.queued_section = Some(id);

    let _ = app.update(Message::Perform(PerformMsg::DeleteSection(id)));

    assert!(app.state.perform.sections.by_id(id).is_none());
    assert!(
        drained(&mut sent)
            .iter()
            .any(|command| matches!(command, EngineCommand::CancelQueuedSection)),
        "deleting a queued Section must cancel the engine's queue"
    );
}

#[test]
fn deleting_the_playing_section_stops_playback() {
    let (mut app, _sent) = app_with_command_ring();
    let section = Section::new(0);
    let id = section.id;
    Arc::make_mut(&mut app.state.perform.sections).insert(section);
    app.state.perform.playing_section = Some(id);
    app.state.transport.follow_engine(true);

    let _ = app.update(Message::Perform(PerformMsg::DeleteSection(id)));

    assert_eq!(app.state.perform.playing_section, None);
    assert!(!app.state.transport.will_play());
}

#[test]
fn undoing_the_creation_of_the_playing_section_stops_playback() {
    let (mut app, _sent) = app_with_command_ring();
    let _ = app.update(Message::Perform(PerformMsg::CreateSectionAt(0)));
    let id = app.state.perform.sections.sections[0].id;
    app.state.perform.playing_section = Some(id);
    app.state.transport.follow_engine(true);

    let _ = app.update(Message::Project(ProjectMsg::Undo));

    assert!(app.state.perform.sections.by_id(id).is_none());
    assert_eq!(app.state.perform.playing_section, None);
    assert!(!app.state.transport.will_play());
}

#[test]
fn a_section_handed_to_the_engine_is_refreshed_before_it_reports_playing() {
    let (mut app, mut sent) = app_with_command_ring();
    let section = Section::new(0);
    let id = section.id;
    Arc::make_mut(&mut app.state.perform.sections).insert(section);
    let request_id = app.section_residency_request.begin();
    let resident = ResidentSection::new(Box::new(PreparedSectionPlaybackSource::new(
        id,
        4.0,
        true,
        Vec::new(),
    )));
    let _ = app.update(Message::SectionResidencyReady {
        request_id,
        section_id: id,
        quantization: SectionLaunchQuantization::Immediate,
        resident,
    });
    drained(&mut sent);
    assert_eq!(app.state.perform.playing_section, None);

    app.refresh_playing_section_after_edit(id);

    assert!(drained(&mut sent)
        .iter()
        .any(|command| matches!(command, EngineCommand::RefreshSection(_))));
}

#[test]
fn a_deleted_section_is_kept_while_capture_runs() {
    use crate::domains::perform::CapturePhase;

    let (mut app, _sent) = app_with_command_ring();
    let section = Section::new(0);
    let id = section.id;
    Arc::make_mut(&mut app.state.perform.sections).insert(section);
    app.state.perform.capture.phase = CapturePhase::Recording;

    let _ = app.update(Message::Perform(PerformMsg::DeleteSection(id)));

    assert!(app.state.perform.capture.deleted_section(id).is_some());
    app.state.perform.capture.cancel();
    assert!(app.state.perform.capture.deleted_section(id).is_none());
}

#[test]
fn a_resident_source_for_a_deleted_section_is_not_queued() {
    let (mut app, mut sent) = app_with_command_ring();
    // The Section was deleted while its resident source was prepared.
    let section_id = SectionId::new();
    let request_id = app.section_residency_request.begin();
    let resident = ResidentSection::new(Box::new(PreparedSectionPlaybackSource::new(
        section_id,
        4.0,
        false,
        Vec::new(),
    )));

    let _ = app.update(Message::SectionResidencyReady {
        request_id,
        section_id,
        quantization: SectionLaunchQuantization::OneBar,
        resident,
    });

    assert!(
        drained(&mut sent).is_empty(),
        "a deleted Section must not be queued into the engine"
    );
    assert_eq!(app.state.status_text, "Section deleted · launch cancelled");
}

#[test]
fn undo_refreshes_the_playing_section_into_the_engine() {
    let (mut app, mut sent) = app_with_command_ring();
    let section = Section::new(0);
    let id = section.id;
    Arc::make_mut(&mut app.state.perform.sections).insert(section);
    app.state.perform.playing_section = Some(id);

    app.push_undo_snapshot(None);
    Arc::make_mut(&mut app.state.perform.sections)
        .by_id_mut(id)
        .expect("section")
        .name = "Renamed".into();
    let _ = app.update(Message::Project(ProjectMsg::Undo));

    assert!(
        drained(&mut sent)
            .iter()
            .any(|command| matches!(command, EngineCommand::RefreshSection(_))),
        "undo must refresh the playing Section's source in the engine"
    );
    assert_eq!(
        app.state
            .perform
            .sections
            .by_id(id)
            .expect("section restored")
            .name,
        "Section 01"
    );
}
