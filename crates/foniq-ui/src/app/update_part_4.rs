use iced::Task;

use crate::message::Message;

use super::*;

impl App {
    pub(in crate::app) fn update_part_4(
        &mut self,
        message: Message,
        _undo_gesture: Option<crate::state::UndoGestureId>,
        _owns_project_transaction: bool,
    ) -> Task<Message> {
        match message {
            // -- Multi-track messages --
            Message::DeleteKeyPressed => return self.on_delete_key_pressed(),
            Message::DuplicatePressed => return self.on_duplicate_pressed(),
            Message::SelectAllPressed => return self.on_select_all_pressed(),
            Message::GridShortcutPressed(command) => return self.on_grid_shortcut_pressed(command),
            Message::AddClipToTrack(track_id) => {
                return self.handle_add_clip_to_track(track_id);
            }
            Message::ClipFileSelected(track_id, path) => {
                return self.handle_clip_file_selected(track_id, path);
            }
            Message::ClipAudioDecoded(track_id, clip_id, audio, name, source) => {
                return self.handle_clip_audio_decoded(track_id, clip_id, audio, name, source);
            }
            Message::ClipDecodeError(_, err) => {
                self.state.status_text = format!("Error: {err}");
            }

            Message::ToggleAudioTrackArm(track_id) => {
                return self.toggle_audio_track_arm(track_id);
            }
            // Taken before anything else looks at the message.
            Message::ShowHelp(_) | Message::HideHelp(_) => {}
            Message::ToggleRecordQuantize => {
                self.state.record_quantize = !self.state.record_quantize;
                self.state.status_text = if self.state.record_quantize {
                    format!("Record quantization on · {}", self.state.record_grid)
                } else {
                    "Record quantization off".into()
                };
                self.persist_ui_settings();
            }
            Message::SetRecordGrid(grid) => {
                self.state.record_grid = grid;
                self.persist_ui_settings();
            }
            Message::ToggleRecordOverdub => {
                self.state.record_overdub = !self.state.record_overdub;
                self.persist_ui_settings();
            }
            Message::SetRecordCountIn(bars) => {
                self.state.record_count_in = crate::ui_settings::record_count_in(bars);
                self.persist_ui_settings();
            }
            Message::SetNewTrackVolumeDb(db) => {
                self.state.new_track_volume_db = crate::ui_settings::new_track_volume_db(db);
                self.persist_ui_settings();
            }
            Message::NudgeMidiTimingOffset(by) => {
                let limit = super::MIDI_OFFSET_LIMIT_MS;
                self.state.midi_timing_offset_ms = self
                    .state
                    .midi_timing_offset_ms
                    .saturating_add(by)
                    .clamp(-limit, limit);
                self.persist_ui_settings();
            }
            Message::ToggleComputerKeyboard => self.toggle_computer_keyboard(),
            Message::SetLink(on) => {
                self.link.on = on;
                if !on {
                    self.link.session = None;
                }
                self.persist_ui_settings();
                self.state.status_text = if on {
                    "Ableton Link on".into()
                } else {
                    "Ableton Link off".into()
                };
            }
            Message::SetMpe(settings) => {
                self.midi_ports.mpe().set(settings);
                self.persist_ui_settings();
            }
            Message::Panic => self.panic(),
            Message::ToggleMidiTrackArm(track_id) => {
                return self.toggle_midi_track_arm(track_id);
            }
            Message::SetAudioTrackInputRoute(track_id, route) => {
                return self.set_audio_track_input_route(track_id, route);
            }
            Message::SetMidiFrom(track_id, source) => self.set_midi_from(track_id, source),
            Message::SetAudioTrackMonitoring(track_id, monitoring) => {
                return self.set_audio_track_monitoring(track_id, monitoring);
            }
            Message::ToggleAudioRecording => return self.toggle_recording(),
            Message::AudioRecordingFinalized(result) => {
                return self.finish_audio_recording(result);
            }

            // -- Sampler / drum rack --
            Message::LoadSamplerSample(track_id) => return self.on_load_sampler_sample(track_id),
            Message::SamplerFileSelected(track_id, path) => {
                return self.on_sampler_file_selected(track_id, path)
            }
            Message::LoadSamplerMultisample(track_id) => {
                return self.on_load_sampler_multisample(track_id)
            }
            Message::SamplerZonesLoaded(track_id, result) => {
                self.on_sampler_zones_loaded(track_id, result)
            }
            Message::ClearSamplerZones(track_id) => self.clear_sampler_zones(track_id),
            Message::SamplerSlicesReady(track_id, audio, found) => {
                self.apply_sampler_slices(track_id, &audio, *found)
            }
            Message::SetSamplerCuts { track_id, cuts } => self.set_sampler_cuts(track_id, cuts),
            Message::SetSamplerZone {
                track_id,
                index,
                spec,
            } => self.set_sampler_zone(track_id, index, spec),
            Message::SamplerSampleDecoded(track_id, audio, name, source) => {
                self.apply_sampler_sample_loaded(track_id, audio, name, source);
            }
            Message::SamplerDecodeError(track_id, err) => {
                self.state.arrangement.selected_track = Some(track_id);
                self.state.status_text = format!("Sample load error: {err}");
            }
            Message::LoadDrumRackPadSample(track_id, pad_index) => {
                return self.on_load_drum_rack_pad_sample(track_id, pad_index)
            }
            Message::DrumRackPadFileSelected(track_id, pad_index, path) => {
                return self.handle_drum_rack_pad_file_selected(track_id, pad_index, path);
            }
            Message::DrumRackPadSampleDecoded(track_id, pad_index, audio, name, source) => {
                self.apply_drum_rack_pad_loaded(track_id, pad_index, audio, name, source);
            }
            Message::DrumRackPadDecodeError(track_id, _pad_index, err) => {
                return self.handle_drum_rack_pad_decode_error(track_id, _pad_index, err);
            }
            Message::LoadFactoryDrumKit(track_id, kit) => {
                return self.load_factory_drum_kit(track_id, kit);
            }
            Message::OpenDrumKit(track_id) => return self.open_drum_kit(track_id),
            Message::DrumKitFolderSelected(track_id, folder) => {
                return self.read_drum_kit(track_id, folder);
            }
            Message::DrumKitReady(track_id, result) => {
                return self.apply_drum_kit(track_id, result);
            }
            Message::SaveDrumKit(track_id) => return self.choose_drum_kit_folder(track_id),
            Message::DrumKitSaveSelected(track_id, folder) => {
                return self.save_drum_kit(track_id, folder);
            }
            Message::DrumKitSaved(track_id, result) => {
                self.finish_drum_kit_save(track_id, result);
            }

            // -- Sample browser --
            Message::ToggleAutoWarpOnImport => {
                self.state.auto_warp_on_import = !self.state.auto_warp_on_import;
                self.persist_ui_settings();
            }
            Message::SetWarpConfidenceThreshold(v) => {
                self.state.warp_confidence_threshold = v.clamp(0.0, 1.0);
                self.persist_ui_settings();
            }
            Message::SetInterfaceScale(scale) => {
                self.interface_scale = crate::ui_settings::clamp_interface_scale(scale);
                self.persist_ui_settings();
            }
            Message::SetColourStrength(strength) => {
                crate::theme::set_colour_strength(strength);
                self.persist_ui_settings();
            }
            Message::SetLanguage(language) => {
                crate::i18n::set_language(language);
                self.state.language = language;
                self.persist_ui_settings();
            }
            Message::SetMarkerJump(jump) => {
                self.state.marker_jump = jump;
                self.persist_ui_settings();
            }
            Message::ToggleProjectTrackDeleteConfirmation => {
                self.state.confirm_project_track_deletion =
                    !self.state.confirm_project_track_deletion;
                self.persist_ui_settings();
            }
            Message::SetReducedLatencyMonitoring(enabled) => {
                if self.state.project_tracks.reduced_latency_monitoring != enabled {
                    let snapshot = self.state.project_snapshot();
                    self.state.project.history.push_edit(snapshot, None);
                    Arc::make_mut(&mut self.state.project_tracks).reduced_latency_monitoring =
                        enabled;
                    self.mark_project_dirty();
                }
            }
            Message::ToggleFollowPlayhead => {
                self.state.follow_playhead = !self.state.follow_playhead;
                if self.state.follow_playhead {
                    self.follow_playhead_in_view();
                }
                self.persist_ui_settings();
            }
            Message::ToggleAutoSave => {
                self.state.auto_save_enabled = !self.state.auto_save_enabled;
                self.save_runtime.set_auto_save_enabled(
                    self.state.auto_save_enabled,
                    self.state.project.dirty && self.state.project.current_path.is_some(),
                    std::time::Instant::now(),
                );
                self.persist_ui_settings();
            }
            // Handled by the parts before this one; listing them keeps the match
            // exhaustive, so a new `Message` fails to compile until it has an arm.
            Message::MenuItemSelected(..)
            | Message::DismissMenu(..)
            | Message::Batch(..)
            | Message::UndoGesture { .. }
            | Message::CancelUndoGesture(..)
            | Message::SaveRackPreset { .. }
            | Message::RackPresetSaved(..)
            | Message::InsertRackPreset { .. }
            | Message::OpenRackPreset { .. }
            | Message::LoadRackPreset { .. }
            | Message::MissingFiles(..)
            | Message::StemModel(..)
            | Message::PlaceChannel { .. }
            | Message::Transport(..)
            | Message::Devices(..)
            | Message::GainControl(..)
            | Message::Eq(..)
            | Message::ToggleScope(..)
            | Message::ToggleSamplerScope(..)
            | Message::Wavetables(..)
            | Message::Compressor(..)
            | Message::Filter(..)
            | Message::Gate(..)
            | Message::Card(..)
            | Message::InstrumentCard(..)
            | Message::ParamEntry(..)
            | Message::ApplyDevicePreset(..)
            | Message::DevicePreset(..)
            | Message::Arrangement(..)
            | Message::SetDrumRackSliceMarkers(..)
            | Message::ConfirmDrumRackSlice
            | Message::CancelDrumRackSlice
            | Message::ConfirmBounceInPlace
            | Message::CancelBounceInPlace
            | Message::OpenTransientAnalysisDialog { .. }
            | Message::SetTransientAnalysisSensitivity(..)
            | Message::TransientAnalysisSensitivityInputChanged(..)
            | Message::SubmitTransientAnalysisSensitivity
            | Message::ConfirmTransientAnalysis
            | Message::CancelTransientAnalysis
            | Message::AudioJoinPrepared { .. }
            | Message::AudioClipDrumRackPrepared { .. }
            | Message::PianoRoll(..)
            | Message::Browser(..)
            | Message::Project(..)
            | Message::Modulation(..)
            | Message::Rack(..)
            | Message::Grid(..)
            | Message::CueMarker(..)
            | Message::SetProjectKey(..)
            | Message::Automation(..)
            | Message::TrackHeight(..)
            | Message::Perform(..)
            | Message::KeyboardInput { .. }
            | Message::GlobalWheelScrolled(..)
            | Message::GlobalPointerPressed(..)
            | Message::View(..)
            | Message::Tick
            | Message::MidiArrived
            | Message::DesktopPointerWindow { .. }
            | Message::DesktopPointerProbed { .. }
            | Message::ResetLoudness
            | Message::KeepVisualMixView(..)
            | Message::ClearClipWitness(..)
            | Message::ToggleLoudnessRestarts
            | Message::ToggleMulticore
            | Message::GridPatchSaved(..)
            | Message::GridPatchLoaded(..)
            | Message::GridSampleDecoded(..)
            | Message::ConvertAudioToMidi { .. }
            | Message::AudioToMidiRead { .. }
            | Message::TogglePitchView { .. }
            | Message::EditPitchNote { .. }
            | Message::PitchEdited { .. }
            | Message::PitchNotesRead { .. }
            | Message::SeparateStems { .. }
            | Message::CancelStems
            | Message::StemsSeparated { .. }
            | Message::ImportLauncherClip { .. }
            | Message::OpenProject
            | Message::OpenBackup
            | Message::SaveProject
            | Message::SaveProjectAs
            | Message::ProjectOpenPathSelected(..)
            | Message::ProjectSavePathSelected(..)
            | Message::ProjectLoaded { .. }
            | Message::ProjectSaved(..)
            | Message::RemotePluginStatesCaptured(..)
            | Message::ProjectSampleRateConverted(..)
            | Message::WindowCloseRequested
            | Message::CloseConfirmSave
            | Message::CloseConfirmDiscard
            | Message::CloseConfirmCancel
            | Message::MidiMap(..)
            | Message::MidiOut(..)
            | Message::ToggleCheckForUpdates
            | Message::CheckForUpdatesNow
            | Message::UpdateCheckCompleted(..)
            | Message::InstallUpdate
            | Message::UpdateInstalled(..)
            | Message::RestartAfterUpdate
            | Message::DismissUpdateNotice
            | Message::OpenReleasesPage
            | Message::RewarpAllClips
            | Message::RescanMidiInputs
            | Message::OpenMidiInput(..)
            | Message::CloseMidiInput
            | Message::CloseMidiPort(..)
            | Message::SelectTheme(..)
            | Message::RescanThemes
            | Message::ThemeSaveNameChanged(..)
            | Message::SaveCurrentTheme
            | Message::AddSampleLibraryRoot
            | Message::SampleLibraryRootSelected(..)
            | Message::RescanSampleLibrary
            | Message::ClickLocalBrowserEntry(..)
            | Message::BrowserEntryReleased { .. }
            | Message::BrowserEntryRightPressed(..)
            | Message::BrowserTagRightPressed(..)
            | Message::BrowserTagFolderRightPressed(..)
            | Message::BrowserTaggableRightPressed(..)
            | Message::DeviceParamRightPressed { .. }
            | Message::BrowserEntryHover(..)
            | Message::ToggleBrowserRowAudition(..)
            | Message::BeginPendingBrowserDrag(..)
            | Message::BeginPendingTaggableDrag(..)
            | Message::DropDeviceOnRack(..)
            | Message::TaggableDragReleased { .. }
            | Message::OpenQuickAdd
            | Message::CloseQuickAdd
            | Message::QuickAddQueryChanged(..)
            | Message::QuickAddMove(..)
            | Message::QuickAddSetKind(..)
            | Message::QuickAddSubmit
            | Message::QuickAddDevice(..)
            | Message::PreviewLocalEntry(..)
            | Message::StopBrowserPreview
            | Message::SeekBrowserPreview(..)
            | Message::ToggleAuditionEnabled
            | Message::SetAuditionGain(..)
            | Message::SetAuditionMode(..)
            | Message::EscapePressed
            | Message::LocalSamplePreviewReady(..)
            | Message::BrowserWaveformReady(..)
            | Message::BrowserLoopFitReady(..)
            | Message::BrowserMidiPreviewReady { .. }
            | Message::BrowserAuditionHeadReady { .. }
            | Message::BrowserPreviewPrefetched { .. }
            | Message::BrowserAuditionWholeReady { .. }
            | Message::BrowserAuditionReady { .. }
            | Message::DropSampleOnArrangement { .. }
            | Message::DropSampleOnEmptyArrangement
            | Message::ImportLauncherClipOnNewTrack { .. }
            | Message::ChooseMidiFileLayout(..)
            | Message::MidiFileRead { .. }
            | Message::DropSampleOnDrumPad { .. }
            | Message::DropSampleOnSampler { .. }
            | Message::DropSampleOnDrumRack { .. }
            | Message::DropSampleOnDevicePanel { .. }
            | Message::ImportSelectedBrowserSampleToArrangement
            | Message::SelectAdjacentBrowserResult(..)
            | Message::ReplaySelectedBrowserSample
            | Message::BrowserSampleDecoded(..)
            | Message::BrowserImportPrepared { .. }
            | Message::BrowserSampleDecodeError(..)
            | Message::OpenAbout
            | Message::Welcome(..)
            | Message::SaveAsTemplate
            | Message::TemplateSaved(..)
            | Message::OpenUrl(..)
            | Message::UrlOpened(..)
            | Message::OpenSettings
            | Message::CloseSettings
            | Message::SelectSettingsTab(..)
            | Message::BeginShortcutCapture(..)
            | Message::ResetShortcut(..)
            | Message::SelectAudioBackend(..)
            | Message::SetBufferSize(..)
            | Message::SetOutputPeriods(..)
            | Message::SetAudioSampleRate(..)
            | Message::SelectAudioInput(..)
            | Message::SelectAudioOutput(..)
            | Message::RescanAudioDevices
            | Message::ReconnectAudioOutput
            | Message::ScanPlugins
            | Message::ScanPluginsComplete(..)
            | Message::AddPluginScanPath
            | Message::PluginScanPathSelected(..)
            | Message::RemovePluginScanPath(..)
            | Message::ToggleScanDefaultPaths
            | Message::ToggleSandboxPlugins
            | Message::ToggleBufferedSandbox
            | Message::PluginRemoteGuiResult(..)
            | Message::AddPluginToTrack(..)
            | Message::OpenPluginGui(..)
            | Message::BounceSelectionToAudio
            | Message::BounceClipToAudio { .. }
            | Message::BounceComplete(..)
            | Message::QuantizeAudioClip { .. }
            | Message::QuantizeAudioClipAt { .. }
            | Message::AudioQuantizeReady { .. }
            | Message::DetectClipBpm { .. }
            | Message::ClipTransientsDetected(..)
            | Message::ClipBpmDetected { .. }
            | Message::WarpClipToProject { .. }
            | Message::ClipWarpReady { .. }
            | Message::ClipTransposeReady { .. }
            | Message::CommitAudioClipTransposeAfterDelay { .. }
            | Message::ClipAutoWarpReady { .. }
            | Message::ExportProject
            | Message::SetExportBitDepth(..)
            | Message::SetExportDither(..)
            | Message::SetExportFormat(..)
            | Message::SetExportMp3Rate(..)
            | Message::SetExportArtist(..)
            | Message::ExportDawProject
            | Message::ToggleTrackFreeze(..)
            | Message::BounceTrackInPlace(..)
            | Message::ToggleSelectedTrackFreeze
            | Message::AudioCatalogScanned(..)
            | Message::RenameSelectedTrack
            | Message::ChannelNamePressed(..)
            | Message::RenameFocusChecked(..)
            | Message::ToggleSelectedTrackTakeLanes
            | Message::HeaderPressed(..)
            | Message::HeaderDragOver(..)
            | Message::HeaderDragLeft(..)
            | Message::EndHeaderDrag
            | Message::HeaderAtEdge(..)
            | Message::DeviceGrabbed { .. }
            | Message::DeviceTitlePressed(..)
            | Message::DeviceDragOver(..)
            | Message::RackDeviceGrabbed { .. }
            | Message::RackDeviceEntered { .. }
            | Message::RackDeviceLeft { .. }
            | Message::EndDeviceDrag
            | Message::AddSelectionToSelectedGroup
            | Message::BounceSelectedTrackInPlace
            | Message::ExportStems
            | Message::StemFolderSelected(..)
            | Message::ExportMidi
            | Message::MidiExportPathSelected(..)
            | Message::ExportSceneMidi
            | Message::SceneMidiExportPathSelected(..)
            | Message::DawProjectExportPathSelected(..)
            | Message::DawProjectExported(..)
            | Message::ExportPathSelected(..)
            | Message::ExportComplete(..) => {}
        }
        Task::none()
    }
}
