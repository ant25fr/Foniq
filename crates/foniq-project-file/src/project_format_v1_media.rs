//! Staging and preparing the media a project file carries.

use super::*;

/// Visits every media source reference in a project: audio clips across
/// Arrange and Sections, plus sampler and drum rack sources across tracks,
/// master, and buses.
pub(super) fn visit_sources_mut(project: &mut Project, visit: &mut dyn FnMut(&mut MediaSourceRef)) {
    for (_, timeline) in project.timelines_mut() {
        for clip in &mut timeline.clips {
            if let Some(source) = &mut clip.source {
                visit(source);
            }
        }
    }
    let tracks = project
        .tracks
        .iter_mut()
        .chain(project.master.iter_mut())
        .chain(project.buses.iter_mut());
    for track in tracks {
        match &mut track.native_instrument {
            Some(InstrumentStateInfo::Sampler { source, zones, .. }) => {
                if let Some(source) = source {
                    visit(source);
                }
                for zone in zones {
                    visit(&mut zone.source);
                }
            }
            Some(InstrumentStateInfo::HybridSynth {
                table: Some(source),
                ..
            }) => visit(source),
            Some(InstrumentStateInfo::DrumRack { pads }) => {
                for pad in pads {
                    if let Some(source) = &mut pad.source {
                        visit(source);
                    }
                }
            }
            _ => {}
        }
        for sample in track.grid_samples_mut() {
            visit(&mut sample.source);
        }
    }
}

/// First Project Media reference that neither an existing container nor the
/// staged bytes can satisfy.
pub(super) fn first_dangling_project_media(
    project: &mut Project,
    staged: &[StagedMedia],
) -> Option<String> {
    let mut dangling = None;
    visit_sources_mut(project, &mut |source| {
        if let MediaSourceRef::ProjectMedia { id, .. } = source {
            if dangling.is_none() && !staged.iter().any(|item| item.id == *id) {
                dangling = Some(id.clone());
            }
        }
    });
    dangling
}

pub fn preserve_generated_media_for_legacy(
    destination: &Path,
    project: &mut Project,
) -> Result<(), ProjectFormatError> {
    let mut result = Ok(());
    visit_sources_mut(project, &mut |source| {
        if result.is_err() {
            return;
        }
        if let MediaSourceRef::StagedProjectMedia {
            staging_path,
            source_path,
            file_name,
            ..
        } = source
        {
            if source_path.is_file() {
                return;
            }
            result = (|| {
                // Generated takes have no durable source to fall back to when JSON strips staging.
                let content = fs::read(&*staging_path)?;
                let folder = destination.with_file_name(format!(
                    "{}.media",
                    destination
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                ));
                fs::create_dir_all(&folder)?;
                let extension = Path::new(file_name)
                    .extension()
                    .and_then(|value| value.to_str())
                    .filter(|value| {
                        value.len() <= 8 && value.chars().all(|c| c.is_ascii_alphanumeric())
                    })
                    .unwrap_or("bin");
                let durable =
                    folder
                        .canonicalize()?
                        .join(format!("{}.{}", hex_sha256(&content), extension));
                fs::write(&durable, content)?;
                *source_path = durable;
                Ok(())
            })();
        }
    });
    result
}

/// Rewrites transient staged references back to durable Source Storage
/// identity for legacy JSON documents, which have no Project Media table. A
/// serialized staging path would dangle as soon as the staging cache is
/// swept, silently dropping the clip on reopen.
pub fn strip_staged_sources(project: &mut Project) {
    visit_sources_mut(project, &mut |source| match source {
        MediaSourceRef::StagedProjectMedia { source_path, .. } => {
            *source = MediaSourceRef::LocalFile {
                path: source_path.clone(),
            };
        }
        MediaSourceRef::StagedRemoteProjectMedia { provenance, .. } => {
            if let MediaProvenance::Remote {
                source_id,
                source_path,
                revision,
                ..
            } = provenance.as_ref()
            {
                *source = MediaSourceRef::DropboxFile {
                    path_lower: source_id.clone(),
                    display_path: source_path.clone(),
                    rev: revision.clone(),
                };
            }
        }
        _ => {}
    });
}

pub(super) fn prepare_project_media(
    project: &mut Project,
    staged_media: &mut Vec<StagedMedia>,
) -> Result<(), ProjectFormatError> {
    for (_, timeline) in project.timelines_mut() {
        for clip in &mut timeline.clips {
            if let Some(source) = &mut clip.source {
                prepare_source(source, staged_media)?;
                clip.file_path = None;
            }
        }
    }
    for track in &mut project.tracks {
        prepare_track_sources(track, staged_media)?;
    }
    if let Some(master) = &mut project.master {
        prepare_track_sources(master, staged_media)?;
    }
    for bus in &mut project.buses {
        prepare_track_sources(bus, staged_media)?;
    }
    Ok(())
}

pub(super) fn prepare_track_sources(
    track: &mut TrackInfo,
    staged_media: &mut Vec<StagedMedia>,
) -> Result<(), ProjectFormatError> {
    match &mut track.native_instrument {
        Some(InstrumentStateInfo::Sampler { source, zones, .. }) => {
            if let Some(source) = source {
                prepare_source(source, staged_media)?;
            }
            for zone in zones {
                prepare_source(&mut zone.source, staged_media)?;
            }
        }
        Some(InstrumentStateInfo::HybridSynth {
            table: Some(source),
            ..
        }) => prepare_source(source, staged_media)?,
        Some(InstrumentStateInfo::DrumRack { pads }) => {
            for pad in pads {
                if let Some(source) = &mut pad.source {
                    prepare_source(source, staged_media)?;
                }
            }
        }
        _ => {}
    }
    for sample in track.grid_samples_mut() {
        prepare_source(&mut sample.source, staged_media)?;
    }
    Ok(())
}

pub(super) fn prepare_source(
    source: &mut MediaSourceRef,
    staged_media: &mut Vec<StagedMedia>,
) -> Result<(), ProjectFormatError> {
    let (path, file_name, provenance) = match source {
        MediaSourceRef::LocalFile { path } => {
            let file_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "project-media".to_string());
            (
                path.clone(),
                file_name,
                Provenance::Local {
                    source_path: path.clone(),
                },
            )
        }
        MediaSourceRef::StagedProjectMedia {
            file_name,
            staging_path,
            source_path,
            ..
        } => (
            staging_path.clone(),
            file_name.clone(),
            Provenance::Local {
                source_path: source_path.clone(),
            },
        ),
        MediaSourceRef::StagedRemoteProjectMedia {
            file_name,
            staging_path,
            provenance,
            ..
        } => (
            staging_path.clone(),
            file_name.clone(),
            project_provenance(provenance),
        ),
        MediaSourceRef::ProjectMedia { .. } | MediaSourceRef::DropboxFile { .. } => return Ok(()),
    };
    let content = match fs::read(&path) {
        Ok(content) => content,
        // Unavailable Local Source Storage keeps its reference: the save
        // preserves the pointer for a later relink instead of aborting or
        // silently dropping the clip. Staged copies must still be readable,
        // because their bytes exist nowhere else.
        Err(_) if matches!(source, MediaSourceRef::LocalFile { .. }) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let id = hex_sha256(&content);
    let retained_provenance = core_provenance(&provenance);
    if !staged_media.iter().any(|item| item.id == id) {
        staged_media.push(StagedMedia {
            id: id.clone(),
            file_name: file_name.clone(),
            path,
            provenance,
        });
    }
    *source = MediaSourceRef::ProjectMedia {
        id,
        file_name,
        provenance: Some(Box::new(retained_provenance)),
    };
    Ok(())
}

pub(super) fn project_provenance(provenance: &MediaProvenance) -> Provenance {
    match provenance {
        MediaProvenance::Local { source_path } => Provenance::Local {
            source_path: source_path.clone(),
        },
        MediaProvenance::Remote {
            provider,
            connection_id,
            connection_name,
            source_id,
            source_path,
            revision,
        } => Provenance::Remote {
            provider: provider.clone(),
            connection_id: connection_id.clone(),
            connection_name: connection_name.clone(),
            source_id: source_id.clone(),
            source_path: source_path.clone(),
            revision: revision.clone(),
        },
    }
}

pub(super) fn core_provenance(provenance: &Provenance) -> MediaProvenance {
    match provenance {
        Provenance::Local { source_path } => MediaProvenance::Local {
            source_path: source_path.clone(),
        },
        Provenance::Remote {
            provider,
            connection_id,
            connection_name,
            source_id,
            source_path,
            revision,
        } => MediaProvenance::Remote {
            provider: provider.clone(),
            connection_id: connection_id.clone(),
            connection_name: connection_name.clone(),
            source_id: source_id.clone(),
            source_path: source_path.clone(),
            revision: revision.clone(),
        },
    }
}

/// Starts a real transaction, overwrites the document and a media row, then
/// terminates the process without running destructors or committing. This is
/// only for the proof's child-process interruption test.
///
/// Exits with 86 once the writes are in flight, or 87 if they could not be set up.
pub fn abort_mid_save(path: impl AsRef<Path>) -> ! {
    match write_interrupted_transaction(path.as_ref()) {
        Ok(()) => std::process::exit(86),
        Err(error) => {
            eprintln!("could not set up the interrupted save: {error}");
            std::process::exit(87)
        }
    }
}

fn write_interrupted_transaction(path: &Path) -> Result<(), rusqlite::Error> {
    let mut connection = Connection::open(path)?;
    configure_connection(&connection)?;
    let transaction = connection.transaction()?;
    transaction.execute(
        "UPDATE project_document SET json = ?1 WHERE singleton = 1",
        [br#"{"interrupted":true}"#.as_slice()],
    )?;
    transaction.execute(
        "UPDATE project_media SET content = zeroblob(byte_len), sha256 = 'interrupted' WHERE rowid = (SELECT MIN(rowid) FROM project_media)",
        [],
    )?;
    // The transaction is deliberately neither committed nor dropped cleanly:
    // the caller terminates the process with it still open.
    std::mem::forget(transaction);
    Ok(())
}

pub(super) fn configure_connection(connection: &Connection) -> Result<(), rusqlite::Error> {
    connection.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL;")?;
    Ok(())
}

pub(super) fn validate_container(connection: &Connection) -> Result<(), ProjectFormatError> {
    let application_id: u32 =
        connection.query_row("PRAGMA application_id", [], |row| row.get(0))?;
    let user_version: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if application_id == APPLICATION_ID && user_version > FORMAT_VERSION {
        return Err(ProjectFormatError::InvalidContainer(format!(
            "this project was saved by a newer FONIQ (container version {user_version}, this \
             version reads up to {FORMAT_VERSION}); update FONIQ to open it. The file has not \
             been changed."
        )));
    }
    if application_id != APPLICATION_ID || user_version != FORMAT_VERSION {
        return Err(ProjectFormatError::InvalidContainer(format!(
            "application_id={application_id:#x}, user_version={user_version}"
        )));
    }
    Ok(())
}

pub(super) fn write_document(
    transaction: &Transaction<'_>,
    document: &ProjectDocumentV1,
) -> Result<(), ProjectFormatError> {
    if !document.supported_version() {
        return Err(ProjectFormatError::InvalidContainer(format!(
            "cannot save document version {} with this Perform layout",
            document.format_version
        )));
    }
    // Whatever revision the in-memory document came with, what is written is
    // what this build writes.
    let mut raw = serde_json::to_value(document)?;
    raw[crate::format_policy::REVISION_KEY] =
        serde_json::Value::from(crate::format_policy::SCHEMA_REVISION);
    transaction.execute(
        "INSERT INTO project_document(singleton, json) VALUES (1, ?1) ON CONFLICT(singleton) DO UPDATE SET json = excluded.json",
        [serde_json::to_vec(&raw)?],
    )?;
    Ok(())
}

pub(super) fn insert_media(
    transaction: &Transaction<'_>,
    entry: &ProjectMediaEntry,
    content: &[u8],
) -> Result<bool, ProjectFormatError> {
    let inserted = transaction.execute(
        "INSERT OR IGNORE INTO project_media(id, file_name, byte_len, sha256, provenance_json, content) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            entry.id,
            entry.file_name,
            entry.byte_len as i64,
            entry.sha256,
            serde_json::to_vec(&entry.provenance)?,
            content
        ],
    )?;
    Ok(inserted == 1)
}

pub(super) fn media_entry(staged: &StagedMedia, content: &[u8]) -> ProjectMediaEntry {
    ProjectMediaEntry {
        id: staged.id.clone(),
        file_name: staged.file_name.clone(),
        byte_len: content.len() as u64,
        sha256: hex_sha256(content),
        provenance: staged.provenance.clone(),
    }
}

pub fn hex_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[path = "project_format_v1_proof.rs"]
mod proof;
pub use proof::representative_document;

pub fn initialize_schema_markers(connection: &Connection) -> Result<(), rusqlite::Error> {
    connection.pragma_update(None, "application_id", i64::from(APPLICATION_ID))?;
    connection.pragma_update(None, "user_version", i64::from(FORMAT_VERSION))?;
    Ok(())
}
