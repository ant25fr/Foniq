//! The sample browser: entries, previews and audition.

use super::*;

impl App {
    pub(in crate::app) fn on_click_local_browser_entry(
        &mut self,
        source: MediaSourceRef,
    ) -> Task<Message> {
        if self.state.browser.drag_source.is_some() {
            self.state.browser.cancel_media_drag();
            self.state.status_text = "Drag cancelled".into();
            return Task::none();
        }
        self.state.browser.selected_extra.clear();
        if DragMedia::of(&source) == DragMedia::Midi {
            return self.select_midi_file(source);
        }
        let changed = self.state.browser.select_source(source.clone());
        if changed {
            if let MediaSourceRef::LocalFile { path } = source.clone() {
                if let Some(cached) = self.state.browser.cached_preview(&path) {
                    if self.state.browser.audition_enabled {
                        let generation = self.state.browser.begin_audition_load(&source);
                        return self.update(Message::LocalSamplePreviewReady(
                            source,
                            generation,
                            Ok(cached),
                        ));
                    }
                    self.state.browser.begin_waveform_load(&source);
                    return self.update(Message::BrowserWaveformReady(source, Ok(cached)));
                }
                if self.state.browser.audition_enabled {
                    let generation = self.state.browser.begin_audition_load(&source);
                    self.state.status_text = "Preparing Audition...".to_string();
                    return self.decode_for_audition(source, generation, path);
                }
                self.state.browser.begin_waveform_load(&source);
                return Task::perform(decode_local_for_preview_async(path), move |result| {
                    Message::BrowserWaveformReady(
                        source.clone(),
                        result.map(|(audio, _name)| crate::message::AnalysedBrowserAudio {
                            audio,
                            loop_fit: None,
                        }),
                    )
                });
            }
        } else {
            return self.replay_selected_browser_sample();
        }
        Task::none()
    }

    /// A result row was released without starting a drag. Plain releases
    /// keep the historical click behavior (select + preview); Ctrl toggles
    /// the row in a multi-selection, Shift ranges from the anchor, and a
    /// rapid second release is a double-click that imports the row.
    pub(in crate::app) fn on_browser_entry_released(
        &mut self,
        source: MediaSourceRef,
        ctrl: bool,
        shift: bool,
    ) -> Task<Message> {
        let is_double = if ctrl || shift {
            self.state.browser.entry_double_click.clear();
            false
        } else {
            let now = std::time::Instant::now();
            let position = iced::Point::new(self.state.view.cursor_x, self.state.view.cursor_y);
            let double = self.state.browser.entry_double_click.press(
                now,
                position,
                std::time::Duration::from_millis(450),
                Some(8.0),
            );
            if double {
                self.state.browser.entry_double_click.clear();
            }
            double
        };
        if is_double {
            return self.on_browser_entry_double_clicked(source);
        }
        if ctrl || shift {
            return self.select_browser_entry_modified(source, ctrl, shift);
        }
        self.update(Message::ClickLocalBrowserEntry(source))
    }

    /// Ctrl toggles a row in the multi-selection; Shift selects the range
    /// from the primary (anchor) row to `source` over the visible results.
    pub(super) fn select_browser_entry_modified(
        &mut self,
        source: MediaSourceRef,
        ctrl: bool,
        shift: bool,
    ) -> Task<Message> {
        let visible = self.visible_browser_results();
        let browser = &mut self.state.browser;
        if shift {
            if let Some(anchor) = browser.selected_source.clone() {
                let anchor_pos = visible.iter().position(|s| *s == anchor);
                let target_pos = visible.iter().position(|s| *s == source);
                if let (Some(a), Some(b)) = (anchor_pos, target_pos) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    browser.selected_extra.clear();
                    for item in &visible[lo..=hi] {
                        if *item != anchor {
                            browser.selected_extra.insert(item.clone());
                        }
                    }
                    return Task::none();
                }
            }
            return Task::none();
        }
        if ctrl {
            if browser.selected_source.as_ref() == Some(&source) {
                // Removing the primary promotes the first extra listed.
                let next = visible
                    .iter()
                    .find(|item| browser.selected_extra.contains(item))
                    .or_else(|| browser.selected_extra.iter().next())
                    .cloned();
                let Some(next) = next else {
                    browser.clear_selection();
                    return Task::none();
                };
                browser.selected_extra.remove(&next);
                return self.select_browser_source_quietly(next);
            } else if browser.selected_extra.contains(&source) {
                browser.selected_extra.remove(&source);
            } else if browser.selected_source.is_none() {
                return self.select_browser_source_quietly(source);
            } else {
                browser.selected_extra.insert(source);
            }
        }
        Task::none()
    }

    /// Selects `source` and reads it for the footer without playing it. A
    /// selection left unread could not be played by clicking it again.
    pub(super) fn select_browser_source_quietly(
        &mut self,
        source: MediaSourceRef,
    ) -> Task<Message> {
        if !self.state.browser.select_source(source.clone()) {
            return Task::none();
        }
        match DragMedia::of(&source) {
            DragMedia::Midi => self.read_midi_preview(source, false),
            DragMedia::Audio => self.apply_browser_action(crate::domains::browser::BrowserAction {
                load_waveform: Some(source),
                ..Default::default()
            }),
        }
    }

    /// Double-click on a row: select it, then add it to the project at the
    /// playhead (selected track when it can take it, else a new track).
    pub(in crate::app) fn on_browser_entry_double_clicked(
        &mut self,
        source: MediaSourceRef,
    ) -> Task<Message> {
        let selection = self.update(Message::ClickLocalBrowserEntry(source.clone()));
        self.state.browser.push_recent(source.clone());
        self.persist_ui_settings();
        let import = self.handle_import_selected_browser_sample_to_arrangement();
        Task::batch([selection, import])
    }

    /// Right-click on a row: make it the selection when it is not part of
    /// one, then open its context menu at the cursor.
    pub(in crate::app) fn on_browser_entry_right_pressed(
        &mut self,
        source: MediaSourceRef,
    ) -> Task<Message> {
        if !self.state.browser.is_selected(&source) {
            self.state.browser.selected_extra.clear();
        }
        let read = if self.state.browser.is_selected(&source) {
            Task::none()
        } else {
            self.select_browser_source_quietly(source.clone())
        };
        let x = self.state.view.cursor_x;
        let y = self.state.view.cursor_y;
        let menu = self.update(Message::View(
            crate::domains::view::ViewMsg::ShowContextMenu {
                x,
                y,
                target: crate::state::ContextMenuTarget::BrowserEntry { source },
            },
        ));
        Task::batch([read, menu])
    }

    pub(in crate::app) fn on_browser_entry_hover(
        &mut self,
        source: Option<MediaSourceRef>,
    ) -> Task<Message> {
        self.state.browser.hovered_source = source;
        Task::none()
    }

    /// The row's play button: stop when this row is the one playing,
    /// otherwise select it and start its preview.
    pub(in crate::app) fn on_toggle_browser_row_audition(
        &mut self,
        source: MediaSourceRef,
    ) -> Task<Message> {
        if self.state.browser.audition_playing
            && self.state.browser.selected_source.as_ref() == Some(&source)
        {
            self.stop_browser_audition();
            self.state.browser.audition_playing = false;
            self.state.status_text = "Preview stopped".into();
            return Task::none();
        }
        self.update(Message::PreviewLocalEntry(source))
    }

    pub(in crate::app) fn on_preview_local_entry(
        &mut self,
        source: MediaSourceRef,
    ) -> Task<Message> {
        if DragMedia::of(&source) == DragMedia::Midi {
            return self.preview_midi_file(source);
        }
        self.state.browser.select_source(source.clone());
        if let Some(raw) = self.state.browser.waveform_for_source(&source) {
            return self.play_browser_mode(source, raw);
        }
        let generation = self.state.browser.begin_audition_load(&source);
        if let MediaSourceRef::LocalFile { path } = source.clone() {
            if let Some(cached) = self.state.browser.cached_preview(&path) {
                return self.update(Message::LocalSamplePreviewReady(
                    source,
                    generation,
                    Ok(cached),
                ));
            }
            self.state.status_text = "Preparing Audition...".to_string();
            return self.decode_for_audition(source, generation, path);
        }
        Task::none()
    }

    pub(in crate::app) fn on_stop_browser_preview(&mut self) -> Task<Message> {
        self.stop_browser_audition();
        self.state.status_text = "Audition stopped".to_string();
        Task::none()
    }

    /// A click or drag on the preview waveform: seek the playing voice,
    /// or remember the position for the next Play when stopped.
    pub(in crate::app) fn on_seek_browser_preview(&mut self, fraction: f32) -> Task<Message> {
        let fraction = fraction.clamp(0.0, 1.0);
        let Some(audio) = self.state.browser.waveform_audio.clone() else {
            return Task::none();
        };
        let frames = audio.num_frames();
        if frames == 0 {
            return Task::none();
        }
        let position = ((fraction as f64) * (frames as u64) as f64) as u64;
        let position = position.min(frames.saturating_sub(1) as u64);
        self.state.browser.audition_position_frames = position;
        if self.state.browser.audition_playing {
            self.send_command(EngineCommand::SeekAudition {
                position_frames: position,
            });
        } else {
            // The next audition of this sample starts there.
            self.state.browser.audition_start_at = Some(position);
        }
        Task::none()
    }

    pub(in crate::app) fn on_toggle_audition_enabled(&mut self) -> Task<Message> {
        let enabled = self.state.browser.toggle_audition_enabled();
        if !enabled {
            self.stop_browser_audition();
        }
        self.persist_ui_settings();
        self.state.status_text = if enabled {
            "Selection Audition enabled".into()
        } else {
            "Selection Audition disabled; explicit Play remains available".into()
        };
        Task::none()
    }

    pub(in crate::app) fn on_set_audition_mode(
        &mut self,
        mode: crate::state::AuditionMode,
    ) -> Task<Message> {
        if self.state.browser.audition_mode == mode {
            return Task::none();
        }
        // A mode switch supersedes only in-flight preparation. The current
        // voice keeps playing until the Audition Bus crossfades the requested
        // treatment, so RAW/WARP never introduces a needless gap.
        self.state.browser.cancel_audition_preparation();
        self.state.browser.audition_mode = mode;
        let Some(source) = self.state.browser.selected_source.clone() else {
            return Task::none();
        };
        if self.audition_read_midi_file(&source) {
            return Task::none();
        }
        let Some(raw) = self.state.browser.waveform_audio.clone() else {
            self.state.status_text = "Select a source to audition".into();
            return Task::none();
        };
        self.continue_playing_here();
        self.play_browser_mode(source, raw)
    }
}
