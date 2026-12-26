//! Building the app: settings, engine, state and the first tasks.

use super::*;

/// What opening the audio output gave.
struct StartupAudio {
    stream: AudioOutputStream,
    sample_rate: u32,
    health: AudioStreamHealth,
    status: Option<String>,
    settings: AudioSettingsState,
    /// Whether the device list is read beside the opening window.
    catalog_scanned_later: bool,
}

impl App {
    pub(super) fn new() -> (Self, Task<Message>) {
        let (mut engine, cmd_tx, event_rx) = AudioEngine::new();
        // Threads that render independent tracks beside the audio thread,
        // started here before the engine leaves for it.
        engine.use_render_threads(AudioEngine::suggested_render_threads());
        #[allow(
            clippy::expect_used,
            reason = "a new engine still holds its transport sender; this runs once at startup"
        )]
        let transport = engine
            .take_transport_sender()
            .expect("a new engine still holds its transport sender");
        let direct_midi =
            live_midi::DirectMidi::new(engine.take_live_note_sender(), Some(engine.live_clock()));
        let midi_out_ring = engine.take_midi_out_receiver();
        let eq_spectrum_rx = engine.take_effect_spectrum_consumer();
        let parametric_spectrum_rx = engine.take_second_effect_spectrum_consumer();
        let side_spectrum_rx = engine.take_side_spectrum_consumer();
        let mid_spectrum_rx = engine.take_mid_spectrum_consumer();
        let (ui_settings, settings_report) = UiSettings::load_reporting();
        let interface_scale = ui_settings.clamped_interface_scale();
        let shortcuts =
            crate::shortcuts::Shortcuts::from_overrides(ui_settings.shortcut_overrides.clone());
        let midi_out = midi_out::MidiOut::start(midi_out_ring, ui_settings.midi_out.clone());
        let audio = Self::open_startup_audio(engine, &ui_settings);
        let input_bridge = audio.stream.input_bridge();
        let mut state = Self::initial_state(
            &ui_settings,
            audio.sample_rate,
            audio.health,
            audio.settings,
        );
        let catalog_scanned_later = audio.catalog_scanned_later;
        let output_stream = audio.stream;
        if let Some(status) = audio.status {
            state.status_text = status;
        }
        // Said last: it concerns what the user saved, and must be seen.
        if let Some(report) = settings_report {
            state.status_text = report;
        }
        state.perform.input_mapping = ui_settings.perform_input_mapping.clone();

        Self::restore_theme(&mut state, &ui_settings);

        let (plugin_effect_tx, plugin_effect_rx) = std::sync::mpsc::channel();
        let (plugin_instrument_tx, plugin_instrument_rx) = std::sync::mpsc::channel();

        // Register the UI thread (process main thread) as the CLAP "main thread".
        // JUCE-based CLAP plugins require GUI calls on this thread.
        foniq_plugin_host::set_clap_main_thread();

        let plugin_window_manager = PluginWindowManager::new();

        // Auto-connect to the preferred MIDI input if the saved name
        // matches one currently visible, else to the first available
        // port. Silent on failure: the user can still work without
        // MIDI, and Settings → Audio lets them pick manually later.
        let midi_ports = midi_ports::MidiPorts::restore(
            ui_settings.mpe,
            ui_settings.midi_inputs.as_deref(),
            ui_settings.preferred_midi_input.as_deref(),
            direct_midi.clone(),
        );

        let mut app = Self {
            state,
            edge_shortcuts: EdgeShortcutState::default(),
            load_abort: None,
            shortcuts,
            cmd_tx: crate::domains::EngineCommandQueue::new(cmd_tx, transport),
            event_rx: Some(event_rx),
            _stream: Some(output_stream),
            sample_retirement: Default::default(),
            input_bridge,
            _input_stream: None,
            plugin_effect_rx,
            plugin_effect_tx,
            plugin_load_requests: Default::default(),
            device_meters: Default::default(),
            compressor_devices: Default::default(),
            filter_panels: Default::default(),
            gate_panels: Default::default(),
            card_panels: Default::default(),
            multiband_panels: Default::default(),
            scope: None,
            sampler_scope: None,
            wavetable_library: None,
            instrument_panels: Default::default(),
            gain_devices: Default::default(),
            eq_devices: eq_devices::EqDevices {
                native: eq_devices::Analyser {
                    spectrum_rx: eq_spectrum_rx,
                    ..Default::default()
                },
                parametric: eq_devices::Analyser {
                    spectrum_rx: parametric_spectrum_rx,
                    ..Default::default()
                },
                ..Default::default()
            },
            widener_devices: widener_devices::WidenerDevices {
                spectrum_rx: side_spectrum_rx,
                mid_rx: mid_spectrum_rx,
                ..Default::default()
            },
            param_entry: None,
            device_presets: Default::default(),
            sidechain_sync_inputs: None,
            track_meter_peaks: Default::default(),
            track_clip_at: Default::default(),
            visual_mix_view: Default::default(),
            meters_fell_at: None,
            pointer_poll: Default::default(),
            plugin_instrument_rx,
            plugin_instrument_tx,
            plugin_window_manager,
            plugin_gui_raw_ptrs: std::collections::HashMap::new(),
            plugin_state_ptrs: std::collections::HashMap::new(),
            remote_plugin_states: std::collections::HashMap::new(),
            remote_states_ready: false,
            remote_states_pending: false,
            remote_states_refreshed_at: None,
            remote_states_refreshing: false,
            plugin_remote_handles: std::collections::HashMap::new(),
            silent_blocks_said: Default::default(),
            late_plugins_said_at: None,
            export_job: None,
            export_render_progress: None,
            stem_job: None,
            install_after_save: false,
            export_plugin_return_rx: None,
            browser_import_request: Default::default(),
            drop_gates: Default::default(),
            midi_ports,
            link: link::LinkState::new(ui_settings.link),
            dragged_header: None,
            dragged_device_card: None,
            device_title_clicks: Default::default(),
            pending_track_render: None,
            bounce_document: 0,
            converting_document: None,
            midi_learn: Default::default(),
            midi_out,
            direct_midi,
            midi_input_ports: Vec::new(),
            interface_scale,
            save_runtime: save_runtime::SaveRuntime::default(),
        };

        app.configure_engine();
        let midi_sync = app.midi_out.sync_command();
        app.send_command(midi_sync);
        let mut tasks = app.startup_background_work();
        tasks.extend(app.open_startup_project(&ui_settings));
        // `window::Settings` has no maximized field in iced 0.13. The
        // initial task runs after the first window exists, so ask the window
        // manager to maximize that concrete window instead of merely opening
        // at a large hard-coded size.
        tasks.push(iced::window::get_latest().and_then(|id| iced::window::maximize(id, true)));
        if catalog_scanned_later {
            tasks.push(audio_settings::scan_audio_catalog_task(
                app.state.audio_settings.backend,
            ));
        }
        (app, Task::batch(tasks))
    }

    /// Opens the output the settings ask for, falling back to the native host,
    /// and works out the audio settings the window starts with.
    fn open_startup_audio(engine: AudioEngine, ui_settings: &UiSettings) -> StartupAudio {
        let preferred_audio_backend = if ui_settings.audio_backend.is_available() {
            ui_settings.audio_backend
        } else {
            AudioBackend::System
        };
        let audio_backend_preferences = ui_settings.resolved_audio_device_preferences();
        let preferred_audio_output = audio_backend_preferences
            .for_backend(preferred_audio_backend)
            .output_name
            .clone();
        let requested_sample_rate = ui_settings.audio_sample_rate;
        let requested_buffer_size = ui_settings.audio_buffer_size;
        let output_periods = ui_settings
            .audio_output_periods
            .clamp(1, foniq_audio_io::MAX_OUTPUT_PERIODS);
        let audio_settings::InitialAudioOutput {
            stream: output_stream,
            sample_rate,
            active_output_name,
            active_backend,
            health: audio_stream_health,
            status: initial_audio_status,
        } = audio_settings::initialize_audio_output(
            engine,
            preferred_audio_backend,
            preferred_audio_output.clone(),
            requested_sample_rate,
            requested_buffer_size,
            output_periods,
        );
        // If a saved backend cannot open any output, startup deliberately
        // falls back to the native host. Keep Settings and on-demand input on
        // that same active host instead of presenting one backend while the
        // engine silently runs another.
        let settings_audio_backend = active_backend.unwrap_or(preferred_audio_backend);
        let active_preferences = audio_backend_preferences.for_backend(settings_audio_backend);
        let preferred_audio_input = active_preferences.input_name.clone();
        let preferred_audio_output = active_preferences.output_name.clone();
        // Listing every device takes most of a second, so it runs beside the
        // opening window. ASIO drivers stay on the thread that loaded them.
        let catalog_scanned_later = settings_audio_backend != AudioBackend::Asio;
        let (audio_catalog, catalog_error) = if catalog_scanned_later {
            Default::default()
        } else {
            match audio_settings::scan_audio_catalog(settings_audio_backend) {
                Ok(catalog) => (catalog, None),
                Err(error) => (Default::default(), Some(error)),
            }
        };
        StartupAudio {
            stream: output_stream,
            sample_rate,
            health: audio_stream_health,
            status: initial_audio_status,
            settings: AudioSettingsState {
                backend: settings_audio_backend,
                active_backend,
                catalog: audio_catalog,
                backend_preferences: audio_backend_preferences,
                preferred_input_name: preferred_audio_input,
                preferred_output_name: preferred_audio_output,
                active_output_name,
                sample_rate,
                buffer_size: requested_buffer_size,
                output_periods,
                catalog_error,
            },
            catalog_scanned_later,
        }
    }

    /// The state the window opens with: what the saved settings ask for.
    fn initial_state(
        ui_settings: &UiSettings,
        sample_rate: u32,
        audio_stream_health: AudioStreamHealth,
        audio_settings: AudioSettingsState,
    ) -> AppState {
        let recent_project_paths =
            crate::ui_settings::normalize_recent_projects(ui_settings.recent_project_paths.clone());
        let restored_tags = crate::state::BrowserState::restore_tags(
            ui_settings.browser_tags.clone(),
            ui_settings.browser_tag_tree.clone(),
            ui_settings.browser_top_tag_ids.clone(),
        );
        AppState {
            transport: crate::state::TransportState {
                sample_rate,
                ..Default::default()
            },
            audio_stream_health,
            audio_settings,
            auto_warp_on_import: ui_settings.auto_warp_on_import,
            stem_model: crate::domains::stem_model::StemModelState {
                path: ui_settings.stem_model.clone(),
                ..Default::default()
            },
            warp_confidence_threshold: ui_settings.warp_confidence_threshold,
            confirm_project_track_deletion: ui_settings.confirm_project_track_deletion,
            marker_jump: ui_settings.marker_jump,
            auto_save_enabled: ui_settings.auto_save_enabled,
            follow_playhead: ui_settings.follow_playhead,
            export_format: ui_settings.export_format,
            export_bit_depth: ui_settings.export_bit_depth,
            export_dither: ui_settings.export_dither,
            export_mp3_rate: ui_settings.export_mp3_rate,
            export_artist: ui_settings.export_artist.clone(),
            loudness_restarts: ui_settings.loudness_restarts,
            multicore: ui_settings.multicore,
            record_quantize: ui_settings.record_quantize,
            record_grid: ui_settings.record_grid,
            record_overdub: ui_settings.record_overdub,
            record_count_in: crate::ui_settings::record_count_in(ui_settings.record_count_in),
            new_track_volume_db: crate::ui_settings::new_track_volume_db(
                ui_settings.new_track_volume_db,
            ),
            midi_timing_offset_ms: ui_settings
                .midi_timing_offset_ms
                .clamp(-MIDI_OFFSET_LIMIT_MS, MIDI_OFFSET_LIMIT_MS),
            update_check: crate::update_check::UpdateCheckState {
                enabled: ui_settings.check_for_updates,
                last_check_unix: ui_settings.last_update_check_unix,
                ..Default::default()
            },
            project: crate::state::ProjectState {
                recent_project_paths,
                ..Default::default()
            },
            view: crate::state::ViewState {
                detail_panel_height: ui_settings.detail_panel_height,
                mix_detail_panel_height: ui_settings.mix_detail_panel_height,
                session_mixer_hidden: ui_settings.session_mixer_hidden,
                perform_rack_hidden: ui_settings.perform_rack_hidden,
                arrange_lower: ui_settings.arrange_lower,
                session_mixer_height: ui_settings.session_mixer_height,
                arrange_grid: ui_settings.arrange_grid,
                clip_grid: ui_settings.clip_grid,
                ..Default::default()
            },
            browser: crate::state::BrowserState {
                open: ui_settings.sample_browser_open,
                dock_width: ui_settings.sample_browser_width.clamp(
                    crate::state::BROWSER_DOCK_MIN_WIDTH,
                    crate::state::BROWSER_DOCK_MAX_WIDTH,
                ),
                audition_enabled: ui_settings.audition_enabled,
                audition_gain: ui_settings.audition_gain.clamp(0.0, 2.0),
                roots: ui_settings.sample_library_roots.clone(),
                pins: ui_settings
                    .browser_pins
                    .iter()
                    .map(|path| MediaSourceRef::LocalFile {
                        path: PathBuf::from(path),
                    })
                    .collect(),
                recent: ui_settings
                    .browser_recent
                    .iter()
                    .map(|path| MediaSourceRef::LocalFile {
                        path: PathBuf::from(path),
                    })
                    .collect(),
                tags: restored_tags.0,
                tag_tree: restored_tags.1,
                top_tag_ids: restored_tags.2,
                retired_tag_id: ui_settings.browser_retired_tag_id,
                item_tags: ui_settings
                    .browser_item_tags
                    .iter()
                    .map(|stored| (stored.path.clone(), stored.tags.clone()))
                    .collect(),
                ..Default::default()
            },
            automation_ui: {
                let mut automation_ui = crate::domains::automation::AutomationState::default();
                automation_ui.set_saved_lane_heights(ui_settings.automation_lane_heights.clone());
                automation_ui
            },
            piano_roll: crate::state::PianoRollState {
                lane_height: crate::state::PianoRollState::clamped_lane_height(
                    ui_settings
                        .note_lane_height
                        .unwrap_or(crate::widgets::piano_roll::VelocityLaneWidget::HEIGHT),
                ),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// The theme the user saved: a built-in name or one of their own.
    fn restore_theme(state: &mut AppState, ui_settings: &UiSettings) {
        // Themes: scan the user's .vzt collection, then restore the
        // saved selection (built-in name or user theme name).
        let (user_themes, theme_warnings) = crate::themes::scan_user_themes();
        for warning in theme_warnings {
            eprintln!("foniq: theme scan: {warning}");
        }
        state.user_themes = user_themes;
        th::set_colour_strength(ui_settings.colour_strength);
        crate::i18n::set_language(ui_settings.language);
        state.language = ui_settings.language;
        if let Some(name) = &ui_settings.theme {
            let palette = crate::themes::builtin_by_name(name).or_else(|| {
                state
                    .user_themes
                    .iter()
                    .find(|t| t.palette.name == *name)
                    .map(|t| t.palette.clone())
            });
            if let Some(palette) = palette {
                th::set_theme(palette);
                state.current_theme_name = name.clone();
            }
        }
    }

    /// Tells the engine the actual hardware clock and the project tempo.
    fn configure_engine(&mut self) {
        // Inform the engine of the actual hardware clock and project tempo.
        self.apply_engine_sample_rate(self.state.transport.sample_rate);
        self.send_command(EngineCommand::SetBpm(self.state.transport.bpm));
        self.send_command(EngineCommand::SetLoudnessRestarts(
            self.state.loudness_restarts,
        ));
        self.send_command(EngineCommand::SetMulticore(self.state.multicore));
        self.send_command(EngineCommand::SetMetronomeVolume(
            self.state.transport.metronome_volume,
        ));
        self.send_command(EngineCommand::SetAuditionGain(
            self.state.browser.audition_gain,
        ));

        // Console model: the master bus carries its channel EQ from
        // the first frame.
        self.ensure_master_eq();
    }

    /// Work that runs beside the opening window: library scans, the plugin
    /// catalog, the release check and the stem model.
    fn startup_background_work(&mut self) -> Vec<Task<Message>> {
        // The samples that come with FONIQ are one more root.
        if let Some(samples) = crate::state::bundled_samples_dir() {
            if !self.state.browser.roots.contains(&samples) {
                self.state.browser.roots.push(samples.clone());
            }
            self.state.browser.samples_root = Some(samples);
        }
        self.state.rack_presets =
            crate::domains::rack_presets::list(&crate::domains::rack_presets::racks_dir());
        // What the last update put aside goes once nothing runs from it.
        if let Ok(exe) = std::env::current_exe() {
            std::thread::spawn(move || crate::update_install::remove_leftovers(&exe));
        }
        let roots = self.state.browser.roots.clone();
        let local_startup_task = Task::batch(roots.into_iter().map(|root| {
            let revision = self.state.browser.begin_root_scan(&root, false);
            Task::perform(scan_sample_root_async(root.clone()), move |result| {
                Message::Browser(BrowserMsg::LocalRootCatalogReconciled {
                    root: root.clone(),
                    revision,
                    result,
                })
            })
        }));
        let plugin_catalog_startup_task = if self.state.plugin_settings.cache_needs_refresh() {
            Task::done(Message::ScanPlugins)
        } else {
            Task::none()
        };

        // Staged Project Media copies are content-addressed and shared, so
        // saves and aborted imports never delete them eagerly; this sweep
        // is the cache policy that reclaims entries old enough that no
        // live session can still reference them.
        std::thread::spawn(|| {
            foniq_project_file::project_format_v1::sweep_stale_staging(
                std::time::Duration::from_secs(7 * 24 * 60 * 60),
            );
        });

        // `foniq <project.foniq>` opens a project straight from the
        // command line (also how file-manager associations launch
        // us). Earlier `.fon`, `.vzp` and `.json` files load the same way.
        // Release check. Off the UI thread via Task::perform, at most
        // once a day, and skipped entirely when the user opted out so
        // that "off" means no traffic rather than a discarded result.
        let update_check_task = if crate::update_check::should_check(
            self.state.update_check.enabled,
            self.state.update_check.last_check_unix,
            crate::update_check::now_unix(),
        ) && self.state.update_check.begin_check()
        {
            Task::perform(
                crate::update_check::fetch_latest_tag(),
                Message::UpdateCheckCompleted,
            )
        } else {
            Task::none()
        };

        // The stem separation model, read in the background.
        let stem_model_task = self.read_stem_model();
        vec![
            local_startup_task,
            plugin_catalog_startup_task,
            update_check_task,
            stem_model_task,
        ]
    }

    /// The project named on the command line, or the default one.
    fn open_startup_project(&mut self, ui_settings: &UiSettings) -> [Task<Message>; 2] {
        let show_welcome_screen = ui_settings.show_welcome_screen;
        let default_template = ui_settings.default_template.clone();
        let default_print = ui_settings.default_template_print;
        let startup_project = std::env::args()
            .nth(1)
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_file());
        // Perform plays Clips: the untitled project starts that way.
        // Nothing asked for: the welcome screen offers what to start from.
        self.state.welcome.show_at_startup = show_welcome_screen;
        self.state.welcome.default_template = default_template;
        self.state.welcome.default_print = default_print;
        let mut default_task = Task::none();
        if startup_project.is_none() {
            default_task = self.start_with_default_template();
            if show_welcome_screen {
                self.open_welcome();
            }
        }
        let open_task = startup_project
            .map(|p| Task::done(Message::ProjectOpenPathSelected(Some(p))))
            .unwrap_or_else(Task::none);
        [open_task, default_task]
    }
}
