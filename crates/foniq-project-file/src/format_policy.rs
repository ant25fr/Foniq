//! The compatibility promise of the project format, and the migrations that
//! keep it. The rules are written out in `docs/PROJECT_FORMAT.md`.
//!
//! A project document carries a `schema_revision`. A file that has none was
//! written by FONIQ 1.2.0 or before, and counts as revision 0, the baseline.
//! Opening a document runs every migration from its revision up to
//! [`SCHEMA_REVISION`], on the JSON before it becomes a `Project`, so a
//! migration can rename or move fields the current types no longer know.
//!
//! A document from a newer revision is refused, never read halfway: reading
//! it with older types and saving would drop what they do not know.

use serde_json::Value;

/// The revision this build writes. Raising it needs a migration from the
/// previous one in [`MIGRATIONS`] and a fixture in `tests/compat/`.
pub const SCHEMA_REVISION: u32 = 1;

/// The key the revision is stored under in the document.
pub const REVISION_KEY: &str = "schema_revision";

/// One step: turns a document of revision `from` into one of `from + 1`.
pub struct Migration {
    pub from: u32,
    pub apply: fn(&mut Value) -> Result<(), String>,
}

/// Every migration, in order. Revision 0 to 1 rewrites nothing: revision 1 only
/// gives a name to what 1.2.0 already wrote.
pub const MIGRATIONS: &[Migration] = &[Migration {
    from: 0,
    apply: baseline_to_first_revision,
}];

fn baseline_to_first_revision(_document: &mut Value) -> Result<(), String> {
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationError {
    /// The document was saved by a newer FONIQ. The file is left untouched.
    TooNew { found: u32, supported: u32 },
    /// The document is not a JSON object, or its revision is not a number.
    Malformed(String),
    /// No migration leads out of this revision.
    MissingStep { from: u32 },
    /// A migration refused the document.
    Failed { from: u32, message: String },
}

impl std::fmt::Display for MigrationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooNew { found, supported } => write!(
                f,
                "this project was saved by a newer FONIQ (project revision {found}, this \
                 version reads up to {supported}); update FONIQ to open it. The file has not \
                 been changed."
            ),
            Self::Malformed(message) => write!(f, "project document is malformed: {message}"),
            Self::MissingStep { from } => {
                write!(f, "no migration leads out of project revision {from}")
            }
            Self::Failed { from, message } => write!(
                f,
                "migrating the project from revision {from} failed: {message}. The file has \
                 not been changed."
            ),
        }
    }
}

impl std::error::Error for MigrationError {}

/// What a migration did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Migrated {
    pub from_revision: u32,
    pub to_revision: u32,
}

impl Migrated {
    /// Whether the document was older than this build writes. Saving it writes
    /// the new revision, so the app keeps the previous file as a backup first.
    pub fn was_upgraded(&self) -> bool {
        self.from_revision != self.to_revision
    }
}

/// Brings `document` up to [`SCHEMA_REVISION`]. On an error `document` is left
/// as it was.
pub fn migrate_document(document: &mut Value) -> Result<Migrated, MigrationError> {
    migrate_with(MIGRATIONS, SCHEMA_REVISION, document)
}

/// The revision a document says it is, with a missing one read as the baseline.
pub fn revision_of(document: &Value) -> Result<u32, MigrationError> {
    let object = document
        .as_object()
        .ok_or_else(|| MigrationError::Malformed("not a JSON object".into()))?;
    match object.get(REVISION_KEY) {
        None => Ok(0),
        Some(value) => value
            .as_u64()
            .and_then(|revision| u32::try_from(revision).ok())
            .ok_or_else(|| {
                MigrationError::Malformed(format!("{REVISION_KEY} is not a revision number"))
            }),
    }
}

fn migrate_with(
    steps: &[Migration],
    target: u32,
    document: &mut Value,
) -> Result<Migrated, MigrationError> {
    let from_revision = revision_of(document)?;
    if from_revision > target {
        return Err(MigrationError::TooNew {
            found: from_revision,
            supported: target,
        });
    }
    // Worked on a copy, so a step that fails leaves the caller's document whole.
    let mut working = document.clone();
    let mut revision = from_revision;
    while revision < target {
        let step = steps
            .iter()
            .find(|step| step.from == revision)
            .ok_or(MigrationError::MissingStep { from: revision })?;
        (step.apply)(&mut working).map_err(|message| MigrationError::Failed {
            from: revision,
            message,
        })?;
        revision += 1;
    }
    working[REVISION_KEY] = Value::from(target);
    *document = working;
    Ok(Migrated {
        from_revision,
        to_revision: target,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rename_title_to_name(document: &mut Value) -> Result<(), String> {
        let project = document["project"]
            .as_object_mut()
            .ok_or("no project object")?;
        let title = project.remove("title").ok_or("no title")?;
        project.insert("name".into(), title);
        Ok(())
    }

    fn add_flag(document: &mut Value) -> Result<(), String> {
        document["project"]["flag"] = json!(true);
        Ok(())
    }

    fn refuse(_document: &mut Value) -> Result<(), String> {
        Err("cannot".into())
    }

    const CHAIN: &[Migration] = &[
        Migration {
            from: 0,
            apply: rename_title_to_name,
        },
        Migration {
            from: 1,
            apply: add_flag,
        },
    ];

    #[test]
    fn a_document_without_a_revision_is_the_baseline() {
        assert_eq!(revision_of(&json!({})), Ok(0));
        assert_eq!(revision_of(&json!({ "schema_revision": 3 })), Ok(3));
    }

    #[test]
    fn a_malformed_revision_is_refused() {
        assert!(matches!(
            revision_of(&json!({ "schema_revision": "one" })),
            Err(MigrationError::Malformed(_))
        ));
        assert!(matches!(
            revision_of(&json!({ "schema_revision": -1 })),
            Err(MigrationError::Malformed(_))
        ));
        assert!(matches!(
            revision_of(&json!([1, 2])),
            Err(MigrationError::Malformed(_))
        ));
    }

    #[test]
    fn steps_run_in_order_from_the_documents_revision() {
        let mut document = json!({ "project": { "title": "Song" } });
        let done = migrate_with(CHAIN, 2, &mut document).unwrap();
        assert_eq!((done.from_revision, done.to_revision), (0, 2));
        assert!(done.was_upgraded());
        assert_eq!(document["project"]["name"], "Song");
        assert_eq!(document["project"]["flag"], true);
        assert!(document["project"].get("title").is_none());
        assert_eq!(document["schema_revision"], 2);

        let mut later = json!({ "schema_revision": 1, "project": { "name": "Song" } });
        migrate_with(CHAIN, 2, &mut later).unwrap();
        assert_eq!(
            later["project"]["name"], "Song",
            "step 0 must not run again"
        );
        assert_eq!(later["project"]["flag"], true);
    }

    #[test]
    fn a_current_document_is_left_alone() {
        let mut document = json!({ "schema_revision": 2, "project": { "name": "Song" } });
        let before = document.clone();
        let done = migrate_with(CHAIN, 2, &mut document).unwrap();
        assert!(!done.was_upgraded());
        assert_eq!(document, before);
    }

    #[test]
    fn a_newer_document_is_refused_and_untouched() {
        let mut document = json!({ "schema_revision": 3, "project": { "name": "Song" } });
        let before = document.clone();
        assert_eq!(
            migrate_with(CHAIN, 2, &mut document),
            Err(MigrationError::TooNew {
                found: 3,
                supported: 2
            })
        );
        assert_eq!(document, before);
    }

    #[test]
    fn a_failing_step_leaves_the_document_as_it_was() {
        let steps = [
            Migration {
                from: 0,
                apply: add_flag,
            },
            Migration {
                from: 1,
                apply: refuse,
            },
        ];
        let mut document = json!({ "project": { "name": "Song" } });
        let before = document.clone();
        assert_eq!(
            migrate_with(&steps, 2, &mut document),
            Err(MigrationError::Failed {
                from: 1,
                message: "cannot".into()
            })
        );
        assert_eq!(document, before, "the flag added by step 0 must not leak");
    }

    #[test]
    fn a_gap_in_the_chain_is_an_error_not_a_skip() {
        let steps = [Migration {
            from: 1,
            apply: add_flag,
        }];
        let mut document = json!({ "project": {} });
        assert_eq!(
            migrate_with(&steps, 2, &mut document),
            Err(MigrationError::MissingStep { from: 0 })
        );
    }

    #[test]
    fn the_shipped_chain_reaches_the_current_revision_without_gaps() {
        for revision in 0..SCHEMA_REVISION {
            assert!(
                MIGRATIONS.iter().any(|step| step.from == revision),
                "no migration out of revision {revision}"
            );
        }
        let mut baseline = json!({ "format_version": 1, "project": {}, "project_media": [] });
        let done = migrate_document(&mut baseline).unwrap();
        assert_eq!(done.to_revision, SCHEMA_REVISION);
        assert_eq!(baseline[REVISION_KEY], SCHEMA_REVISION);
    }
}
