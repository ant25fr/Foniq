//! Global keyboard shortcuts.

//! Split out of app.rs; inherent methods on [`super::App`].

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::browser::BrowserMsg;
use crate::domains::perform::{CaptureMsg, PerformMsg};
use crate::domains::transport::TransportMsg;
use crate::domains::view::ViewMsg;

use crate::message::Message;
use crate::state::GridCommand;

#[derive(Default)]
pub(crate) struct EdgeShortcutState {
    pressed_keys: std::collections::HashSet<String>,
    released_at: std::collections::HashMap<String, std::time::Instant>,
}

impl EdgeShortcutState {
    fn should_dispatch(
        &mut self,
        key_id: &str,
        message: &Message,
        occurred_at: std::time::Instant,
    ) -> bool {
        let edge_triggered = matches!(
            message,
            Message::Arrangement(ArrangementMsg::AddTrack | ArrangementMsg::AddInstrumentTrack)
                | Message::Perform(PerformMsg::Clips(
                    crate::domains::perform::ClipMsg::LaunchRow(_)
                        | crate::domains::perform::ClipMsg::StopTrack(_)
                ))
                | Message::Perform(PerformMsg::Capture(CaptureMsg::Toggle))
                | Message::View(ViewMsg::ZoomToSelection | ViewMsg::ZoomBack)
                | Message::ReplaySelectedBrowserSample
        );
        if !edge_triggered {
            return true;
        }

        let release_gap = self
            .released_at
            .get(key_id)
            .map(|released_at| occurred_at.saturating_duration_since(*released_at));
        let synthetic_repeat =
            release_gap.is_some_and(|gap| gap <= std::time::Duration::from_millis(30));
        let first_press = self.pressed_keys.insert(key_id.to_owned());
        first_press && !synthetic_repeat
    }

    fn release(&mut self, key_id: &str, occurred_at: std::time::Instant) {
        self.pressed_keys.remove(key_id);
        self.released_at.insert(key_id.to_owned(), occurred_at);
    }
}

/// The shortcuts still heard while the Grid editor covers the view. Silencing
/// a stuck note and playing the patch belong to editing it.
pub(super) fn reaches_past_the_grid(action: Option<crate::shortcuts::ShortcutAction>) -> bool {
    use crate::shortcuts::ShortcutAction as A;
    matches!(
        action,
        Some(A::TogglePlayback | A::Undo | A::Redo | A::Save | A::Panic | A::ComputerKeyboard)
    )
}

pub(crate) fn keyboard_input_message(
    event: iced::keyboard::Event,
    status: iced::event::Status,
) -> Option<Message> {
    let should_forward = match &event {
        iced::keyboard::Event::KeyPressed { .. } => status == iced::event::Status::Ignored,
        // A release must clear a press that began before focus moved into a
        // text field. Unpaired releases are harmless in the adapter.
        iced::keyboard::Event::KeyReleased { .. } => true,
        iced::keyboard::Event::ModifiersChanged(modifiers) => {
            status == iced::event::Status::Ignored || !modifiers.shift()
        }
    };
    should_forward.then(|| Message::KeyboardInput {
        event,
        occurred_at: std::time::Instant::now(),
    })
}

fn computer_key_from_physical(
    physical: iced::keyboard::key::Physical,
) -> Option<crate::domains::perform::ComputerKey> {
    use crate::domains::perform::ComputerKey;
    use iced::keyboard::key::Code;

    let iced::keyboard::key::Physical::Code(code) = physical else {
        return None;
    };
    Some(match code {
        Code::Digit0 => ComputerKey::Digit0,
        Code::Digit1 => ComputerKey::Digit1,
        Code::Digit2 => ComputerKey::Digit2,
        Code::Digit3 => ComputerKey::Digit3,
        Code::Digit4 => ComputerKey::Digit4,
        Code::Digit5 => ComputerKey::Digit5,
        Code::Digit6 => ComputerKey::Digit6,
        Code::Digit7 => ComputerKey::Digit7,
        Code::Digit8 => ComputerKey::Digit8,
        Code::Digit9 => ComputerKey::Digit9,
        Code::KeyA => ComputerKey::A,
        Code::KeyB => ComputerKey::B,
        Code::KeyC => ComputerKey::C,
        Code::KeyD => ComputerKey::D,
        Code::KeyE => ComputerKey::E,
        Code::KeyF => ComputerKey::F,
        Code::KeyG => ComputerKey::G,
        Code::KeyH => ComputerKey::H,
        Code::KeyI => ComputerKey::I,
        Code::KeyJ => ComputerKey::J,
        Code::KeyK => ComputerKey::K,
        Code::KeyL => ComputerKey::L,
        Code::KeyM => ComputerKey::M,
        Code::KeyN => ComputerKey::N,
        Code::KeyO => ComputerKey::O,
        Code::KeyP => ComputerKey::P,
        Code::KeyQ => ComputerKey::Q,
        Code::KeyR => ComputerKey::R,
        Code::KeyS => ComputerKey::S,
        Code::KeyT => ComputerKey::T,
        Code::KeyU => ComputerKey::U,
        Code::KeyV => ComputerKey::V,
        Code::KeyW => ComputerKey::W,
        Code::KeyX => ComputerKey::X,
        Code::KeyY => ComputerKey::Y,
        Code::KeyZ => ComputerKey::Z,
        _ => return None,
    })
}

fn runtime_key_id(key: &iced::keyboard::Key) -> String {
    format!("{key:?}")
}

impl super::App {
    /// Whether a dialog covers the project, which keys must not reach.
    pub(super) fn keys_are_covered(&self) -> bool {
        // Settings takes keys itself while a binding waits for one.
        let rebinding = self.state.view.shortcut_capture.is_some()
            || self.state.perform.key_rebind_target.is_some();
        self.state.welcome.open
            || self.state.welcome.naming.is_some()
            || self.state.about_open
            || self.state.missing_files.open
            || (self.state.settings_open && !rebinding)
            || self.confirmation_open()
    }

    /// Whether a question about the project waits for its answer.
    pub(super) fn confirmation_open(&self) -> bool {
        self.state.project.close_confirm_open
            || self
                .state
                .arrangement
                .pending_project_track_deletion
                .is_some()
            || self.state.view.bounce_confirm.is_some()
            || self.state.view.transient_analysis_dialog.is_some()
            || self.state.view.drum_rack_slice_dialog.is_some()
            || self.state.view.midi_file_layout_choice.is_some()
    }

    pub(super) fn handle_keyboard_input(
        &mut self,
        event: iced::keyboard::Event,
        occurred_at: std::time::Instant,
    ) -> iced::Task<Message> {
        use iced::keyboard::key::Named;

        if let iced::keyboard::Event::ModifiersChanged(modifiers) = event {
            self.state.view.held_modifiers = modifiers;
        }
        // The welcome screen, About and the template name keep the project
        // behind them out of reach: only Escape acts. Releases still pass, so
        // nothing held stays down.
        if self.keys_are_covered()
            && matches!(&event, iced::keyboard::Event::KeyPressed { key, .. }
                if *key != iced::keyboard::Key::Named(Named::Escape))
        {
            return iced::Task::none();
        }
        // A focused text field keeps the Escape press, so the release is
        // what discards a signature typed but not entered.
        if matches!(
            event,
            iced::keyboard::Event::KeyReleased {
                key: iced::keyboard::Key::Named(Named::Escape),
                ..
            }
        ) {
            self.state.transport.signature_text = None;
            self.state.cue_marker_name = None;
            if self.state.welcome.naming.take().is_some() {
                return iced::Task::none();
            }
            if self.state.view.editing_track_name.is_some()
                || self.state.view.editing_clip_name.is_some()
                || self.state.view.editing_take_lane.is_some()
                || self.state.view.editing_scene.is_some()
                || self.state.browser.renaming_tag.is_some()
                || self.state.browser.renaming_folder.is_some()
            {
                return self.cancel_rename();
            }
        }
        // Escape drops a header or a device in hand where it was.
        if matches!(
            event,
            iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(Named::Escape),
                ..
            }
        ) && (self.dragged_header.is_some() || self.dragged_device_card.is_some())
        {
            self.dragged_header = None;
            self.dragged_device_card = None;
            return iced::Task::none();
        }
        // While a shortcut is being rebound in Settings → Shortcuts, the next
        // key press becomes the action's new binding; Escape cancels.
        if let Some(action) = self.state.view.shortcut_capture {
            if let iced::keyboard::Event::KeyPressed { key, modifiers, .. } = event {
                if matches!(key, iced::keyboard::Key::Named(Named::Escape)) {
                    self.state.view.shortcut_capture = None;
                } else if let Some(combo) =
                    crate::shortcuts::KeyCombo::from_event(&key, modifiers, ON_MACOS)
                        // A mouse gesture waits for a mouse button.
                        .filter(|_| !action.is_pointer() && !action.is_grid())
                {
                    self.finish_shortcut_capture(action, combo);
                }
            }
            return iced::Task::none();
        }
        // While the quick-add palette is open, Escape/Enter/arrows drive it
        // and every other key goes only to its text field (the other
        // shortcuts are swallowed); Ctrl+P still toggles it closed.
        if self.state.view.quick_add.is_some() {
            if let iced::keyboard::Event::KeyPressed { key, modifiers, .. } = event {
                if let Some(action) = self.shortcuts.action_for(&key, modifiers, ON_MACOS) {
                    if action == crate::shortcuts::ShortcutAction::QuickAdd {
                        return self.update(Message::OpenQuickAdd);
                    }
                }
                return match key {
                    iced::keyboard::Key::Named(Named::Escape) => {
                        self.update(Message::CloseQuickAdd)
                    }
                    iced::keyboard::Key::Named(Named::Enter) => {
                        self.update(Message::QuickAddSubmit)
                    }
                    iced::keyboard::Key::Named(Named::ArrowUp) => {
                        self.update(Message::QuickAddMove(-1))
                    }
                    iced::keyboard::Key::Named(Named::ArrowDown) => {
                        self.update(Message::QuickAddMove(1))
                    }
                    _ => iced::Task::none(),
                };
            }
            // A key held since before the palette opened still lets go.
            if matches!(event, iced::keyboard::Event::KeyReleased { .. })
                && !self.play_computer_keyboard(&event, occurred_at)
            {
                if let Some(Some(message)) = self.step_input_typing(&event) {
                    return self.update(message);
                }
            }
            return iced::Task::none();
        }
        if self.play_computer_keyboard(&event, occurred_at) {
            return iced::Task::none();
        }
        // An editor whose device is gone covers nothing.
        if self.state.grid.open.is_some_and(|target| {
            crate::domains::grid::patch_of(&self.state.project_tracks, target).is_none()
        }) {
            self.state.grid.open = None;
        }
        // The Grid editor covers the view: Escape closes it, and only the
        // transport, undo, saving, Panic and the computer keyboard reach past it.
        if self.state.grid.open.is_some() {
            if let iced::keyboard::Event::KeyPressed {
                ref key, modifiers, ..
            } = event
            {
                // The cable picked on the surface goes with its own key.
                if self.shortcuts.matches_key(
                    crate::shortcuts::ShortcutAction::GridDeleteWire,
                    key,
                    modifiers,
                    ON_MACOS,
                ) {
                    let picked = self.state.grid.selected.filter(|(target, pick)| {
                        crate::domains::grid::patch_of(&self.state.project_tracks, *target)
                            .is_some_and(|patch| pick.exists_in(patch))
                    });
                    self.state.grid.selected = None;
                    return match picked {
                        Some((target, pick)) => self.update(Message::Grid(
                            crate::domains::grid::GridMsg::Edit(target, pick.removal()),
                        )),
                        None => iced::Task::none(),
                    };
                }
                let reaches = *key == iced::keyboard::Key::Named(Named::Escape)
                    || reaches_past_the_grid(self.shortcuts.action_for(key, modifiers, ON_MACOS));
                if !reaches {
                    return iced::Task::none();
                }
            }
        }
        if let iced::keyboard::Event::KeyPressed {
            ref key, modifiers, ..
        } = event
        {
            if let Some(message) = self.step_input_key(key, modifiers) {
                return self.update(message);
            }
        }
        if let Some(typed) = self.step_input_typing(&event) {
            return typed.map_or_else(iced::Task::none, |message| self.update(message));
        }
        if self.state.view.workspace == crate::state::Workspace::Perform {
            if let iced::keyboard::Event::KeyPressed {
                ref key,
                physical_key,
                modifiers,
                ..
            } = event
            {
                let clip_action = if modifiers == iced::keyboard::Modifiers::ALT {
                    computer_key_from_physical(physical_key)
                        .and_then(|key| self.state.perform.input_mapping.position_for(key))
                        .map(|position| {
                            crate::domains::perform::ClipMsg::LaunchRow(
                                self.state.perform.clip_editor.first_row + u32::from(position.row),
                            )
                        })
                } else {
                    None
                };
                if let Some(action) = clip_action {
                    let message = Message::Perform(PerformMsg::Clips(action));
                    if self.edge_shortcuts.should_dispatch(
                        &format!("ClipKey:{}", runtime_key_id(key).to_ascii_lowercase()),
                        &message,
                        occurred_at,
                    ) {
                        return self.update(message);
                    }
                    return iced::Task::none();
                }
                if (modifiers.is_empty() || modifiers == iced::keyboard::Modifiers::SHIFT)
                    && !self.piano_roll_has_selected_notes()
                {
                    let movement = clip_window_movement(
                        key,
                        modifiers,
                        self.state.browser.has_keyboard_focus(),
                    );
                    if let Some((tracks, rows)) = movement {
                        return self.update(Message::Perform(PerformMsg::Clips(
                            crate::domains::perform::ClipMsg::MoveWindow { tracks, rows },
                        )));
                    }
                }
            }
        }
        let (perform_msg, fallback) = match event {
            iced::keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            } => {
                let edge_key_id = runtime_key_id(&key);
                if self.state.perform.key_rebind_target.is_some()
                    && matches!(key, iced::keyboard::Key::Named(Named::Escape))
                {
                    (Some(PerformMsg::CancelKeyRebind), None)
                } else if let Some(computer_key) = computer_key_from_physical(physical_key) {
                    if modifiers.is_empty() || self.state.perform.key_rebind_target.is_some() {
                        (
                            Some(PerformMsg::ComputerKeyPressed {
                                key: computer_key,
                                key_id: runtime_key_id(&key),
                            }),
                            Some((key, modifiers, edge_key_id)),
                        )
                    } else {
                        (None, Some((key, modifiers, edge_key_id)))
                    }
                } else if self.state.perform.key_rebind_target.is_some() {
                    self.state.status_text = "Perform keys must be letters or numbers".into();
                    return iced::Task::none();
                } else {
                    (None, Some((key, modifiers, edge_key_id)))
                }
            }
            iced::keyboard::Event::KeyReleased { key, .. } => {
                self.edge_shortcuts.release(
                    &format!("ClipKey:{}", runtime_key_id(&key).to_ascii_lowercase()),
                    occurred_at,
                );
                let key_id = runtime_key_id(&key);
                self.edge_shortcuts.release(&key_id, occurred_at);
                (Some(PerformMsg::ComputerKeyReleased { key_id }), None)
            }
            iced::keyboard::Event::ModifiersChanged(_) => (None, None),
        };

        if let Some(msg) = perform_msg {
            let project = &self.state.project_tracks;
            let editor = &mut self.state.perform.clip_editor;
            editor.hidden_tracks = project
                .tracks
                .iter()
                .map(|track| track.id)
                .filter(|&id| project.is_folded_away(id))
                .collect();
            // The keys start no further than the columns shown do.
            let last = project.shown_tracks().count().saturating_sub(1);
            editor.first_track = editor.first_track.min(last);
            let ctx = crate::domains::perform::PerformCtx {
                workspace_visible: self.state.view.workspace == crate::state::Workspace::Perform,
                project_tracks: &self.state.project_tracks.tracks,
            };
            let action = {
                let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
                self.state.perform.update(msg, &mut engine, ctx)
            };
            let keyboard_consumed = action.keyboard_consumed;
            let task = self.apply_perform_action(action);
            if keyboard_consumed {
                return task;
            }
        }

        fallback
            .and_then(|(key, modifiers, key_id)| {
                let message = if self.state.view.workspace == crate::state::Workspace::Perform {
                    perform_workspace_key_handler(&key, modifiers)
                } else {
                    None
                }
                .or_else(|| global_key_handler(key, modifiers, &self.shortcuts))?;
                self.edge_shortcuts
                    .should_dispatch(&key_id, &message, occurred_at)
                    .then(|| self.after_selected_track(message))
            })
            .map_or_else(iced::Task::none, iced::Task::done)
    }

    /// The add-track shortcut places the track below the selected one, as
    /// Live does; Perform and a selected master keep it at the bottom.
    pub(super) fn after_selected_track(&self, message: Message) -> Message {
        let midi = match message {
            Message::Arrangement(ArrangementMsg::AddTrack) => false,
            Message::Arrangement(ArrangementMsg::AddInstrumentTrack) => true,
            _ => return message,
        };
        if self.state.view.workspace == crate::state::Workspace::Perform {
            return message;
        }
        let project = &self.state.project_tracks;
        let Some(selected) = self
            .state
            .arrangement
            .selected_track
            .filter(|&id| project.sender(id).is_some())
        else {
            return message;
        };
        // A track inside a folded group would hide the new one: it goes after
        // the outermost folded group instead.
        let after = project
            .ancestors(selected)
            .into_iter()
            .rfind(|group| {
                project
                    .buses
                    .iter()
                    .any(|bus| bus.id == *group && bus.folded)
            })
            .unwrap_or(selected);
        Message::Arrangement(ArrangementMsg::InsertTrack { after, midi })
    }
}

fn clip_window_movement(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
    browser_focused: bool,
) -> Option<(i32, i32)> {
    use iced::keyboard::{key::Named, Key, Modifiers};
    if browser_focused || !(modifiers.is_empty() || modifiers == Modifiers::SHIFT) {
        return None;
    }
    let amount = if modifiers.shift() { 4 } else { 1 };
    match key {
        Key::Named(Named::ArrowLeft) => Some((-amount, 0)),
        Key::Named(Named::ArrowRight) => Some((amount, 0)),
        Key::Named(Named::ArrowUp) => Some((0, -amount)),
        Key::Named(Named::ArrowDown) => Some((0, amount)),
        _ => None,
    }
}

fn perform_workspace_key_handler(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<Message> {
    use iced::keyboard::key::Named;

    if !modifiers.is_empty() {
        return None;
    }
    match key {
        iced::keyboard::Key::Named(Named::F4) => Some(Message::Perform(PerformMsg::ToggleRecord)),
        iced::keyboard::Key::Named(Named::F5) => {
            Some(Message::Perform(PerformMsg::Capture(CaptureMsg::Toggle)))
        }
        _ => None,
    }
}

/// Whether the platform's command modifier is held: Cmd on macOS, Ctrl
/// everywhere else.
///
/// The platform is a parameter rather than a `cfg!` read inside the body so
/// that both behaviours are testable from any host. `Modifiers::command()`
/// resolves at compile time, so a macOS-only regression is invisible to a
/// Linux test run.
pub(crate) fn command_held(modifiers: iced::keyboard::Modifiers, on_macos: bool) -> bool {
    if on_macos {
        modifiers.logo()
    } else {
        modifiers.control()
    }
}

/// Compile-time host platform, passed to [`command_held`] in production.
pub(crate) const ON_MACOS: bool = cfg!(target_os = "macos");

pub(crate) fn global_key_handler(
    key: iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
    shortcuts: &crate::shortcuts::Shortcuts,
) -> Option<Message> {
    use iced::keyboard::key::Named;

    // Customizable shortcuts first: the map holds the defaults too, so any
    // key an action binds — default or rebound in Settings → Shortcuts —
    // routes through it and the hardcoded blocks below never see it.
    if let Some(action) = shortcuts.action_for(&key, modifiers, ON_MACOS) {
        return Some(action.message());
    }

    // Shift+Space continues playback from the stop position; plain Space
    // is the rebindable TogglePlayback action above.
    if matches!(key, iced::keyboard::Key::Named(Named::Space)) && modifiers.shift() {
        return Some(Message::Transport(TransportMsg::ContinuePlayback));
    }

    if modifiers.is_empty() && matches!(key, iced::keyboard::Key::Named(Named::Home)) {
        return Some(Message::Transport(TransportMsg::SeekToBeat(0.0)));
    }

    // Escape: the router stops Audition first, then falls back to cancel editing.
    if matches!(key, iced::keyboard::Key::Named(Named::Escape)) {
        return Some(Message::EscapePressed);
    }

    // Plain Up/Down moves the Active Source Entry through Browser Results
    // and Right auditions it again. Text inputs consume these before the
    // global ignored-event subscription.
    if modifiers.is_empty() {
        match key {
            iced::keyboard::Key::Named(Named::ArrowUp) => {
                return Some(Message::SelectAdjacentBrowserResult(-1));
            }
            iced::keyboard::Key::Named(Named::ArrowDown) => {
                return Some(Message::SelectAdjacentBrowserResult(1));
            }
            iced::keyboard::Key::Named(Named::ArrowRight) => {
                return Some(Message::ReplaySelectedBrowserSample);
            }
            _ => {}
        }
    }

    // Enter: the focused Browser selection always means Arrangement Import.
    // Text inputs capture Enter before this global ignored-event subscription.
    if !modifiers.control()
        && !modifiers.alt()
        && !modifiers.shift()
        && !modifiers.logo()
        && matches!(key, iced::keyboard::Key::Named(Named::Enter))
    {
        return Some(Message::ImportSelectedBrowserSampleToArrangement);
    }

    // Alt+Left / Alt+Right: resize the Browser without permanent header chrome.
    if modifiers.alt() && !modifiers.control() && !modifiers.shift() && !modifiers.logo() {
        match key {
            iced::keyboard::Key::Named(Named::ArrowLeft) => {
                return Some(Message::Browser(BrowserMsg::NudgeDockWidth(-40.0)));
            }
            iced::keyboard::Key::Named(Named::ArrowRight) => {
                return Some(Message::Browser(BrowserMsg::NudgeDockWidth(40.0)));
            }
            _ => {}
        }
    }

    if command_held(modifiers, ON_MACOS) {
        if let iced::keyboard::Key::Character(ref c) = key {
            let grid_command = match c.as_str() {
                "1" => Some(GridCommand::Narrow),
                "2" => Some(GridCommand::Widen),
                "3" => Some(GridCommand::ToggleTriplet),
                "4" => Some(GridCommand::ToggleSnap),
                "5" => Some(GridCommand::ToggleAdaptive),
                _ => None,
            };
            if let Some(command) = grid_command {
                return Some(Message::GridShortcutPressed(command));
            }
        }
    }

    // Grid commands share the command modifier with the rebindable
    // editing shortcuts above (they are not rebindable).
    if command_held(modifiers, ON_MACOS) {
        if let iced::keyboard::Key::Character(ref c) = key {
            let grid_command = match c.as_str() {
                "1" => Some(GridCommand::Narrow),
                "2" => Some(GridCommand::Widen),
                "3" => Some(GridCommand::ToggleTriplet),
                "4" => Some(GridCommand::ToggleSnap),
                "5" => Some(GridCommand::ToggleAdaptive),
                _ => None,
            };
            if let Some(command) = grid_command {
                return Some(Message::GridShortcutPressed(command));
            }
        }
    }

    None
}

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod tests;

#[cfg(test)]
mod clip_browser_focus_tests {
    use super::*;
    use iced::keyboard::{key::Named, Key, Modifiers};

    #[test]
    fn browser_focus_keeps_arrow_audition_ahead_of_clip_navigation() {
        for (key, direction) in [(Named::ArrowUp, -1), (Named::ArrowDown, 1)] {
            let key = Key::Named(key);
            assert_eq!(clip_window_movement(&key, Modifiers::empty(), true), None);
            assert!(matches!(gkh(key.clone(), Modifiers::empty()),
                Some(Message::SelectAdjacentBrowserResult(value)) if value == direction));
            assert_eq!(
                clip_window_movement(&key, Modifiers::empty(), false),
                Some((0, i32::from(direction)))
            );
        }
        assert_eq!(
            clip_window_movement(&Key::Named(Named::ArrowRight), Modifiers::SHIFT, false),
            Some((4, 0))
        );
        let right = Key::Named(Named::ArrowRight);
        assert_eq!(clip_window_movement(&right, Modifiers::empty(), true), None);
        assert!(matches!(
            gkh(right, Modifiers::empty()),
            Some(Message::ReplaySelectedBrowserSample)
        ));
    }
}

#[cfg(test)]
mod clip_editor_note_key_tests {
    use crate::domains::perform::{ClipMsg, PerformMsg};
    use crate::domains::piano_roll::PianoRollMsg;
    use crate::message::Message;
    use crate::state::{DetailPanelTab, Workspace};
    use foniq_core::id::TrackId;
    use iced::keyboard::key::{Code, Named, Physical};
    use iced::keyboard::{Event, Key, Location, Modifiers};
    use std::sync::Arc;

    fn down() -> Event {
        Event::KeyPressed {
            key: Key::Named(Named::ArrowDown),
            modified_key: Key::Named(Named::ArrowDown),
            physical_key: Physical::Code(Code::ArrowDown),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
        }
    }

    #[test]
    fn arrows_move_the_clip_editors_selected_notes_rather_than_the_launcher() {
        let mut app = super::super::test_support::app();
        app.state.view.workspace = Workspace::Perform;
        app.state.view.detail_panel_tab = DetailPanelTab::Clip;
        let track = TrackId::new();
        let mut project_track = crate::state::ProjectTrack::new(track, "Keys".into(), 0);
        project_track.kind = foniq_core::midi::TrackKind::Midi;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(project_track);
        let _ = app.update(Message::Perform(PerformMsg::Clips(ClipMsg::CreateMidi {
            track_id: track,
            row: 0,
        })));
        let clip = app
            .state
            .perform
            .clip_editor
            .selected
            .expect("a new clip opens");
        let _ = app.update(Message::PianoRoll(PianoRollMsg::AddNote {
            track_id: track,
            clip_id: clip,
            pitch: 60,
            start_beat: 0.0,
            duration_beats: 1.0,
        }));
        let _ = app.update(Message::PianoRoll(PianoRollMsg::SelectNote(
            track,
            clip,
            Some(0),
            false,
        )));
        assert!(app.visible_piano_roll_clip().is_some());

        let _ = app.handle_keyboard_input(down(), std::time::Instant::now());
        assert_eq!(
            app.state.perform.clip_editor.first_row, 0,
            "with notes selected, the arrows are the clip editor's"
        );

        let _ = app.update(Message::PianoRoll(PianoRollMsg::SelectNote(
            track, clip, None, false,
        )));
        let _ = app.handle_keyboard_input(down(), std::time::Instant::now());
        assert_eq!(
            app.state.perform.clip_editor.first_row, 1,
            "with none selected, the arrows still move the launcher"
        );
    }
}

/// Test shim: route through the default shortcut map.
#[cfg(test)]
fn gkh(key: iced::keyboard::Key, modifiers: iced::keyboard::Modifiers) -> Option<Message> {
    global_key_handler(key, modifiers, &crate::shortcuts::Shortcuts::default())
}
