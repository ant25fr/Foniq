use foniq_core::id::TrackId;

use crate::domains::view::ViewMsg;
use crate::message::Message;
use crate::state::{TakeAudition, Workspace};

#[test]
fn leaving_arrange_stops_the_take_being_heard() {
    let mut app = super::test_support::app();
    for (workspace, heard) in [
        (Workspace::Arrange, true),
        (Workspace::Mix, false),
        (Workspace::Perform, false),
    ] {
        app.state.arrangement.editor.auditioned_take = Some(TakeAudition {
            track_id: TrackId::new(),
            lane: 1,
            clips: Vec::new(),
        });
        let _ = app.update(Message::View(ViewMsg::SwitchWorkspace(workspace)));
        assert_eq!(
            app.state.arrangement.editor.auditioned_take.is_some(),
            heard
        );
    }
}
