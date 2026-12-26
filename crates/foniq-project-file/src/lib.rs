//! Foniq's own project file: the `.foniq` container, the policy that
//! migrates older documents, the backups kept beside a project and the
//! extensions the Open dialog offers.
//!
//! What the project is lives in `foniq-project`; the formats of other
//! programs live in their own crates (`foniq-dawproject`, `foniq-als`,
//! `foniq-flp`, `foniq-midi-project`). None of them reaches the engine.

pub mod backup;
mod extension;
pub mod format_policy;
pub mod project_format_v1;

pub use extension::{is_container_path, OPENABLE_PROJECT_EXTENSIONS, PROJECT_EXTENSION};
