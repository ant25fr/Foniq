//! Sampler, grid and drum pad samples, MIDI inputs, themes and library roots.

use super::*;

impl App {
    pub(in crate::app) fn on_load_sampler_sample(&mut self, track_id: TrackId) -> Task<Message> {
        Task::perform(
            async {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Load Sample")
                    .add_filter(
                        "Supported Audio",
                        foniq_core::audio_format::SUPPORTED_AUDIO_EXTENSIONS,
                    )
                    .pick_file()
                    .await;
                handle.map(|h| h.path().to_path_buf())
            },
            move |path| Message::SamplerFileSelected(track_id, path),
        )
    }

    /// Asks for the file of a Grid's Sampler module, and decodes it.
    pub(in crate::app) fn on_pick_grid_sample(
        &mut self,
        target: crate::domains::grid::GridTarget,
        module: u8,
    ) -> Task<Message> {
        let sample_rate = self.state.transport.sample_rate;
        Task::perform(
            async move {
                let path = rfd::AsyncFileDialog::new()
                    .set_title("Load Sample")
                    .add_filter(
                        "Supported Audio",
                        foniq_core::audio_format::SUPPORTED_AUDIO_EXTENSIONS,
                    )
                    .pick_file()
                    .await?
                    .path()
                    .to_path_buf();
                Some(
                    decode_and_stage_local_async(path, sample_rate)
                        .await
                        .map(|(audio, source)| (Arc::new(audio), source)),
                )
            },
            move |result| match result {
                Some(result) => Message::GridSampleDecoded(target, module, result),
                // Cancelled: the editor stays as it is, closed included.
                None => Message::Tick,
            },
        )
    }

    pub(in crate::app) fn on_grid_sample_decoded(
        &mut self,
        target: crate::domains::grid::GridTarget,
        module: u8,
        result: Result<(Arc<foniq_core::audio_buffer::DecodedAudio>, MediaSourceRef), String>,
    ) -> Task<Message> {
        use crate::domains::grid::{GridEdit, GridMsg};
        match result {
            Ok((audio, source)) => {
                self.state.status_text = format!("Loaded {}", source.display_name());
                let sample = foniq_core::grid::GridSample {
                    module,
                    source,
                    audio: Some(foniq_core::grid::SampleAudio::new(audio)),
                };
                // An edit like any other: undone, saved, refused when frozen.
                self.update(Message::Grid(GridMsg::Edit(
                    target,
                    GridEdit::SetSample(sample),
                )))
            }
            Err(error) => {
                self.state.status_text = format!("Could not load the sample: {error}");
                Task::none()
            }
        }
    }

    pub(in crate::app) fn on_sampler_file_selected(
        &mut self,
        track_id: TrackId,
        path: Option<PathBuf>,
    ) -> Task<Message> {
        if let Some(path) = path {
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            self.state.status_text = format!("Loading {file_name}...");
            return Task::perform(
                decode_and_stage_local_async(path, self.state.transport.sample_rate),
                move |result| match result {
                    Ok((audio, source)) => Message::SamplerSampleDecoded(
                        track_id,
                        Arc::new(audio),
                        file_name.clone(),
                        source,
                    ),
                    Err(e) => Message::SamplerDecodeError(track_id, e),
                },
            );
        }
        Task::none()
    }

    pub(in crate::app) fn on_load_drum_rack_pad_sample(
        &mut self,
        track_id: TrackId,
        pad_index: usize,
    ) -> Task<Message> {
        Task::perform(
            async {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Load Drum Pad Sample")
                    .add_filter(
                        "Supported Audio",
                        foniq_core::audio_format::SUPPORTED_AUDIO_EXTENSIONS,
                    )
                    .pick_file()
                    .await;
                handle.map(|h| h.path().to_path_buf())
            },
            move |path| Message::DrumRackPadFileSelected(track_id, pad_index, path),
        )
    }

    pub(in crate::app) fn on_rescan_midi_inputs(&mut self) -> Task<Message> {
        match foniq_audio_io::midi_input::list_midi_input_ports() {
            Ok(ports) => {
                self.midi_input_ports = ports;
                self.state.status_text =
                    format!("Found {} MIDI input port(s)", self.midi_input_ports.len());
            }
            Err(err) => {
                self.midi_input_ports.clear();
                self.state.status_text = format!("MIDI scan error: {err}");
            }
        }
        Task::none()
    }

    pub(in crate::app) fn on_open_midi_input(&mut self, name: String) -> Task<Message> {
        match self.midi_ports.open(&name) {
            Ok(()) => {
                self.state.status_text = format!("MIDI input on: {name}");
                self.persist_ui_settings();
            }
            Err(err) => {
                self.state.status_text = format!("MIDI open error: {err}");
            }
        }
        Task::none()
    }

    pub(in crate::app) fn on_select_theme(&mut self, name: String) -> Task<Message> {
        if let Some(palette) = self.resolve_theme(&name) {
            th::set_theme(palette);
            self.state.current_theme_name = name.clone();
            self.persist_ui_settings();
            self.state.status_text = format!("Theme: {name}");
        } else {
            self.state.status_text = format!("Theme {name:?} not found");
        }
        Task::none()
    }

    pub(in crate::app) fn on_rescan_themes(&mut self) -> Task<Message> {
        let (themes, warnings) = crate::themes::scan_user_themes();
        let count = themes.len();
        self.state.user_themes = themes;
        self.state.status_text = if warnings.is_empty() {
            format!("{count} user theme(s) found")
        } else {
            format!("{count} user theme(s), {} skipped", warnings.len())
        };
        for warning in warnings {
            eprintln!("foniq: theme scan: {warning}");
        }
        Task::none()
    }

    pub(in crate::app) fn on_save_current_theme(&mut self) -> Task<Message> {
        let name = self.state.theme_save_name.trim().to_string();
        if name.is_empty() {
            self.state.status_text = "Name the theme before saving".to_string();
            return Task::none();
        }
        if crate::themes::builtin_by_name(&name).is_some() {
            self.state.status_text = format!("'{name}' is a built-in theme: choose another name");
            return Task::none();
        }
        let mut palette = th::current();
        palette.name = name.clone();
        match crate::themes::save_user_theme(&palette) {
            Ok(path) => {
                let (themes, _) = crate::themes::scan_user_themes();
                self.state.user_themes = themes;
                self.state.current_theme_name = name;
                self.state.theme_save_name.clear();
                self.persist_ui_settings();
                self.state.status_text = format!("Theme saved to {}", path.display());
            }
            Err(err) => {
                self.state.status_text = format!("Theme save error: {err}");
            }
        }
        Task::none()
    }

    pub(in crate::app) fn on_add_sample_library_root(&mut self) -> Task<Message> {
        Task::perform(
            async {
                let handle = rfd::AsyncFileDialog::new()
                    .set_title("Add Sample Library Root")
                    .pick_folder()
                    .await;
                handle.map(|folder| folder.path().to_path_buf())
            },
            Message::SampleLibraryRootSelected,
        )
    }

    pub(in crate::app) fn on_sample_library_root_selected(
        &mut self,
        path: Option<PathBuf>,
    ) -> Task<Message> {
        if let Some(path) = path {
            if !self.state.browser.roots.iter().any(|root| root == &path) {
                self.state.browser.roots.push(path.clone());
                self.state.browser.roots.sort();
                self.persist_ui_settings();
            }
            self.state.browser.select_local_folder(Some(path.clone()));
            let revision = self.state.browser.begin_root_scan(&path, false);
            self.state.status_text = format!("Scanning {}...", path.display());
            return Task::perform(scan_sample_root_async(path.clone()), move |result| {
                Message::Browser(BrowserMsg::LocalRootCatalogReconciled {
                    root: path.clone(),
                    revision,
                    result,
                })
            });
        }
        Task::none()
    }

    pub(in crate::app) fn on_rescan_sample_library(&mut self) -> Task<Message> {
        self.state.status_text = "Rescanning sample library...".to_string();
        let roots = self.state.browser.roots.clone();
        Task::batch(roots.into_iter().map(|root| {
            let revision = self.state.browser.begin_root_scan(&root, false);
            Task::perform(scan_sample_root_async(root.clone()), move |result| {
                Message::Browser(BrowserMsg::LocalRootCatalogReconciled {
                    root: root.clone(),
                    revision,
                    result,
                })
            })
        }))
    }
}

impl App {
    /// Asks for a folder of samples and reads it as a multisample: each
    /// file's root note and velocity layer come from its name.
    pub(in crate::app) fn on_load_sampler_multisample(
        &mut self,
        track_id: TrackId,
    ) -> Task<Message> {
        let sample_rate = self.state.transport.sample_rate;
        Task::perform(
            async move {
                let folder = rfd::AsyncFileDialog::new()
                    .set_title("Load Multisample Folder")
                    .pick_folder()
                    .await?
                    .path()
                    .to_path_buf();
                Some(read_multisample(folder, sample_rate).await)
            },
            move |result| match result {
                Some(result) => Message::SamplerZonesLoaded(track_id, result.map(Box::new)),
                None => Message::SamplerFileSelected(track_id, None),
            },
        )
    }

    pub(in crate::app) fn on_sampler_zones_loaded(
        &mut self,
        track_id: TrackId,
        result: Result<Box<crate::message::LoadedMultisample>, String>,
    ) {
        let loaded = match result {
            Ok(loaded) => *loaded,
            Err(error) => {
                self.state.status_text = format!("Multisample load error: {error}");
                return;
            }
        };
        if self.state.find_track(track_id).is_none() {
            return;
        }
        // The new layout replaces the old.
        self.clear_sampler_zones(track_id);
        let count = loaded.zones.len();
        for zone in loaded.zones {
            if let Some(track) = self.state.find_track_mut(track_id) {
                track.sample_zones.push(crate::state::UiSampleZone {
                    name: zone.name.clone(),
                    source: zone.source.clone(),
                    audio: Arc::clone(&zone.audio),
                    spec: zone.spec,
                });
            }
            self.send_command(EngineCommand::AddSamplerZone {
                track_id,
                sample: zone.audio,
                sample_name: zone.name,
                spec: zone.spec,
            });
        }
        self.state.status_text = if loaded.left_out.is_empty() {
            format!("Loaded multisample: {count} zones")
        } else {
            format!(
                "Loaded multisample: {count} zones; left out {} ({})",
                loaded.left_out.len(),
                loaded.left_out.join(", ")
            )
        };
    }

    pub(in crate::app) fn clear_sampler_zones(&mut self, track_id: TrackId) {
        let count = self
            .state
            .find_track_mut(track_id)
            .map(|track| {
                track.missing_zones.clear();
                std::mem::take(&mut track.sample_zones).len()
            })
            .unwrap_or(0);
        // Each removal shifts the rest down, so the first goes `count` times.
        for _ in 0..count {
            self.send_command(EngineCommand::RemoveSamplerZone { track_id, index: 0 });
        }
    }
}

/// The audio files of `folder`, in name order, read and placed by name.
async fn read_multisample(
    folder: std::path::PathBuf,
    sample_rate: u32,
) -> Result<crate::message::LoadedMultisample, String> {
    use foniq_instruments::sampler_zones::MAX_ZONES;
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&folder)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path.extension().is_some_and(|extension| {
                    let extension = extension.to_string_lossy().to_ascii_lowercase();
                    foniq_core::audio_format::SUPPORTED_AUDIO_EXTENSIONS
                        .iter()
                        .any(|supported| *supported == extension)
                })
        })
        .collect();
    files.sort();
    let names: Vec<String> = files
        .iter()
        .map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let placed = foniq_instruments::sampler_layout::layout(&refs);
    let mut left_out = Vec::new();
    let mut reading = Vec::new();
    for ((path, name), spec) in files.into_iter().zip(&names).zip(placed) {
        match spec {
            Some(spec) if reading.len() < MAX_ZONES => {
                let name = name.clone();
                reading.push((
                    name,
                    spec,
                    tokio::spawn(decode_and_stage_local_async(path, sample_rate)),
                ));
            }
            _ => left_out.push(name.clone()),
        }
    }
    let mut zones = Vec::new();
    for (name, spec, handle) in reading {
        match handle.await {
            Ok(Ok((audio, source))) => zones.push(crate::message::LoadedSamplerZone {
                track_id: foniq_core::id::TrackId::new(),
                source,
                audio: Arc::new(audio),
                name,
                spec,
            }),
            _ => left_out.push(name),
        }
    }
    if zones.is_empty() {
        return Err(format!(
            "no sample in '{}' tells its note (name them like Piano_C4.wav)",
            folder.display()
        ));
    }
    Ok(crate::message::LoadedMultisample { zones, left_out })
}
