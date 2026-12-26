//! The session of an open project: what the producer's edits leave behind
//! and what an agent or a script can ask of it, with nothing drawn.
//!
//! Taken out of `foniq-ui`: the undo history and its commands, the reader
//! that opens a project in any of the formats, and the project commands
//! (`ProjectCommand`) a script, an agent or the `foniq-cli` binary sends. The history holds snapshots of any type `S`, so this crate does
//! not know what a project is made of; the interface says it (`ProjectSnapshot`).
//!
//! Commands are plain data with a JSON form, `{"command": "undo"}`, so the
//! same step can be taken from a button, a shortcut or an external agent.

mod command;
mod history;
mod live_session;
pub mod player;
pub mod project_command;
mod reader;
pub mod transport;

pub use command::{parse_command, HistoryCommand, HistoryOutcome};
pub use history::{UndoGestureId, UndoHistory};
pub use live_session::{LiveReply, LiveSession};
pub use project_command::{CommandError, ProjectCommand, ProjectSession, Reply};
pub use reader::{open_project, OpenError, Opened, SourceFormat};
pub use transport::{Transport, TransportCommand, TransportError, TransportState};

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod live_session_tests;
#[cfg(test)]
mod project_command_tests;
#[cfg(test)]
mod reader_tests;
#[cfg(test)]
mod transport_tests;
