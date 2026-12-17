use iced::Task;

use crate::domains::arrangement::ArrangementMsg;
use foniq_engine::commands::EngineCommand;

use crate::message::Message;

use super::*;

impl App {
    pub(in crate::app) fn update_part_3(
        &mut self,
        message: Message,
        undo_gesture: Option<crate::state::UndoGestureId>,
        owns_project_transaction: bool,
    ) -> Task<Message> {
        match message {
            // -- Quantize --
            message @ (Message::QuantizeAudioClip { .. }
            | Message::QuantizeAudioClipAt { .. }
            | Message::AudioQuantizeReady { .. }
            | Message::DetectClipBpm { .. }
            | Message::ClipTransientsDetected(..)
            | Message::ClipBpmDetected { .. }
            | Message::WarpClipToProject { .. }
            | Message::ClipWarpReady { .. }
            | Message::ClipTransposeReady { .. }
            | Message::CommitAudioClipTransposeAfterDelay { .. }) => {
                return self.update_audio_edits(message, undo_gesture)
            }
            Message::SetExportDither(dither) => {
                self.state.export_dither = dither;
                self.persist_ui_settings();
            }
            Message::SetExportBitDepth(depth) => {
                self.state.export_bit_depth = depth;
                self.persist_ui_settings();
            }
            Message::SetExportMp3Rate(rate) => {
                self.state.export_mp3_rate = rate;
                self.persist_ui_settings();
            }
            Message::SetExportArtist(artist) => {
                self.state.export_artist = artist;
                self.persist_ui_settings();
            }
            Message::SetExportFormat(format) => {
                self.state.export_format = format;
                self.persist_ui_settings();
            }
            Message::ExportProject => {
                let format = self.state.export_format;
                let extension = format.extension();
                let default_name = self
                    .state
                    .project
                    .current_path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|n| format!("{}.{extension}", n.to_string_lossy()))
                    .unwrap_or_else(|| format!("foniq-export.{extension}"));
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title("Export Audio")
                            .set_file_name(&default_name)
                            .add_filter(format.label(), &[extension])
                            .save_file()
                            .await;
                        handle.map(|file| file.path().to_path_buf())
                    },
                    Message::ExportPathSelected,
                );
            }
            Message::ToggleTrackFreeze(track) => return self.toggle_track_freeze(track),
            Message::BounceTrackInPlace(track) => return self.request_bounce_in_place(track),
            Message::ConfirmBounceInPlace => {
                if let Some(track) = self.state.view.bounce_confirm.take() {
                    return self.render_track_in_place(track, true);
                }
            }
            Message::CancelBounceInPlace => self.state.view.bounce_confirm = None,
            Message::AddSelectionToSelectedGroup => {
                if let Some(group) = self.state.arrangement.selected_track {
                    return self.update(Message::Arrangement(
                        crate::domains::arrangement::ArrangementMsg::AddSelectionToGroup(group),
                    ));
                }
            }
            Message::HeaderPressed(track) => return self.press_header(track),
            Message::HeaderDragOver(target) => self.drag_header_over(target),
            Message::HeaderDragLeft(row) => self.drag_header_off(row),
            Message::EndHeaderDrag => return self.drop_header(),
            Message::HeaderAtEdge(edge) => self.drag_header_to_edge(edge),
            Message::DeviceGrabbed {
                track_id,
                effect_id,
            } => {
                self.grab_device(track_id, effect_id);
                let device = foniq_core::effect::FoldedDevice {
                    track_id,
                    effect_id: Some(effect_id),
                    midi: false,
                    modulators: false,
                };
                self.press_device_title(device, std::time::Instant::now());
            }
            Message::DeviceTitlePressed(device) => {
                self.press_device_title(device, std::time::Instant::now());
            }
            Message::DeviceDragOver(gap) => self.drag_device_over(gap),
            Message::RackDeviceGrabbed {
                track_id,
                effect_id,
                chain,
                device,
            } => return self.grab_rack_device(track_id, effect_id, chain, device),
            Message::RackDeviceEntered {
                effect_id,
                chain,
                device,
            } => self.enter_rack_device(effect_id, chain, device),
            Message::RackDeviceLeft {
                effect_id,
                chain,
                device,
            } => self.leave_rack_device(effect_id, chain, device),
            Message::EndDeviceDrag => return self.drop_device(),
            Message::AudioCatalogScanned(backend, result) => {
                return self.handle_audio_catalog_scanned(backend, result);
            }
            Message::ToggleSelectedTrackTakeLanes => {
                if let Some(track_id) = self.state.arrangement.selected_track {
                    return self.update(Message::Arrangement(ArrangementMsg::ToggleTakeLanes(
                        track_id,
                    )));
                }
                self.state.status_text = "Select a track to show its takes".into();
            }
            Message::RenameFocusChecked(focused) => {
                return self.on_rename_focus_checked(focused);
            }
            Message::ChannelNamePressed(track_id) => {
                return self.on_channel_name_pressed(track_id, std::time::Instant::now());
            }
            Message::RenameSelectedTrack => {
                let channel = self
                    .state
                    .arrangement
                    .selected_track
                    .filter(|id| !id.is_master())
                    .and_then(|id| self.state.project_tracks.sender(id))
                    .map(|channel| (channel.id, channel.name.clone()));
                if let Some((track_id, name)) = channel {
                    return self.update(Message::View(ViewMsg::StartEditingTrackName {
                        track_id,
                        name,
                    }));
                }
                self.state.status_text = "Select a track to rename".into();
            }
            Message::ToggleSelectedTrackFreeze => {
                if let Some(track) = self.state.arrangement.selected_track {
                    return self.toggle_track_freeze(track);
                }
            }
            Message::BounceSelectedTrackInPlace => {
                if let Some(track) = self.state.arrangement.selected_track {
                    return self.request_bounce_in_place(track);
                }
            }
            Message::ExportStems => return super::stem_export::pick_stem_folder(),
            Message::StemFolderSelected(folder) => return self.export_stems(folder),
            Message::ExportMidi => return self.pick_midi_export_path(),
            Message::MidiExportPathSelected(path) => self.export_midi(path),
            Message::ExportSceneMidi => return self.pick_scene_midi_export_path(),
            Message::SceneMidiExportPathSelected(path) => self.export_scene_midi(path),
            Message::ExportDawProject => {
                let default_name = self
                    .state
                    .project
                    .current_path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|n| format!("{}.dawproject", n.to_string_lossy()))
                    .unwrap_or_else(|| "Untitled.dawproject".to_string());
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new()
                            .set_title("Export DAWproject")
                            .set_file_name(&default_name)
                            .add_filter("DAWproject", &["dawproject"])
                            .save_file()
                            .await;
                        handle.map(|file| file.path().to_path_buf())
                    },
                    Message::DawProjectExportPathSelected,
                );
            }
            Message::DawProjectExportPathSelected(path) => {
                let Some(mut path) = path else {
                    return Task::none();
                };
                if !foniq_project::dawproject::is_dawproject(&path) {
                    path = foniq_core::saved_file::with_file_extension(path, "dawproject", &[]);
                }
                let project = self.project_for_save();
                let container = self
                    .state
                    .project
                    .current_path
                    .clone()
                    .filter(|p| foniq_project::is_container_path(p));
                self.state.status_text = format!("Exporting {}...", path.display());
                let processed = self.processed_arrange_clips();
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let media = super::daw_export::export_media(&processed);
                            foniq_project::dawproject::export_with(
                                &project,
                                container.as_deref(),
                                &path,
                                &media,
                            )
                            .map(|skipped| (path, skipped))
                            .map_err(|e| e.to_string())
                        })
                        .await
                        .map_err(|e| format!("export task failed: {e}"))?
                    },
                    Message::DawProjectExported,
                );
            }
            Message::DawProjectExported(result) => {
                self.state.status_text = match result {
                    Ok((path, skipped)) if skipped.is_empty() => {
                        format!("Exported DAWproject: {}", path.display())
                    }
                    Ok((path, skipped)) => format!(
                        "Exported DAWproject: {} ({} audio clip(s) without readable media skipped)",
                        path.display(),
                        skipped.len()
                    ),
                    Err(err) => format!("DAWproject export failed: {err}"),
                };
            }
            Message::ExportPathSelected(path) => {
                return self.handle_export_path_selected(path);
            }
            Message::ExportComplete(Ok(path)) => {
                self.finish_export_runtime();
                self.state.status_text = format!("Exported: {}", path.display());
            }
            Message::ExportComplete(Err(err)) => {
                self.finish_export_runtime();
                self.state.status_text =
                    format!("Export failed — {err}. No destination WAV was written.");
            }

            // -- Engine events --
            Message::Tick => {
                self.show_midi_out_reports();
                let tick = self.handle_tick();
                let link = self.poll_link();
                return Task::batch([
                    tick,
                    link,
                    self.scroll_dragged_chain(),
                    self.scroll_dragged_header(),
                ]);
            }
            Message::MidiArrived => self.poll_midi_input(),
            Message::DesktopPointerWindow { window, scale } => {
                self.on_desktop_pointer_window(window, scale);
            }
            Message::DesktopPointerProbed { x, under } => {
                return self.on_desktop_pointer_probed(x, under);
            }
            Message::ToggleMulticore => {
                self.state.multicore = !self.state.multicore;
                self.send_command(EngineCommand::SetMulticore(self.state.multicore));
                self.persist_ui_settings();
            }
            Message::ToggleLoudnessRestarts => {
                self.state.loudness_restarts = !self.state.loudness_restarts;
                self.send_command(EngineCommand::SetLoudnessRestarts(
                    self.state.loudness_restarts,
                ));
                self.persist_ui_settings();
            }
            Message::KeepVisualMixView(view) => self.visual_mix_view = view,
            Message::ClearClipWitness(track_id) => {
                self.track_clip_at.remove(&track_id);
            }
            Message::ResetLoudness => {
                self.state.loudness = Default::default();
                self.send_command(EngineCommand::ResetLoudness);
            }
            other => return self.update_part_4(other, undo_gesture, owns_project_transaction),
        }
        Task::none()
    }
}
