//! Opening a project file of any format, with no interface and no engine.

use std::path::{Path, PathBuf};

use foniq_project::Project;
use foniq_project_file::project_format_v1::{
    detect_project_format, ProjectContainer, ProjectFileFormat,
};

/// What the file was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    /// Foniq's own `.foniq` container.
    Container,
    /// The old single JSON file.
    LegacyJson,
    DawProject,
    LiveSet,
    Midi,
    /// An FL Studio project: only its name and tempo are read.
    FlStudio,
}

impl SourceFormat {
    /// Whether the project came from another program, so it is a new project
    /// that has no file of its own yet.
    pub fn is_foreign(self) -> bool {
        !matches!(self, Self::Container | Self::LegacyJson)
    }
}

/// A project read from a file.
#[derive(Debug)]
pub struct Opened {
    pub project: Project,
    pub format: SourceFormat,
    /// The container that holds the project's media, when the file is one.
    pub container: Option<PathBuf>,
    /// What the import left out, in words for the producer.
    pub notes: Vec<String>,
}

#[derive(Debug)]
pub enum OpenError {
    /// The file could not be read from the disk.
    Io(std::io::Error),
    /// The file was read and is not a project of its format.
    Invalid(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for OpenError {}

fn invalid(error: impl std::fmt::Display) -> OpenError {
    OpenError::Invalid(error.to_string())
}

/// The project in `path`, whatever its format. A damaged file is an error.
pub fn open_project(path: &Path, sample_rate: u32) -> Result<Opened, OpenError> {
    let opened = |project, format, container, notes| Opened {
        project,
        format,
        container,
        notes,
    };
    if foniq_dawproject::is_dawproject(path) {
        let archive = path.to_path_buf();
        let imported = foniq_dawproject::import(path, sample_rate, |name, bytes| {
            foniq_dawproject::stage_imported_audio(&archive, name, bytes)
        })
        .map_err(invalid)?;
        let notes = imported
            .missing_media
            .iter()
            .map(|name| format!("Missing audio left out: {name}"))
            .collect();
        return Ok(opened(
            imported.project,
            SourceFormat::DawProject,
            None,
            notes,
        ));
    }
    if foniq_als::is_als(path) {
        let imported = foniq_als::import(path, sample_rate).map_err(invalid)?;
        let notes = (!imported.skipped.is_empty())
            .then(|| imported.skipped.summary())
            .into_iter()
            .collect();
        return Ok(opened(imported.project, SourceFormat::LiveSet, None, notes));
    }
    if foniq_midi_project::is_midi(path) {
        let project = foniq_midi_project::import(path, sample_rate).map_err(invalid)?;
        return Ok(opened(project, SourceFormat::Midi, None, Vec::new()));
    }
    if foniq_flp::is_flp(path) {
        let bytes = std::fs::read(path).map_err(OpenError::Io)?;
        let name = path.file_stem().map_or_else(
            || "FL Studio project".into(),
            |s| s.to_string_lossy().into_owned(),
        );
        let imported = foniq_flp::import(&bytes, &name, sample_rate).map_err(invalid)?;
        return Ok(opened(
            imported.project,
            SourceFormat::FlStudio,
            None,
            vec!["Only the name and the tempo of the FL Studio project were read.".into()],
        ));
    }
    let format = detect_project_format(path).map_err(|error| match error {
        foniq_project_file::project_format_v1::ProjectFormatError::Io(io) => OpenError::Io(io),
        other => invalid(other),
    })?;
    match format {
        ProjectFileFormat::V1 => {
            let document = ProjectContainer::open(path)
                .and_then(|container| container.load_document())
                .map_err(|error| match error {
                    foniq_project_file::project_format_v1::ProjectFormatError::Io(io) => {
                        OpenError::Io(io)
                    }
                    other => invalid(other),
                })?;
            Ok(opened(
                document.project,
                SourceFormat::Container,
                Some(path.to_path_buf()),
                Vec::new(),
            ))
        }
        ProjectFileFormat::LegacyJson => Project::load_from_file(path)
            .map(|project| opened(project, SourceFormat::LegacyJson, None, Vec::new()))
            .map_err(|error| match error {
                foniq_project::ProjectError::Io(io) => OpenError::Io(io),
                other => invalid(other),
            }),
    }
}
