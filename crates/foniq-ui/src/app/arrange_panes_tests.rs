//! The buttons beside the help that choose what sits under Arrange.

use super::*;
use crate::state::{ArrangeLowerPane, Workspace};

fn press(app: &mut App, pane: ArrangeLowerPane) {
    let _ = app.update(Message::View(ViewMsg::ToggleArrangeLower(pane)));
}

#[test]
fn the_rack_and_the_mixer_take_turns_under_arrange_or_leave_it_alone() {
    let mut app = super::test_support::app();
    app.state.view.workspace = Workspace::Arrange;
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Detail);

    press(&mut app, ArrangeLowerPane::Mixer);
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Mixer);
    let _ = app.view();

    press(&mut app, ArrangeLowerPane::Mixer);
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Hidden);
    let _ = app.view();

    press(&mut app, ArrangeLowerPane::Detail);
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Detail);
    press(&mut app, ArrangeLowerPane::Detail);
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Hidden);

    // Mix and Perform keep their detail card.
    app.state.view.workspace = Workspace::Mix;
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Detail);
    let _ = app.view();
}

#[test]
fn the_choice_is_kept_with_the_interface_settings() {
    let settings = crate::ui_settings::UiSettings {
        arrange_lower: ArrangeLowerPane::Hidden,
        ..Default::default()
    };
    let text = serde_json::to_string(&settings).unwrap();
    let back: crate::ui_settings::UiSettings = serde_json::from_str(&text).unwrap();
    assert_eq!(back.arrange_lower, ArrangeLowerPane::Hidden);
    // An older file has no such field: the detail card shows.
    let older: crate::ui_settings::UiSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(older.arrange_lower, ArrangeLowerPane::Detail);
}

#[test]
fn a_double_click_on_a_clip_brings_back_its_editor() {
    let mut app = super::test_support::app();
    app.state.view.workspace = Workspace::Arrange;
    for pane in [ArrangeLowerPane::Mixer, ArrangeLowerPane::Detail] {
        press(&mut app, pane);
        press(&mut app, pane);
    }
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Hidden);
    app.state.view.detail_panel_tab = crate::state::DetailPanelTab::Devices;
    let _ = app.update(Message::View(ViewMsg::ShowClipEditor));
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Detail);
    assert_eq!(
        app.state.view.detail_panel_tab,
        crate::state::DetailPanelTab::Clip
    );
    press(&mut app, ArrangeLowerPane::Mixer);
    let _ = app.update(Message::View(ViewMsg::ShowClipEditor));
    assert_eq!(app.arrange_lower_pane(), ArrangeLowerPane::Detail);
}
