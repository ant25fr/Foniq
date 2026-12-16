//! Media, sample-browser, and engine-event message handlers.
//! Split from update.rs; each method backs one arm of the App::update match.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::browser::{BrowserMsg, DragMedia};
use crate::domains::device_panel_drop::DevicePanelDrop;
use crate::domains::piano_roll::PianoRollMsg;
use crate::domains::view::ViewMsg;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::track::MediaSourceRef;

use crate::message::{BrowserImportTarget, Message};

use super::*;

#[path = "update_media_samples.rs"]
mod samples;

#[path = "update_media_browser.rs"]
mod browser;

impl App {
    fn text_field_editing(&self) -> bool {
        self.state.view.editing_track_name.is_some()
            || self.state.view.editing_clip_name.is_some()
            || self.state.view.editing_take_lane.is_some()
            || self.state.view.editing_scene.is_some()
    }

    /// Delete/Backspace, resolved against whatever the user is actually
    /// editing.
    ///
    /// The priority ladder below reads the focused timeline, so the focus gate
    /// has to come first: a Delete over the Clips grid does not mean the notes
    /// of the editor beside it.
    pub(super) fn on_delete_key_pressed(&mut self) -> Task<Message> {
        // Never delete anything while a text field is being
        // edited; backspace belongs to the text there.
        if self.text_field_editing() {
            return Task::none();
        }
        if !self.editor_shortcuts_have_focus() {
            return Task::none();
        }
        // Priority 1: a selected automation point.
        if self.state.automation_ui.selected.is_some() {
            return self.update(Message::Automation(
                crate::domains::automation::AutomationMsg::DeleteSelectedPoint,
            ));
        }
        // Priority 2: the selected Audio Clip marker.
        if let Some((track_id, clip_id, source_frame)) =
            self.state.active_timeline_editor().selected_warp_marker
        {
            return self.update(Message::Arrangement(ArrangementMsg::RemoveWarpMarker {
                track_id,
                clip_id,
                source_frame,
            }));
        }
        if let Some((track_id, clip_id, source_frame)) = self
            .state
            .active_timeline_editor()
            .selected_transient_marker
        {
            return self.update(Message::Arrangement(
                ArrangementMsg::RemoveTransientMarker {
                    track_id,
                    clip_id,
                    source_frame,
                },
            ));
        }
        // Priority 3: selected notes in the open piano roll.
        if let Some((track_id, clip_id)) = self.shown_note_clip() {
            let has_selection = self
                .state
                .active_timeline_content(track_id)
                .and_then(|content| content.note_clips.iter().find(|c| c.id == clip_id))
                .is_some_and(|c| !c.selected_notes.is_empty());
            if has_selection {
                return self.update(Message::PianoRoll(PianoRollMsg::RemoveSelectedNotes(
                    track_id, clip_id,
                )));
            }
        }
        // Priority 4: selected arrangement clips.
        if !self
            .state
            .active_timeline_editor()
            .selected_clips
            .is_empty()
        {
            return self.update(Message::Arrangement(ArrangementMsg::DeleteSelectedClip));
        }
        // Priority 5: the automation Clip last pressed on its bar.
        if self.state.automation_ui.picked_clip.is_some() {
            return self.update(Message::Automation(
                crate::domains::automation::AutomationMsg::DeletePickedClip,
            ));
        }
        Task::none()
    }

    /// The note clip opened in a piano roll that is on screen.
    fn shown_note_clip(&self) -> Option<(TrackId, foniq_core::id::ClipId)> {
        self.state
            .active_timeline_editor()
            .selected_note_clip
            .filter(|_| self.clip_tab_shown())
    }

    /// The automation Clip pressed on its bar stops being what Delete and
    /// Command+D act on once something else is chosen.
    pub(super) fn forget_picked_automation_clip(&mut self, message: &Message) {
        let chose_else = matches!(
            message,
            Message::Arrangement(
                ArrangementMsg::SelectTrack(_)
                    | ArrangementMsg::SelectArrangementClip { .. }
                    | ArrangementMsg::ToggleChannelSelection(_)
                    | ArrangementMsg::SelectChannelRange(_)
                    | ArrangementMsg::MarqueeSelect { .. }
                    | ArrangementMsg::SelectAllClips
            ) | Message::View(crate::domains::view::ViewMsg::SwitchWorkspace(_))
        );
        if chose_else {
            self.state.automation_ui.picked_clip = None;
        }
    }

    /// Command+D, resolved against whatever the user is actually editing.
    ///
    /// Mirrors [`Self::on_delete_key_pressed`]: the focus gate first, then
    /// the selected notes of the open piano roll, then the selected clips.
    pub(super) fn on_duplicate_pressed(&mut self) -> Task<Message> {
        // A text field owns Command+D for its own purposes.
        if self.text_field_editing() {
            return Task::none();
        }
        // Priority 1: selected notes in the open piano roll.
        if let Some((track_id, clip_id)) = self.shown_note_clip() {
            let has_selection = self
                .state
                .active_timeline_content(track_id)
                .and_then(|content| content.note_clips.iter().find(|c| c.id == clip_id))
                .is_some_and(|c| !c.selected_notes.is_empty());
            if has_selection {
                return self.update(Message::PianoRoll(PianoRollMsg::DuplicateSelectedNotes {
                    track_id,
                    clip_id,
                }));
            }
        }
        // Priority 2: selected arrangement clips.
        if !self
            .state
            .active_timeline_editor()
            .selected_clips
            .is_empty()
        {
            return self.update(Message::Arrangement(ArrangementMsg::DuplicateSelectedClip));
        }
        // Priority 3: the automation Clip last pressed on its bar (pressing it
        // empties the clip selection, so a later selection wins above).
        if self.state.automation_ui.picked_clip.is_some() {
            return self.update(Message::Automation(
                crate::domains::automation::AutomationMsg::DuplicatePickedClip,
            ));
        }
        Task::none()
    }
    /// Command+A, resolved against whatever the user is actually editing.
    ///
    /// Mirrors [`Self::on_delete_key_pressed`]: the focus gate first, then the
    /// explicitly opened piano roll, then the focused timeline's clips. Unlike
    /// Delete this cannot key off an existing selection, since the point of
    /// the shortcut is to create one, so it asks which editor was last opened
    /// rather than which one holds a selection. Selecting everything must not
    /// escalate the target on a second press.
    pub(super) fn on_select_all_pressed(&mut self) -> Task<Message> {
        // A text field owns Command+A for its own contents.
        if self.text_field_editing() {
            return Task::none();
        }
        if self.state.view.workspace == crate::state::Workspace::Mix {
            return self.update(Message::Arrangement(ArrangementMsg::SelectAllChannels));
        }
        if !self.editor_shortcuts_have_focus() {
            return Task::none();
        }

        if let Some((track_id, clip_id)) = self.focused_piano_roll_clip() {
            return self.update(Message::PianoRoll(PianoRollMsg::SelectAllNotes(
                track_id, clip_id,
            )));
        }

        self.update(Message::Arrangement(ArrangementMsg::SelectAllClips))
    }

    /// The same sample is about to be heard another way (Raw, Warp): the new
    /// treatment goes on from the place the playing one has reached.
    pub(super) fn continue_playing_here(&mut self) {
        let browser = &mut self.state.browser;
        browser.audition_continues = browser.audition_playing;
    }

    pub(super) fn on_escape_pressed(&mut self) -> Task<Message> {
        if self.state.project.close_confirm_open {
            return self.update(Message::CloseConfirmCancel);
        }
        if self
            .state
            .arrangement
            .pending_project_track_deletion
            .is_some()
        {
            return self.update(Message::Arrangement(
                crate::domains::arrangement::ArrangementMsg::CancelRemoveTrack,
            ));
        }
        if self.state.view.transient_analysis_dialog.take().is_some() {
            return Task::none();
        }
        if self.state.view.drum_rack_slice_dialog.take().is_some() {
            return Task::none();
        }
        if self.state.view.bounce_confirm.take().is_some() {
            return Task::none();
        }
        if self.state.view.midi_file_layout_choice.is_some() {
            self.on_choose_midi_file_layout(None);
            return Task::none();
        }
        // Settings sit under the dialogs above, as they are drawn.
        if self.state.settings_open {
            return self.update(Message::CloseSettings);
        }
        if !self
            .state
            .active_timeline_editor()
            .audio_clip_inspector_edits
            .is_empty()
        {
            self.state
                .active_timeline_editor_mut()
                .discard_audio_clip_inspector_edits();
            self.state.status_text = "Audio Clip edit cancelled".into();
            return Task::none();
        }
        if let Some(overlay) = menu_lifecycle::visible(&self.state) {
            menu_lifecycle::dismiss(&mut self.state, overlay);
            self.stop_preview_unless_welcome_open();
            return Task::none();
        }
        if self.state.grid.open.take().is_some() {
            return Task::none();
        }

        // Escape abandons any pending browser import at whatever stage it is
        // in; the shared tracker aborts attached work and rejects late output.
        self.browser_import_request.cancel();
        self.drop_gates.clear();
        if self.state.browser.audition_playing
            || self.state.browser.audition_loading
            || self.state.browser.audition_queued
        {
            self.stop_browser_audition();
            self.state.status_text = "Audition stopped".into();
        } else if self.state.browser.drag_source.is_some()
            || self.state.browser.pending_drag.is_some()
        {
            self.state.browser.cancel_media_drag();
            self.state.status_text = "Drag cancelled".into();
        } else {
            return self.update(Message::View(ViewMsg::CancelEditing));
        }
        Task::none()
    }

    /// Numbers a drop of several sources on one lane and opens its gate for
    /// the audio files, which land in the order they were selected. `None`
    /// for a source dropped alone.
    pub(super) fn begin_ordered_drop(
        &mut self,
        sources: &[MediaSourceRef],
        origin_samples: u64,
    ) -> Option<u64> {
        if sources.len() < 2 {
            return None;
        }
        let batch = self.state.browser.begin_drop_batch();
        self.state
            .browser
            .drop_origins
            .insert(batch, origin_samples);
        let audio_files = sources
            .iter()
            .filter(|source| goes_through_gate(source))
            .count();
        self.drop_gates
            .insert(batch, super::drop_gate::DropGate::new(audio_files));
        Some(batch)
    }

    pub(super) fn on_drop_sample_on_arrangement(
        &mut self,
        track_id: TrackId,
        position_samples: u64,
    ) -> Task<Message> {
        let sources = self.state.browser.take_drag_sources();
        if sources.is_empty() {
            return Task::none();
        }
        self.state.browser.cancel_media_drag();
        let ctrl = super::keyboard::command_held(
            self.state.view.held_modifiers,
            super::keyboard::ON_MACOS,
        );
        // Every source goes through the lane's own clip target, so the
        // lane's existing rules still apply (a MIDI file on an audio lane
        // is turned away, an audio file converts an empty MIDI lane).
        let sample_rate = self.state.transport.sample_rate;
        let mut tasks = Vec::new();
        if ctrl {
            // Ctrl held: one new track per source, all at the dropped beat.
            for source in sources {
                tasks.push(self.dispatch_drop_for_target(
                    source,
                    BrowserImportTarget::ArrangementNewTrackAt {
                        position_samples,
                        group: None,
                    },
                ));
            }
        } else {
            // One after another on the lane, each where the previous ends.
            let batch = self.begin_ordered_drop(&sources, position_samples);
            let mut offset = 0u64;
            let mut order = 0usize;
            for source in &sources {
                let duration = self
                    .state
                    .browser
                    .entry_duration_samples(source, sample_rate);
                tasks.push(self.dispatch_drop_for_target(
                    source.clone(),
                    BrowserImportTarget::ArrangementClipAt {
                        track_id,
                        position_samples: position_samples.saturating_add(offset),
                        batch,
                        order,
                    },
                ));
                order += usize::from(goes_through_gate(source));
                offset = offset.saturating_add(duration);
            }
        }
        Task::batch(tasks)
    }

    pub(super) fn on_drop_sample_on_empty_arrangement(&mut self) -> Task<Message> {
        let sources = self.state.browser.take_drag_sources();
        if sources.is_empty() {
            return Task::none();
        }
        let beat = match self.state.browser.drag_target.take() {
            Some(crate::state::BrowserDropTarget::EmptyArrangement { beat }) => beat,
            _ => self.state.transport.position_beats(),
        };
        self.state.browser.cancel_media_drag();
        let ctrl = super::keyboard::command_held(
            self.state.view.held_modifiers,
            super::keyboard::ON_MACOS,
        );
        let position_samples = self.state.transport.beats_to_samples(beat);
        if sources.len() == 1 {
            // A single file keeps its exact behaviour.
            let Some(source) = sources.into_iter().next() else {
                return Task::none();
            };
            let target = BrowserImportTarget::ArrangementNewTrackAt {
                position_samples,
                group: None,
            };
            return self.dispatch_drop_for_target(source, target);
        }
        // Multi-row drop on the empty area: without Ctrl, one new track per
        // media kind with the clips one after another; with Ctrl, one new
        // track per source, all at the dropped beat.
        let sample_rate = self.state.transport.sample_rate;
        let mut audio_group: Option<u64> = None;
        let mut midi_group: Option<u64> = None;
        let mut next_group = 1u64;
        let mut audio_offset = 0u64;
        let mut midi_offset = 0u64;
        let mut tasks = Vec::with_capacity(sources.len());
        for source in &sources {
            let media = crate::domains::browser::DragMedia::of(source);
            let (group, offset) = if ctrl {
                (None, 0u64)
            } else {
                let (group_slot, offset) = match media {
                    crate::domains::browser::DragMedia::Audio => {
                        (&mut audio_group, &mut audio_offset)
                    }
                    crate::domains::browser::DragMedia::Midi => (&mut midi_group, &mut midi_offset),
                };
                let group = group_slot.get_or_insert_with(|| {
                    let g = next_group;
                    next_group += 1;
                    g
                });
                let position_offset = *offset;
                *offset = offset.saturating_add(
                    self.state
                        .browser
                        .entry_duration_samples(source, sample_rate),
                );
                (Some(*group), position_offset)
            };
            let position = position_samples.saturating_add(offset);
            let target = BrowserImportTarget::ArrangementNewTrackAt {
                position_samples: position,
                group,
            };
            tasks.push(self.dispatch_drop_for_target(source.clone(), target));
        }
        Task::batch(tasks)
    }

    pub(super) fn on_drop_sample_on_sampler(&mut self, track_id: TrackId) -> Task<Message> {
        let Some(source) = self.state.browser.drag_source.take() else {
            return Task::none();
        };
        self.state.browser.cancel_media_drag();
        self.dispatch_drop_for_target(source, BrowserImportTarget::Sampler(track_id))
    }

    pub(super) fn on_drop_sample_on_drum_rack(&mut self, track_id: TrackId) -> Task<Message> {
        let pad_index = self
            .state
            .find_track(track_id)
            .and_then(crate::domains::sampler::selected_drum_pad);
        match pad_index {
            Some(pad_index) if self.state.browser.drag_source.is_some() => {
                self.handle_drop_sample_on_drum_pad(track_id, pad_index)
            }
            _ => self.update(Message::Browser(BrowserMsg::EndDragSample)),
        }
    }

    pub(super) fn on_drop_sample_on_device_panel(&mut self, track_id: TrackId) -> Task<Message> {
        let takes_drop = self
            .state
            .find_track(track_id)
            .and_then(DevicePanelDrop::for_channel)
            .is_some();
        if !takes_drop {
            return self.update(Message::Browser(BrowserMsg::EndDragSample));
        }
        let Some(source) = self.state.browser.drag_source.take() else {
            return Task::none();
        };
        self.state.browser.cancel_media_drag();
        self.dispatch_drop_for_target(source, BrowserImportTarget::ImpliedSampler(track_id))
    }

    pub(super) fn on_local_sample_preview_ready(
        &mut self,
        source: MediaSourceRef,
        generation: u64,
        analysed: crate::message::AnalysedBrowserAudio,
    ) -> Task<Message> {
        let audio = Arc::clone(&analysed.audio);
        if self
            .state
            .browser
            .install_audition(generation, source.clone(), analysed)
        {
            // Playback starts on the decoded audio alone; the loop-tempo
            // analysis follows in its own task. A preview that already
            // plays the head of this file goes on into the whole of it.
            let play = match self.take_over_from_head(generation, &audio) {
                Some(task) => task,
                None => self.play_browser_mode(source.clone(), audio.clone()),
            };
            let analysis = self.spawn_loop_fit_analysis(&source, audio);
            return Task::batch([play, analysis]);
        }
        Task::none()
    }

    /// Spawns the bounded loop-tempo analysis for a shown preview, unless a
    /// fit is already known (cached preview).
    fn spawn_loop_fit_analysis(
        &self,
        source: &MediaSourceRef,
        audio: Arc<foniq_core::audio_buffer::DecodedAudio>,
    ) -> Task<Message> {
        if self.state.browser.waveform_loop_fit.is_some() {
            return Task::none();
        }
        let MediaSourceRef::LocalFile { path } = source else {
            return Task::none();
        };
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default();
        let source = source.clone();
        Task::perform(analyse_preview_loop_fit_async(audio, name), move |fit| {
            Message::BrowserLoopFitReady(source.clone(), fit)
        })
    }

    pub(super) fn on_browser_loop_fit_ready(
        &mut self,
        source: MediaSourceRef,
        fit: Option<crate::warp::LoopGridFit>,
    ) -> Task<Message> {
        if self.state.browser.waveform_source.as_ref() != Some(&source) {
            return Task::none();
        }
        self.state.browser.set_waveform_loop_fit(fit);
        if let MediaSourceRef::LocalFile { path } = &source {
            self.state.browser.update_cached_preview_fit(path, fit);
        }
        // A WARP preview now has its source tempo: prepare the warped
        // treatment; the bus crossfades when it is ready.
        if self.state.browser.audition_playing
            && self.state.browser.audition_mode == crate::state::AuditionMode::Warp
        {
            if let Some(audio) = self.state.browser.waveform_audio.clone() {
                self.continue_playing_here();
                return self.play_browser_mode(source, audio);
            }
        }
        Task::none()
    }

    pub(super) fn on_local_sample_preview_failed(
        &mut self,
        source: MediaSourceRef,
        generation: u64,
        err: String,
    ) -> Task<Message> {
        let is_current = self.state.browser.selected_source.as_ref() == Some(&source)
            && self.state.browser.audition_request_is_current(generation);
        self.state.browser.fail_waveform_load(&source, err.clone());
        if is_current {
            self.stop_browser_audition();
            self.state.status_text = format!("Audition error: {err}");
        }
        Task::none()
    }

    pub(super) fn on_browser_waveform_ready(
        &mut self,
        source: MediaSourceRef,
        analysed: crate::message::AnalysedBrowserAudio,
    ) -> Task<Message> {
        let audio = Arc::clone(&analysed.audio);
        if self
            .state
            .browser
            .install_waveform(source.clone(), analysed)
        {
            self.state.status_text = "Waveform ready".into();
            return self.spawn_loop_fit_analysis(&source, audio);
        }
        Task::none()
    }

    pub(super) fn on_browser_audition_ready(
        &mut self,
        source: MediaSourceRef,
        generation: u64,
        mode: crate::state::AuditionMode,
        project_bpm: f64,
        result: Result<Arc<foniq_core::audio_buffer::DecodedAudio>, String>,
    ) -> Task<Message> {
        let current = self.state.browser.audition_request_is_current(generation)
            && self.state.browser.selected_source.as_ref() == Some(&source)
            && self.state.browser.audition_mode == mode
            && (mode == crate::state::AuditionMode::Raw
                || (self.state.transport.bpm - project_bpm).abs() < f64::EPSILON);
        if !current {
            return Task::none();
        }
        self.state.browser.audition_loading = false;
        match result {
            Ok(audio) => self.start_browser_audition(audio, mode),
            Err(error) => {
                self.state.browser.stop_audition_state();
                self.state.status_text = format!("{} Audition error: {error}", mode.label());
            }
        }
        Task::none()
    }

    pub(super) fn on_browser_sample_decoded(
        &mut self,
        target: BrowserImportTarget,
        treatment: crate::state::AuditionImportInput,
        analysed: crate::message::AnalysedBrowserAudio,
        name: String,
        source: MediaSourceRef,
    ) -> Task<Message> {
        self.prepare_browser_sample_import(target, treatment, analysed, name, source)
    }

    pub(super) fn on_browser_import_prepared(
        &mut self,
        target: BrowserImportTarget,
        generation: u64,
        payload: crate::message::PreparedBrowserImport,
    ) -> Task<Message> {
        if !self.browser_import_request.is_current(generation) {
            return Task::none();
        }
        let slot = target.drop_slot();
        self.settle_drop_slot(slot, Some((target, payload)))
    }

    pub(super) fn on_clip_auto_warp_ready(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
        outcome: crate::message::AutoWarpOutcome,
    ) -> Task<Message> {
        let action = {
            let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
            self.state
                .arrangement
                .apply_auto_warp_outcome(&mut engine, track_id, clip_id, outcome)
        };
        self.apply_arrangement_action(action)
    }

    pub(super) fn on_browser_sample_decode_error(
        &mut self,
        err: String,
        slot: Option<(u64, usize)>,
    ) -> Task<Message> {
        self.state.status_text = format!("Browser import error: {err}");
        self.settle_drop_slot(slot, None)
    }

    /// Lets a prepared file of a multi-file drop land once the files selected
    /// before it have landed or failed; `None` says this one failed. Without
    /// a slot (or once the drop was cancelled) the file lands at once.
    pub(super) fn settle_drop_slot(
        &mut self,
        slot: Option<(u64, usize)>,
        prepared: Option<(BrowserImportTarget, crate::message::PreparedBrowserImport)>,
    ) -> Task<Message> {
        let Some((batch, order)) = slot else {
            return match prepared {
                Some((target, payload)) => self.apply_browser_import_prepared(target, payload),
                None => Task::none(),
            };
        };
        let Some(gate) = self.drop_gates.get_mut(&batch) else {
            return match prepared {
                Some((target, payload)) => self.apply_browser_import_prepared(target, payload),
                None => Task::none(),
            };
        };
        let waiting = prepared.as_ref().map(|(_, payload)| payload.name.clone());
        let released = gate.settle(order, prepared);
        if let (true, Some(name)) = (released.is_empty(), waiting) {
            self.state.status_text =
                format!("{name} is ready and lands after the files selected before it");
        }
        let Some(gate) = self.drop_gates.get_mut(&batch) else {
            return Task::none();
        };
        if gate.is_done() {
            self.drop_gates.remove(&batch);
        }
        Task::batch(
            released
                .into_iter()
                .map(|(target, payload)| self.apply_browser_import_prepared(target, payload))
                .collect::<Vec<_>>(),
        )
    }
}

/// Whether a dropped source is prepared as audio and so lands through the
/// drop's gate; a MIDI file is read and landed on its own.
fn goes_through_gate(source: &MediaSourceRef) -> bool {
    !matches!(source, MediaSourceRef::LocalFile { path } if foniq_core::midi_file::is_midi_file_path(path))
}
