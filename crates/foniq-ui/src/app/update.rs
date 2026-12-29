//! The message router: one exhaustive match, bodies delegated to
//! domain updates and topic-module handlers.

use crate::domains::piano_roll::PianoRollMsg;
use iced::Task;

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::transport::TransportMsg;
use foniq_engine::commands::EngineCommand;

use crate::message::Message;

use super::update_policy::apply_project_track_deletion_policy;
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AudioRecordingTransportGuard {
    Pass,
    StopRecording,
    BlockTimelineChange,
}

fn audio_recording_transport_guard(
    phase: crate::domains::audio_recording::AudioRecordingPhase,
    message: &TransportMsg,
) -> AudioRecordingTransportGuard {
    match message {
        TransportMsg::Stop | TransportMsg::TogglePlayback | TransportMsg::ContinuePlayback
            if phase == crate::domains::audio_recording::AudioRecordingPhase::Recording =>
        {
            AudioRecordingTransportGuard::StopRecording
        }
        TransportMsg::SeekToBeat(_)
        | TransportMsg::ToggleArrangementLoop
        | TransportMsg::SetArrangementLoopRegion { .. }
        | TransportMsg::BpmSubmit
        | TransportMsg::NudgeBpm(_)
        | TransportMsg::TapTempo(_)
        | TransportMsg::SignatureSubmit
            if matches!(
                phase,
                crate::domains::audio_recording::AudioRecordingPhase::Recording
                    | crate::domains::audio_recording::AudioRecordingPhase::Stopping
            ) =>
        {
            AudioRecordingTransportGuard::BlockTimelineChange
        }
        _ => AudioRecordingTransportGuard::Pass,
    }
}

impl App {
    pub(super) fn transport_ctx(&self) -> crate::domains::transport::TransportCtx {
        let perform_playback_active = self.state.perform.clip_editor.running;
        crate::domains::transport::TransportCtx {
            total_duration_samples: self.state.total_duration_samples(),
            time_selection: if self.state.arrangement.time_selection_active {
                Some((
                    self.state.arrangement.selection_start_beats,
                    self.state.arrangement.selection_end_beats,
                ))
            } else {
                None
            },
            // Clips follow a change of tempo; anything being recorded keeps
            // the one it started at.
            perform_tempo_locked: self.state.perform.clip_record.is_active()
                || self.state.perform.capture.is_active(),
            perform_playback_active,
            tempo_automated: self.state.tempo_lane().is_some(),
            tempo_frozen: self
                .state
                .project_tracks
                .tracks
                .iter()
                .any(|track| track.frozen_clip.is_some()),
        }
    }

    /// [`Self::update_and_refresh_clips`], timed by the stall journal
    /// ([`crate::ui_stall`]).
    pub(super) fn update_watched(&mut self, message: Message) -> Task<Message> {
        crate::ui_stall::enter(&message);
        let task = self.update_and_refresh_clips(message);
        crate::ui_stall::leave();
        task
    }

    /// [`Self::view`], timed by the stall journal.
    pub(super) fn view_watched(&self) -> iced::Element<'_, Message> {
        crate::ui_stall::enter(&"view");
        let view = self.view();
        crate::ui_stall::leave();
        view
    }

    pub(super) fn update_and_refresh_clips(&mut self, message: Message) -> Task<Message> {
        let before = Arc::clone(&self.state.perform.clips);
        let recording = self
            .state
            .perform
            .clip_record
            .session
            .as_ref()
            .map(|s| s.working.id);
        let released_while_renaming = matches!(message, Message::View(ViewMsg::MouseReleased))
            && self.state.view.editing_track_name.is_some();
        let mut task = self.update(message);
        self.publish_midi_route();
        if released_while_renaming {
            task = Task::batch([task, self.check_rename_focus()]);
        }
        self.frame_opened_note_clip();
        self.sync_sidechain_routing();
        self.state.sync_grid_meter();
        let spb = self.state.transport.samples_per_beat();
        super::clip_launcher::refresh_edited_clips(
            &before,
            &mut self.state.perform,
            recording,
            spb,
            &mut self.cmd_tx,
        );
        task
    }

    /// A context menu asked "at the pointer" opens where the pointer is when
    /// the click is handled, not where it was when the view was built: the
    /// pointer moves between the two, and the menu would open away from the
    /// click. Every cursor move of the queue is behind this message.
    fn menu_at_the_pointer(&self, mut message: Message) -> Message {
        let view = &self.state.view;
        let pointer = |value: f32| if value.is_finite() { value } else { 0.0 };
        let (px, py) = (pointer(view.cursor_x), pointer(view.cursor_y));
        let at = match &mut message {
            Message::View(ViewMsg::ShowContextMenu { x, y, .. })
            | Message::Devices(crate::domains::devices::DevicesMsg::ShowContextMenu {
                x, y, ..
            }) => Some((x, y)),
            _ => None,
        };
        if let Some((x, y)) = at {
            if !(x.is_finite() && y.is_finite()) {
                (*x, *y) = (px, py);
            }
        }
        message
    }

    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.update_message(message);
        match self.sync_sampler_slices() {
            Some(analysis) => Task::batch([task, analysis]),
            None => task,
        }
    }

    fn update_message(&mut self, message: Message) -> Task<Message> {
        if super::update_policy::carries_non_finite_number(&message) {
            return Task::none();
        }
        let message = self.menu_at_the_pointer(message);
        // Hovering changes nothing else, whatever is going on.
        let message = match message {
            Message::ShowHelp(help) => {
                crate::widgets::help::hovered(&mut self.state.view.help, help, true);
                return Task::none();
            }
            Message::HideHelp(help) => {
                crate::widgets::help::hovered(&mut self.state.view.help, help, false);
                return Task::none();
            }
            message => message,
        };
        // A control that left with its surface never says the pointer did.
        if matches!(
            message,
            Message::View(ViewMsg::SwitchWorkspace(_) | ViewMsg::SwitchDetailTab(_))
                | Message::OpenSettings
                | Message::CloseSettings
                | Message::SelectSettingsTab(_)
        ) {
            self.state.view.help = None;
        }
        // Key releases may not come once the window or the surface is left.
        if matches!(message, Message::Perform(PerformMsg::WindowUnfocused)) {
            self.release_computer_keyboard();
        }
        if matches!(message, Message::View(ViewMsg::SwitchWorkspace(_))) {
            self.silence_computer_keyboard();
        }
        let message = if self.state.view.workspace == crate::state::Workspace::Perform {
            use crate::domains::perform::ClipMsg;
            let launcher = |msg| Message::Perform(PerformMsg::Clips(msg));
            match message {
                Message::Arrangement(
                    ArrangementMsg::DuplicateSelectedClip | ArrangementMsg::DuplicateNoteClip(..),
                ) => {
                    let Some(id) = self.state.perform.clip_editor.selected else {
                        return Task::none();
                    };
                    launcher(ClipMsg::Duplicate(id))
                }
                Message::Arrangement(ArrangementMsg::CopySelectedClips) => launcher(ClipMsg::Copy),
                Message::Arrangement(ArrangementMsg::CutSelectedClips) => launcher(ClipMsg::Cut),
                Message::Arrangement(ArrangementMsg::PasteClips) => launcher(ClipMsg::Paste),
                message => message,
            }
        } else {
            message
        };
        let (message, undo_gesture) = match message {
            Message::UndoGesture { id, edit } => (peel_wrappers(*edit), Some(id)),
            message => (message, None),
        };
        if undo_gesture.is_some_and(|gesture| self.state.project.history.is_reverted(gesture)) {
            return Task::none();
        }
        if matches!(&message, Message::View(ViewMsg::MouseReleased))
            && (self.dragged_header.is_some() || self.dragged_device_card.is_some())
        {
            let header = self.dragged_header.take();
            let device = self.dragged_device_card.take();
            let rest = self.update(message);
            let mut ends = vec![rest];
            if header.is_some() {
                ends.push(Task::done(Message::EndHeaderDrag));
            }
            if device.is_some() {
                ends.push(Task::done(Message::EndDeviceDrag));
            }
            self.dragged_header = header;
            self.dragged_device_card = device;
            return Task::batch(ends);
        }
        self.observe_midi_learn(&message);
        // A right-click outside the selection moves it to that header, so
        // the menu acts on what was clicked.
        if let Message::View(ViewMsg::ShowContextMenu {
            target: crate::state::ContextMenuTarget::TrackHeader { track_id },
            ..
        }) = &message
        {
            let arrangement = &self.state.arrangement;
            if !arrangement.selected_channels.contains(track_id) {
                let track_id = *track_id;
                let _ = self.update(Message::select_track(track_id));
            }
        }
        if let Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParam(_, id, ..)) =
            &message
        {
            self.widener_devices.focus = Some(*id);
        }
        if let Message::Devices(edit) = &message {
            self.discard_param_entry(edit);
            if crate::domains::devices::is_unchanged_param_edit(&self.state.project_tracks, edit) {
                return Task::none();
            }
        }
        let message =
            apply_project_track_deletion_policy(message, self.state.confirm_project_track_deletion);
        if self.state.perform.clip_record.is_active()
            && matches!(
                &message,
                Message::Perform(PerformMsg::Clips(
                    crate::domains::perform::ClipMsg::Delete(_)
                        | crate::domains::perform::ClipMsg::ToggleLoop(_)
                        | crate::domains::perform::ClipMsg::InsertScene(_)
                        | crate::domains::perform::ClipMsg::DuplicateScene(_)
                        | crate::domains::perform::ClipMsg::DeleteScene(_)
                        | crate::domains::perform::ClipMsg::MoveScene { .. }
                )) | Message::Project(ProjectMsg::Undo | ProjectMsg::Redo)
                    | Message::SaveProject
                    | Message::SaveProjectAs
                    | Message::SaveAsTemplate
                    | Message::Arrangement(
                        ArrangementMsg::RequestRemoveTrack(_)
                            | ArrangementMsg::RemoveTrack(_)
                            | ArrangementMsg::ConfirmRemoveTrack(_)
                    )
            )
        {
            self.state.status_text =
                "Finish the Clip take before editing playback mode, deleting, saving or using Undo"
                    .into();
            return Task::none();
        }
        if self.state.perform.clip_record.is_active()
            && matches!(
                &message,
                Message::Transport(
                    TransportMsg::Stop
                        | TransportMsg::TogglePlayback
                        | TransportMsg::ContinuePlayback
                )
            )
        {
            if self.state.perform.clip_record.pending_audio_arm.is_some() {
                self.cancel_clip_record();
            } else {
                self.send_command(EngineCommand::StopClipRecord { immediate: true });
            }
            self.send_command(EngineCommand::Stop);
            return Task::none();
        }
        if self.state.perform.clip_record.is_active()
            && matches!(&message, Message::Perform(PerformMsg::Capture(_)))
        {
            self.state.status_text = "Finish Clip recording before Capture".into();
            return Task::none();
        }
        if (self.state.audio_recording.is_recording() || self.state.midi_recording.is_recording())
            && matches!(
                &message,
                Message::Automation(crate::domains::automation::AutomationMsg::AddTempoLane { .. })
            )
        {
            self.state.status_text = "Stop recording before automating the tempo".into();
            return Task::none();
        }
        if let Message::Transport(transport) = &message {
            if self.state.midi_recording.is_recording() {
                match audio_recording_transport_guard(
                    crate::domains::audio_recording::AudioRecordingPhase::Recording,
                    transport,
                ) {
                    // The take ends where the song is, then the transport
                    // does as asked.
                    AudioRecordingTransportGuard::StopRecording => self.stop_midi_recording(),
                    AudioRecordingTransportGuard::BlockTimelineChange => {
                        self.state.status_text =
                            "Stop recording before changing position, loop, or tempo".into();
                        return Task::none();
                    }
                    AudioRecordingTransportGuard::Pass => {}
                }
            }
            if self.state.perform.clip_record.is_active()
                && audio_recording_transport_guard(
                    crate::domains::audio_recording::AudioRecordingPhase::Recording,
                    transport,
                ) == AudioRecordingTransportGuard::BlockTimelineChange
            {
                self.state.status_text =
                    "Finish Clip recording before changing position, loop, or tempo".into();
                return Task::none();
            }
            match audio_recording_transport_guard(self.state.audio_recording.phase, transport) {
                AudioRecordingTransportGuard::StopRecording => {
                    return self.stop_audio_recording();
                }
                AudioRecordingTransportGuard::BlockTimelineChange => {
                    self.state.status_text =
                        "Stop Audio recording before changing position, loop, or tempo".into();
                    return Task::none();
                }
                AudioRecordingTransportGuard::Pass => {}
            }
        }
        if self.prepare_capture_message(undo_gesture, &message) {
            return Task::none();
        }
        if self.reject_invalid_send_edit(&message) {
            return Task::none();
        }
        // A desktop drag gets no button events, so a click-made drop while one
        // seems to hover means winit reported a hover after the drag ended.
        if super::update_policy::drops_dragged_media(&message)
            && self.state.browser.drags_from_desktop()
        {
            self.state.browser.cancel_media_drag();
            self.state.status_text = "Drag cancelled".into();
            return Task::none();
        }
        // Cue markers belong to Arrange: their shortcuts must not move its
        // transport from Perform.
        if matches!(message, Message::CueMarker(_))
            && self.state.view.workspace == crate::state::Workspace::Perform
        {
            return Task::none();
        }
        if self.refuse_frozen_edit(&message) {
            return Task::none();
        }
        self.forget_picked_automation_clip(&message);
        self.take_over_automation(&message);
        let owns_project_transaction = self.begin_project_track_deletion_transaction(&message);
        self.invalidate_device_preset_load(&message);
        let deferred_arrangement_project_edit = matches!(
            &message,
            Message::Arrangement(msg) if msg.defers_project_edit()
        ) || matches!(
            &message,
            Message::Devices(
                crate::domains::devices::DevicesMsg::SetSidechainSource { .. }
                    | crate::domains::devices::DevicesMsg::SetSidechainTap { .. }
            )
        );
        let should_mark_dirty =
            matches!(
                &message,
                Message::Transport(TransportMsg::BpmSubmit)
                    | Message::Arrangement(ArrangementMsg::AddTrack)
                    | Message::Arrangement(ArrangementMsg::AddInstrumentTrack)
                    | Message::SamplerSampleDecoded(..)
                    | Message::DrumRackPadSampleDecoded(..)
                    | Message::BrowserImportPrepared { .. }
                    | Message::Arrangement(ArrangementMsg::SetClipLoopRegion { .. })
                    | Message::Arrangement(ArrangementMsg::DeleteSelectedClip)
                    | Message::Transport(TransportMsg::ToggleArrangementLoop)
                    | Message::Transport(TransportMsg::SetArrangementLoopRegion { .. })
                    | Message::Arrangement(ArrangementMsg::MoveSelectedTrackUp)
                    | Message::Arrangement(ArrangementMsg::MoveSelectedTrackDown)
                    | Message::Arrangement(ArrangementMsg::AddMidiTrack)
                    | Message::ClipBpmDetected { bpm: Some(_), .. }
                    | Message::MidiMap(
                        super::midi_mapping::MidiMapMsg::Bind(_)
                            | super::midi_mapping::MidiMapMsg::Remove(_)
                    )
            ) || (matches!(&message, Message::Transport(TransportMsg::SignatureSubmit))
                && self.state.transport.signature_edit().is_some())
                || matches!(&message, Message::ClipAutoWarpReady { track_id, clip_id, outcome }
                if !matches!(outcome, crate::message::AutoWarpOutcome::NotDetected)
                    && self.state.arrange_content(*track_id).is_some_and(|content| {
                        content.clips.iter().any(|clip| clip.id == *clip_id
                            && !matches!(outcome,
                                crate::message::AutoWarpOutcome::Warped { success, .. }
                                    if success.expected.as_ref()
                                        .is_some_and(|expected| !expected.matches(clip))))
                    }))
                || matches!(&message, Message::AudioQuantizeReady {
                    location, track_id, old_clip_id, result: Ok(success),
                } if self.quantize_applies(*location, *track_id, *old_clip_id, success))
                || matches!(&message, Message::ClipAudioDecoded(track_id, ..)
                if self.state.find_track(*track_id).is_some())
                || matches!(&message, Message::SamplerZonesLoaded(track_id, Ok(_))
                if self.state.find_track(*track_id).is_some())
                || matches!(&message, Message::ClearSamplerZones(track_id)
                if self.state.find_track(*track_id).is_some_and(|track|
                    !track.sample_zones.is_empty() || !track.missing_zones.is_empty()))
                || matches!(&message, Message::ClipWarpReady {
                    location, track_id, clip_id, record_undo: true, result: Ok(success),
                } if self.warp_target(*location, *track_id, *clip_id, success)
                    == super::media_import::WarpTarget::Current)
                || matches!(&message, Message::Modulation(m)
                if m.edit(&self.state.project_tracks).is_some())
                || matches!(&message, Message::Rack(m)
                if m.edited(&self.state.project_tracks)
                    .is_some())
                || matches!(&message, Message::Grid(m)
                if m.edited(&self.state.project_tracks).is_some())
                || matches!(&message, Message::CueMarker(m)
                if m.edited(
                    &self.state.project_tracks.cue_markers,
                    self.state.cue_marker_selected,
                    self.state.cue_marker_name.as_deref(),
                    self.cue_marker_ctx(),
                )
                .is_some())
                || matches!(
                    &message,
                    Message::SetSamplerZone { .. }
                        | Message::SetSamplerCuts { .. }
                        | Message::Wavetables(
                            crate::app::wavetable_library::WavetableMsg::Choose(..)
                                | crate::app::wavetable_library::WavetableMsg::Loaded(_, _, Ok(_))
                        )
                )
                || matches!(&message, Message::SetProjectKey(key)
                if *key != self.state.project_tracks.key)
                || matches!(&message, Message::Devices(m) if m.marks_dirty()
                && !crate::domains::devices::restarts_a_measure(
                    &self.state.project_tracks,
                    m,
                ))
                || matches!(&message, Message::Arrangement(m) if m.marks_dirty())
                || matches!(&message, Message::PianoRoll(m)
                if m.marks_dirty() && !m.changes_nothing(
                    &self.state.piano_roll,
                    &self.state.active_timeline_editor().timeline,
                    self.clip_editor_grid(),
                ))
                || matches!(&message, Message::Automation(m) if m.marks_dirty())
                || matches!(&message, Message::Perform(m) if m.marks_dirty());
        // The notes entered on one step are undone together.
        let undo_gesture = undo_gesture.or_else(|| match &message {
            Message::PianoRoll(PianoRollMsg::StepNoteOn { .. }) => {
                self.state.piano_roll.step.as_ref().map(|step| step.gesture)
            }
            _ => None,
        });
        if should_mark_dirty
            && !deferred_arrangement_project_edit
            && !self.changes_nothing(&message)
        {
            self.push_undo_step_before(&message, undo_gesture);
            self.mark_project_dirty();
        }

        self.update_part_1(message, undo_gesture, owns_project_transaction)
    }
}

/// The message inside the gestures that still wrap it.
fn peel_wrappers(mut message: Message) -> Message {
    while let Message::UndoGesture { edit, .. } = message {
        message = *edit;
    }
    message
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod audio_recording_transport_tests;

#[cfg(test)]
#[path = "update_coverage_tests.rs"]
mod coverage_tests;
