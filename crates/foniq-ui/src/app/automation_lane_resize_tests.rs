//! An automation lane resized by the bottom edge of its header.

use foniq_core::id::LaneId;

use super::*;
use crate::domains::automation::{AutomationMsg, LANE_HEIGHT_MAX, LANE_HEIGHT_MIN};
use crate::domains::view::ViewMsg;

#[test]
fn dragging_a_lane_headers_edge_resizes_that_lane_until_released() {
    let mut app = super::test_support::app();
    let (lane, other) = (LaneId::new(), LaneId::new());
    let start = app.state.automation_ui.lane_height(lane);
    let moved = |app: &mut App, y| {
        let _ = app.update(Message::View(ViewMsg::CursorMoved(40.0, y)));
    };

    let _ = app.update(Message::Automation(AutomationMsg::BeginLaneResize {
        lane_id: lane,
        y: 300.0,
    }));
    moved(&mut app, 360.0);
    assert_eq!(app.state.automation_ui.lane_height(lane), start + 60.0);
    moved(&mut app, 2_000.0);
    assert_eq!(app.state.automation_ui.lane_height(lane), LANE_HEIGHT_MAX);
    moved(&mut app, -500.0);
    assert_eq!(app.state.automation_ui.lane_height(lane), LANE_HEIGHT_MIN);
    moved(&mut app, 320.0);

    let _ = app.update(Message::View(ViewMsg::MouseReleased));
    moved(&mut app, 500.0);

    assert_eq!(app.state.automation_ui.lane_height(lane), start + 20.0);
    assert_eq!(app.state.automation_ui.lane_height(other), start);
    assert!(app.state.automation_ui.resizing().is_none());
    // A height is a way of looking: the project has nothing to save.
    assert!(!app.state.project.dirty);
}
