use iced::Task;


use crate::message::Message;

use super::*;

impl App {
    pub(in crate::app) fn update_part_2(
        &mut self,
        message: Message,
        undo_gesture: Option<crate::state::UndoGestureId>,
        owns_project_transaction: bool,
    ) -> Task<Message> {
        match message {
            // -- Workspace --

            // -- Zoom / scroll --

            // -- Snap grid --

            // -- File menu --
            Message::ConvertAudioToMidi {
                track_id,
                clip_id,
                reading,
            } => return self.convert_audio_to_midi(track_id, clip_id, reading),
            Message::AudioToMidiRead {
                track_id,
                clip_id,
                reading,
                source,
                notes,
            } => self.on_audio_to_midi_read(track_id, clip_id, reading, &source, notes),
            Message::TogglePitchView { track_id, clip_id } => {
                return self.toggle_pitch_view(track_id, clip_id)
            }
            Message::EditPitchNote {
                location,
                track_id,
                clip_id,
                note,
                edit,
            } => return self.edit_pitch_note(location, track_id, clip_id, note, edit),
            Message::PitchEdited {
                location,
                track_id,
                clip_id,
                result,
            } => return self.on_pitch_edited(location, track_id, clip_id, result),
            Message::PitchNotesRead {
                clip_id,
                source,
                notes,
            } => self.on_pitch_notes_read(clip_id, &source, notes),
            Message::SeparateStems { track_id, clip_id } => {
                return self.separate_stems(track_id, clip_id)
            }
            Message::CancelStems => {
                if let Some(job) = &self.stem_job {
                    job.cancel();
                    self.state.status_text = format!("Cancelling the stems of '{}'…", job.clip);
                }
            }
            Message::StemsSeparated {
                track_id,
                clip_id,
                source,
                stems,
            } => self.on_stems_separated(track_id, clip_id, &source, stems),
            Message::ImportLauncherClip { track_id, row } => {
                let source = self
                    .state
                    .browser
                    .take_drag_sources()
                    .into_iter()
                    .next()
                    .or_else(|| self.state.browser.selected_source.clone());
                self.state.browser.cancel_media_drag();
                if let Some(source) = source {
                    return self.dispatch_drop_for_target(
                        source,
                        crate::message::BrowserImportTarget::LauncherClipAt { track_id, row },
                    );
                }
                self.state.status_text =
                    "Select a sample in the Browser, then add it to a Clip slot".into();
                self.state.browser.open = true;
            }
            Message::ImportLauncherClipOnNewTrack { row } => {
                let source = self.state.browser.take_drag_sources().into_iter().next();
                self.state.browser.cancel_media_drag();
                if let Some(source) = source {
                    return self.dispatch_drop_for_target(
                        source,
                        crate::message::BrowserImportTarget::LauncherNewTrackAt { row },
                    );
                }
            }
            Message::OpenProject => {
                return self.route_open_project();
            }
            Message::OpenBackup => {
                return self.route_open_backup();
            }
            Message::SaveProject => {
                return self.route_save_project();
            }
            Message::SaveProjectAs => {
                return self.route_save_project_as();
            }
            Message::ProjectOpenPathSelected(path) => {
                return self.route_project_open_path_selected(path);
            }
            Message::ProjectSavePathSelected(path) => {
                return self.route_project_save_path_selected(path);
            }
            Message::ProjectLoaded { path, result } => {
                return self.route_project_loaded(path, *result);
            }
            Message::ProjectSaved(result) => {
                return self.route_project_saved(*result);
            }
            Message::RemotePluginStatesCaptured(captured) => {
                return self.route_remote_states_captured(*captured);
            }
            Message::Welcome(message) => return self.route_welcome(message),
            Message::SaveAsTemplate => {
                return self.route_welcome(crate::domains::welcome::WelcomeMsg::NameTemplate);
            }
            Message::TemplateSaved(result) => self.route_template_saved(result),
            Message::ProjectSampleRateConverted(converted) => {
                self.finish_sample_rate_conversion(*converted);
            }

            // -- About --
            message @ (Message::OpenAbout
            | Message::OpenUrl(..)
            | Message::UrlOpened(..)
            | Message::WindowCloseRequested
            | Message::CloseConfirmSave
            | Message::CloseConfirmDiscard
            | Message::CloseConfirmCancel
            | Message::OpenSettings
            | Message::CloseSettings
            | Message::SelectSettingsTab(..)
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
            | Message::AddPluginToTrack(..)
            | Message::OpenPluginGui(..)
            | Message::PluginRemoteGuiResult(..)
            | Message::ToggleCheckForUpdates
            | Message::CheckForUpdatesNow
            | Message::UpdateCheckCompleted(..)
            | Message::DismissUpdateNotice
            | Message::OpenReleasesPage
            | Message::InstallUpdate
            | Message::UpdateInstalled(_)
            | Message::RestartAfterUpdate
            | Message::RescanMidiInputs
            | Message::OpenMidiInput(..)
            | Message::CloseMidiInput
            | Message::CloseMidiPort(..)
            | Message::SelectTheme(..)
            | Message::RescanThemes
            | Message::ThemeSaveNameChanged(..)
            | Message::SaveCurrentTheme
            | Message::RewarpAllClips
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
            | Message::PreviewLocalEntry(..)
            | Message::StopBrowserPreview
            | Message::SeekBrowserPreview(..)
            | Message::ToggleAuditionEnabled
            | Message::SetAuditionGain(..)
            | Message::SetAuditionMode(..)
            | Message::EscapePressed
            | Message::DropSampleOnArrangement { .. }
            | Message::DropSampleOnEmptyArrangement
            | Message::MidiFileRead { .. }
            | Message::ChooseMidiFileLayout(..)
            | Message::DropSampleOnDrumPad { .. }
            | Message::DropSampleOnSampler { .. }
            | Message::DropSampleOnDrumRack { .. }
            | Message::DropSampleOnDevicePanel { .. }
            | Message::LocalSamplePreviewReady(..)
            | Message::BrowserWaveformReady(..)
            | Message::BrowserLoopFitReady(..)
            | Message::BrowserMidiPreviewReady { .. }
            | Message::BrowserAuditionReady { .. }
            | Message::BrowserAuditionHeadReady { .. }
            | Message::BrowserAuditionWholeReady { .. }
            | Message::BrowserPreviewPrefetched { .. }
            | Message::ImportSelectedBrowserSampleToArrangement
            | Message::SelectAdjacentBrowserResult(..)
            | Message::ReplaySelectedBrowserSample
            | Message::BrowserSampleDecoded(..)
            | Message::BrowserImportPrepared { .. }
            | Message::ClipAutoWarpReady { .. }
            | Message::BrowserSampleDecodeError(..)
            | Message::OpenQuickAdd
            | Message::CloseQuickAdd
            | Message::QuickAddQueryChanged(..)
            | Message::QuickAddMove(..)
            | Message::QuickAddSetKind(..)
            | Message::QuickAddSubmit
            | Message::QuickAddDevice(..)
            | Message::BeginShortcutCapture(..)
            | Message::ResetShortcut(..)) => return self.update_services(message),
            Message::BounceSelectionToAudio => {
                if !self.state.arrangement.time_selection_active
                    || self.state.arrangement.selection_end_beats
                        <= self.state.arrangement.selection_start_beats
                {
                    self.state.status_text = "No time selection active".to_string();
                    return Task::none();
                }
                let start = self
                    .state
                    .transport
                    .beats_to_samples(self.state.arrangement.selection_start_beats);
                let end = self
                    .state
                    .transport
                    .beats_to_samples(self.state.arrangement.selection_end_beats);
                return self.dispatch_bounce(
                    foniq_engine::render::BounceMode::Master,
                    (start, end),
                    start,
                    format!(
                        "Selection {:.2}–{:.2}",
                        self.state.arrangement.selection_start_beats,
                        self.state.arrangement.selection_end_beats
                    ),
                );
            }
            Message::BounceClipToAudio {
                track_id,
                clip_id,
                is_note_clip,
            } => {
                return self.handle_bounce_clip_to_audio(track_id, clip_id, is_note_clip);
            }
            Message::BounceComplete(Ok(outcome)) => {
                self.finish_export_runtime();
                self.finalize_bounce(outcome);
            }
            Message::BounceComplete(Err(err)) => {
                self.pending_track_render = None;
                self.finish_export_runtime();
                self.state.status_text = format!("Bounce error: {err}");
            }
            other => return self.update_part_3(other, undo_gesture, owns_project_transaction),
        }
        Task::none()
    }
}
