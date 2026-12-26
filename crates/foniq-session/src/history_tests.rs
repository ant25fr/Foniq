use crate::{parse_command, HistoryCommand, HistoryOutcome, UndoGestureId, UndoHistory};

fn history_of(states: &[i32]) -> UndoHistory<i32> {
    let mut history = UndoHistory::default();
    for state in states {
        history.push_edit(*state, None);
    }
    history
}

#[test]
fn undo_then_redo_walks_the_states_back_and_forth() {
    // States 1, 2 were left behind by edits; the state now is 3.
    let mut history = history_of(&[1, 2]);
    assert_eq!(
        history.run(HistoryCommand::Undo, 3),
        HistoryOutcome::Restored(2)
    );
    assert_eq!(
        history.run(HistoryCommand::Undo, 2),
        HistoryOutcome::Restored(1)
    );
    assert_eq!(
        history.run(HistoryCommand::Undo, 1),
        HistoryOutcome::NothingToDo
    );
    assert_eq!(
        history.run(HistoryCommand::Redo, 1),
        HistoryOutcome::Restored(2)
    );
    assert_eq!(
        history.run(HistoryCommand::Redo, 2),
        HistoryOutcome::Restored(3)
    );
    assert_eq!(
        history.run(HistoryCommand::Redo, 3),
        HistoryOutcome::NothingToDo
    );
}

#[test]
fn a_new_edit_ends_the_redo_branch() {
    let mut history = history_of(&[1]);
    history.run(HistoryCommand::Undo, 2);
    assert!(history.can_redo());
    history.push_edit(1, None);
    assert!(!history.can_redo());
}

#[test]
fn the_history_is_bounded() {
    let mut history = UndoHistory::default();
    for state in 0..250 {
        history.push_edit(state, None);
    }
    assert_eq!(history.undo.len(), UndoHistory::<i32>::CAPACITY);
    assert_eq!(history.undo.front(), Some(&150));
}

#[test]
fn a_gesture_leaves_one_step() {
    let mut history = UndoHistory::default();
    let gesture = UndoGestureId::new();
    for state in 0..10 {
        history.push_edit(state, Some(gesture));
    }
    assert_eq!(history.undo.len(), 1);
    assert_eq!(history.revert_gesture(gesture), Some(0));
    assert!(history.is_reverted(gesture));
    assert!(!history.can_redo());
}

#[test]
fn an_open_transaction_makes_undo_wait_and_commits_as_one_step() {
    let mut history = history_of(&[1]);
    assert!(history.begin_transaction(10, false));
    assert!(!history.begin_transaction(11, false));
    history.push_edit(12, None);
    history.push_edit(13, None);
    assert_eq!(history.run(HistoryCommand::Undo, 14), HistoryOutcome::Busy);
    assert!(history.commit_transaction());
    assert_eq!(history.undo.len(), 2);
    assert_eq!(history.undo.back(), Some(&10));
}

#[test]
fn an_abandoned_transaction_gives_back_its_state_and_leaves_the_history() {
    let mut history = history_of(&[1]);
    history.begin_transaction(10, true);
    history.push_edit(12, None);
    assert_eq!(history.abandon_transaction(), Some((10, true)));
    assert_eq!(history.undo.len(), 1);
    assert!(!history.commit_transaction());
}

#[test]
fn commands_have_a_json_form() {
    assert_eq!(
        parse_command(r#"{"command":"undo"}"#),
        Ok(HistoryCommand::Undo)
    );
    assert_eq!(
        parse_command(r#"{"command":"redo"}"#),
        Ok(HistoryCommand::Redo)
    );
    assert_eq!(
        serde_json::to_string(&HistoryCommand::Undo).ok().as_deref(),
        Some(r#"{"command":"undo"}"#)
    );
}

#[test]
fn a_bad_command_is_refused_not_a_panic() {
    for text in [
        "",
        "{}",
        "null",
        r#"{"command":"explode"}"#,
        r#"{"command":7}"#,
        "\u{0}",
    ] {
        assert!(parse_command(text).is_err(), "{text:?}");
    }
}
