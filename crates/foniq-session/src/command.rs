//! The commands the undo history answers, as data.

use serde::{Deserialize, Serialize};

/// A step through the history. JSON form: `{"command": "undo"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum HistoryCommand {
    Undo,
    Redo,
}

/// What a command did. `Restored` carries the snapshot the caller puts back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryOutcome<S> {
    /// The state to restore. The state it replaces is on the other stack.
    Restored(S),
    /// The stack asked for is empty.
    NothingToDo,
    /// A transaction is open: it ends first, so no step is half taken.
    Busy,
}

/// A command read from JSON, or why it was refused. Never panics.
pub fn parse_command(json: &str) -> Result<HistoryCommand, String> {
    serde_json::from_str(json).map_err(|error| format!("not a history command: {error}"))
}
