//! The ONNX model the user may give Separate Stems, and what FONIQ read of
//! it. Until a runtime runs it, the built-in separation does the work; the
//! model is chosen, kept between sessions and checked here.

use std::path::{Path, PathBuf};

use foniq_dsp::onnx_model::{OnnxModel, Separator};

#[derive(Debug, Clone)]
pub enum StemModelMsg {
    Choose,
    Chosen(Option<PathBuf>),
    Read(PathBuf, Box<Result<OnnxModel, String>>),
    Clear,
}

#[derive(Debug, Clone, Default)]
pub struct StemModelState {
    /// The model file, kept in the settings.
    pub path: Option<PathBuf>,
    /// What reading it found, once read.
    pub read: Option<Result<OnnxModel, String>>,
    pub reading: bool,
}

impl StemModelState {
    /// The model's file name, for messages.
    pub fn name(&self) -> Option<String> {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
    }

    /// Whether the chosen model has the shape of a separator FONIQ could
    /// feed.
    pub fn usable(&self) -> bool {
        matches!(
            self.read
                .as_ref()
                .map(|read| read.as_ref().map(OnnxModel::separator)),
            Some(Ok(Separator::Waveform { .. }))
        )
    }

    /// One line on the model: what it separates into, or what is wrong.
    pub fn summary(&self) -> String {
        if self.path.is_none() {
            return "No model: Separate Stems uses the built-in separation (no AI).".into();
        }
        if self.reading {
            return "Reading the model…".into();
        }
        match &self.read {
            None => String::new(),
            Some(Err(error)) => error.clone(),
            Some(Ok(model)) => match model.separator() {
                Separator::Waveform {
                    stems,
                    channels,
                    segment,
                } => {
                    let channels = match channels {
                        Some(1) => "mono",
                        Some(_) => "stereo",
                        None => "any channels",
                    };
                    let segment = segment.map_or("any length".to_string(), |samples| {
                        format!("{samples} samples a run")
                    });
                    let stems =
                        stems.map_or_else(|| "stem".to_string(), |stems| format!("{stems}-stem"));
                    format!(
                        "A {stems} separator ({channels}, {segment}; {}, opset {}). \
                         Separate Stems runs it in foniq-stem-worker, and falls back on \
                         the built-in separation if it cannot.",
                        if model.producer.is_empty() {
                            "unknown exporter"
                        } else {
                            model.producer.as_str()
                        },
                        model
                            .opset
                            .map_or("?".to_string(), |opset| opset.to_string()),
                    )
                }
                Separator::Unsupported(why) => {
                    format!("FONIQ could not feed this model: {why}.")
                }
            },
        }
    }
}

/// Reads `path` away from the interface.
pub async fn read(path: PathBuf) -> (PathBuf, Box<Result<OnnxModel, String>>) {
    let reading = path.clone();
    let read = tokio::task::spawn_blocking(move || OnnxModel::read(&reading))
        .await
        .unwrap_or_else(|error| Err(error.to_string()));
    (path, Box::new(read))
}
