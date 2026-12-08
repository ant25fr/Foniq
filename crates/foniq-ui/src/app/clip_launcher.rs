//! Browser imports land in independent Clip slots without touching Arrange.

use std::sync::Arc;

use foniq_core::id::{ClipId, TrackId};
use foniq_core::perform::MusicalBoundary;
use foniq_project::{PerformLayout, TimelineLocation};
use iced::Task;

use crate::domains::perform::LauncherClip;
use crate::message::{Message, PreparedBrowserImport};
use crate::state::{ArrangementTimeline, AuditionMode, UiClip};

use super::App;

impl App {
    /// Fills an empty slot with a new Clip holding `timeline` and opens it in
    /// the Clip editor.
    pub(super) fn add_launcher_clip(
        &mut self,
        id: ClipId,
        track_id: TrackId,
        row: u32,
        timeline: ArrangementTimeline,
    ) {
        Arc::make_mut(&mut self.state.perform.clips)
            .clips
            .push(LauncherClip {
                id,
                track_id,
                row,
                timeline: Arc::new(timeline),
                launch: Default::default(),
            });
        self.state.perform.select_launcher_clip(id);
        self.state.view.detail_panel_tab = crate::state::DetailPanelTab::Clip;
        self.state.arrangement.selected_track = Some(track_id);
    }

    pub(super) fn add_audio_launcher_clip(
        &mut self,
        track_id: TrackId,
        row: u32,
        payload: PreparedBrowserImport,
    ) -> Task<Message> {
        if !self.state.perform.launcher_slot_is_free(track_id, row)
            || self
                .state
                .find_track(track_id)
                .is_none_or(|track| track.kind.is_midi())
        {
            self.state.status_text = crate::domains::perform::LAUNCHER_SLOT_GONE.into();
            return Task::none();
        }
        let PreparedBrowserImport {
            treatment,
            audio,
            original_audio,
            name,
            source,
        } = payload;
        let id = ClipId::new();
        let duration = audio.num_frames() as u64;
        let warped = treatment.mode == AuditionMode::Warp;
        let clip = UiClip {
            gain_envelope: Default::default(),
            muted: false,
            stretch: Default::default(),
            color_index: None,
            id,
            name: name.clone(),
            audio,
            original_audio,
            source,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration,
            loop_enabled: true,
            loop_start: 0,
            loop_end: duration,
            gain_db: Default::default(),
            fades: Default::default(),
            playback_direction: Default::default(),
            transient_markers: Default::default(),
            warp_markers: Default::default(),
            transpose: Default::default(),
            original_bpm: treatment.source_bpm,
            warped,
            warped_to_bpm: warped.then_some(self.state.transport.bpm),
        };
        let mut timeline = ArrangementTimeline::default();
        timeline.ensure(track_id).clips.push(clip);
        self.add_launcher_clip(id, track_id, row, timeline);
        self.state.status_text = LauncherClip::added_status(&name, row);
        self.mark_project_dirty();
        self.schedule_auto_detect_clip_transients(TimelineLocation::LauncherClip(id), track_id, id)
    }
}

impl App {
    pub(super) fn launch_clips(&mut self, request: crate::domains::perform::ClipLaunchRequest) {
        self.queue_clip_launch(request, None);
    }

    /// The tempo of the scene in `row`, when it would change the project's.
    fn scene_tempo_change(&self, row: u32) -> Option<f64> {
        let tempo = self.state.perform.clips.scene(row)?.tempo?;
        ((tempo - self.state.transport.bpm).abs() > 1e-9).then_some(tempo)
    }

    /// What `request` changes in the engine as its Clips start: nothing for a
    /// launch the usual commands carry, otherwise a scene with the tempo it
    /// brings while playing and the signature it counts in, if any.
    fn scene_change(
        &mut self,
        request: &crate::domains::perform::ClipLaunchRequest,
    ) -> Option<(Option<f64>, Option<foniq_core::meter::TimeSignature>)> {
        use crate::domains::perform::ClipLaunchRequest;
        let running = self.state.perform.clip_editor.running;
        let (tempo, signature) = match request {
            ClipLaunchRequest::Row(row) => (
                // A project at rest takes its tempo before its Clips are made.
                self.scene_tempo_change(*row).filter(|_| running),
                self.state
                    .perform
                    .clips
                    .scene(*row)
                    .and_then(|scene| scene.signature),
            ),
            ClipLaunchRequest::StopAll => (None, None),
            ClipLaunchRequest::Clip(_)
            | ClipLaunchRequest::Stop(_)
            | ClipLaunchRequest::Group { .. } => return None,
        };
        let tempo = tempo.filter(|tempo| {
            let kept =
                self.transport_ctx().perform_tempo_locked || self.state.tempo_lane().is_some();
            if kept {
                self.state.status_text =
                    format!("The tempo holds for now: the scene's {tempo:.0} BPM waits");
            }
            !kept
        });
        let editor = &self.state.perform.clip_editor;
        let waiting = editor.awaited_tempo.is_some() || editor.awaited_signature.is_some();
        (tempo.is_some() || signature.is_some() || waiting).then_some((tempo, signature))
    }

    /// Gives a project at rest the tempo of the scene in `row`, before its
    /// Clips are prepared at it. A playing launcher takes it with the scene.
    pub(super) fn take_scene_tempo(&mut self, row: u32) -> Task<Message> {
        if self.state.perform.clip_editor.running {
            return Task::none();
        }
        let Some(tempo) = self.scene_tempo_change(row) else {
            return Task::none();
        };
        self.set_tempo(tempo)
    }

    /// Shows the tempo the engine took with a scene, once it has.
    pub(super) fn apply_scene_tempo(&mut self) -> Task<Message> {
        match self.state.perform.clip_editor.due_tempo.take() {
            Some(tempo) => self.set_tempo(tempo),
            None => Task::none(),
        }
    }

    /// A scene's tempo is part of the performance: the project keeps it, but
    /// it is no step of Undo.
    fn set_tempo(&mut self, tempo: f64) -> Task<Message> {
        let before = self.state.transport.bpm;
        let ctx = self.transport_ctx();
        let action = {
            let mut engine = crate::domains::EngineTx(&mut self.cmd_tx);
            self.state.transport.update(
                crate::domains::transport::TransportMsg::NudgeBpm(tempo - before),
                &mut engine,
                ctx,
            )
        };
        if self.state.transport.bpm != before {
            self.mark_project_dirty();
        }
        self.apply_transport_action(action)
    }

    /// Launch the follow actions whose time is coming up.
    pub(super) fn run_follow_actions(&mut self) {
        if self.state.perform.layout != PerformLayout::Clips {
            return;
        }
        let position = self.state.perform.performance_position_samples;
        let samples_per_beat = self.state.transport.samples_per_beat();
        for due in self
            .state
            .perform
            .due_follow_actions(position, samples_per_beat)
        {
            if !self.queue_clip_launch(due.request, Some((due.boundary, due.at))) {
                self.state.perform.retry_follow_action(due.track);
            }
        }
    }

    /// Whether an Arrange MIDI take keeps Perform from playing: it would go on
    /// with the positions of another clock. Says so when it does.
    pub(super) fn refuse_perform_during_take(&mut self) -> bool {
        let recording = self.state.midi_recording.is_recording();
        if recording {
            self.state.status_text = "Stop recording before playing Perform".into();
        }
        recording
    }

    /// Queue `request` on each Clip's own quantization, or at the end of a
    /// follow action's time. False when nothing could be handed to the engine.
    fn queue_clip_launch(
        &mut self,
        request: crate::domains::perform::ClipLaunchRequest,
        follow: Option<(MusicalBoundary, u64)>,
    ) -> bool {
        use crate::domains::perform::ClipLaunchRequest;
        use foniq_engine::{commands::EngineCommand, playback_source::PreparedClipPlayback};
        if self.state.perform.layout != PerformLayout::Clips {
            return false;
        }
        // Stopping a Clip is always allowed.
        if matches!(
            request,
            ClipLaunchRequest::Clip(_)
                | ClipLaunchRequest::Row(_)
                | ClipLaunchRequest::Group { row: Some(_), .. }
        ) && self.refuse_perform_during_take()
        {
            return false;
        }
        let targets: Vec<_> = match request {
            ClipLaunchRequest::Clip(id) => self
                .state
                .perform
                .clips
                .by_id(id)
                .map(|clip| vec![(clip.track_id, Some(clip.clone()))])
                .unwrap_or_default(),
            ClipLaunchRequest::Stop(track_id) => vec![(track_id, None)],
            ClipLaunchRequest::Group { group, row } => self
                .state
                .project_tracks
                .group_members(group)
                .map(|id| {
                    let clip = row.and_then(|row| self.state.perform.clips.at(id, row));
                    (id, clip.cloned())
                })
                .collect(),
            ClipLaunchRequest::Row(row) => self
                .state
                .project_tracks
                .tracks
                .iter()
                .map(|track| {
                    (
                        track.id,
                        self.state.perform.clips.at(track.id, row).cloned(),
                    )
                })
                .collect(),
            ClipLaunchRequest::StopAll => self
                .state
                .project_tracks
                .tracks
                .iter()
                .map(|track| (track.id, None))
                .collect(),
        };
        if self
            .state
            .perform
            .clip_record
            .session
            .as_ref()
            .is_some_and(|session| {
                targets
                    .iter()
                    .any(|(track, _)| *track == session.working.track_id)
            })
        {
            if self.state.perform.clip_record.pending_audio_arm.is_some() {
                self.cancel_clip_record();
                return self.queue_clip_launch(request, follow);
            }
            self.state.perform.clip_record.notes.request_stop();
            self.send_command(EngineCommand::StopClipRecord { immediate: false });
        }
        if !self.state.perform.clip_editor.running && targets.iter().all(|(_, clip)| clip.is_none())
        {
            return false;
        }
        if targets
            .iter()
            .filter_map(|(_, clip)| clip.as_ref())
            .any(|clip| {
                clip.timeline.get(clip.track_id).is_some_and(|content| {
                    content
                        .clips
                        .iter()
                        .any(|audio| audio.audio.num_frames() == 0)
                })
            })
        {
            self.state.status_text = "Clip media is not ready".into();
            return false;
        }
        let samples_per_beat = self.state.transport.samples_per_beat();
        // A scene changing the tempo or the signature, or taking over from
        // one whose change still waits, goes to the engine whole.
        let scene = self.scene_change(&request);
        let together = scene.map(|_| {
            targets
                .iter()
                .map(|(track_id, clip)| match clip {
                    Some(clip) => self.state.perform.clips.clip_launch_quantization(clip),
                    None => self.state.perform.stop_quantization(*track_id),
                })
                .max_by(|a, b| {
                    a.beats()
                        .unwrap_or(0.0)
                        .total_cmp(&b.beats().unwrap_or(0.0))
                })
                .unwrap_or(MusicalBoundary::Immediate)
        });
        let mut batches: Vec<(MusicalBoundary, Vec<_>)> = Vec::new();
        for (track_id, clip) in targets {
            let quantization = follow
                .map(|(grid, _)| grid)
                .or(together)
                .unwrap_or_else(|| match &clip {
                    Some(clip) => self.state.perform.clips.clip_launch_quantization(clip),
                    None => self.state.perform.stop_quantization(track_id),
                });
            let batch = match batches.iter().position(|(q, _)| *q == quantization) {
                Some(index) => index,
                None => {
                    batches.push((quantization, Vec::new()));
                    batches.len() - 1
                }
            };
            let prepared = &mut batches[batch].1;
            self.state.perform.clip_editor.next_request += 1;
            let request_id = self.state.perform.clip_editor.next_request;
            // Reflect intent before the callback without letting an older engine
            // acknowledgement overwrite a newer tap.
            self.state.perform.clip_editor.queue_request(
                track_id,
                clip.as_ref().map(|clip| clip.id),
                request_id,
            );
            if let Some(clip) = clip {
                prepared.push(self.state.perform.clips.prepare_launch(
                    &clip,
                    request_id,
                    samples_per_beat,
                ));
                self.state
                    .perform
                    .clip_editor
                    .pending
                    .insert(request_id, clip);
            } else {
                prepared.push(PreparedClipPlayback::stop(track_id, request_id));
            }
        }
        let queued = !batches.is_empty();
        if queued {
            self.state.perform.clip_editor.running = true;
        }
        if let (true, Some((tempo, signature))) = (queued, scene) {
            let editor = &mut self.state.perform.clip_editor;
            editor.awaited_tempo = tempo;
            editor.awaited_signature =
                signature.filter(|signature| *signature != editor.meter.signature);
        }
        for (quantization, clips) in batches {
            if let Some((tempo, signature)) = scene {
                self.send_command(EngineCommand::QueueScene {
                    clips,
                    quantization,
                    tempo,
                    signature,
                });
                continue;
            }
            self.send_command(match follow {
                Some((_, at)) => EngineCommand::QueueClipsAt {
                    clips,
                    at,
                    otherwise: quantization,
                },
                None => EngineCommand::QueueClips {
                    clips,
                    quantization,
                },
            });
        }
        queued
    }
}

pub(super) fn refresh_edited_clips(
    before: &Arc<crate::domains::perform::ClipStore>,
    perform: &mut crate::domains::perform::PerformState,
    recording: Option<ClipId>,
    spb: f64,
    engine: &mut impl crate::domains::EngineHandle,
) {
    use foniq_engine::commands::EngineCommand;
    if perform.layout != PerformLayout::Clips
        || !perform.clip_editor.running
        || Arc::ptr_eq(before, &perform.clips)
    {
        return;
    }
    for removed in before
        .clips
        .iter()
        .filter(|clip| perform.clips.by_id(clip.id).is_none())
    {
        let quantization = perform.stop_quantization(removed.track_id);
        let editor = &mut perform.clip_editor;
        if editor.queued.get(&removed.track_id) == Some(&None) {
            continue;
        }
        if editor
            .playing
            .get(&removed.track_id)
            .is_some_and(|active| active.id == removed.id)
            || editor.queued.get(&removed.track_id) == Some(&Some(removed.id))
        {
            editor.next_request += 1;
            editor.queue_request(removed.track_id, None, editor.next_request);
            engine.send(EngineCommand::QueueClips {
                clips: vec![foniq_engine::playback_source::PreparedClipPlayback::stop(
                    removed.track_id,
                    editor.next_request,
                )],
                quantization,
            });
        }
    }
    for clip in &perform.clips.clips {
        if recording == Some(clip.id)
            || perform
                .clip_record
                .session
                .as_ref()
                .is_some_and(|s| s.working.id == clip.id)
            || before
                .by_id(clip.id)
                .is_none_or(|old| Arc::ptr_eq(&old.timeline, &clip.timeline))
        {
            continue;
        }
        let editor = &mut perform.clip_editor;
        if !editor
            .playing
            .get(&clip.track_id)
            .is_some_and(|active| active.id == clip.id)
            && editor.queued.get(&clip.track_id) != Some(&Some(clip.id))
        {
            continue;
        }
        editor.next_request += 1;
        let active = clip.prepare(editor.next_request, spb);
        editor.pending.insert(editor.next_request, clip.clone());
        editor.next_request += 1;
        let queued = perform.clips.prepare_launch(clip, editor.next_request, spb);
        editor.pending.insert(editor.next_request, clip.clone());
        engine.send(EngineCommand::EditClip { active, queued });
    }
}

#[cfg(test)]
mod live_edit_tests {
    use super::*;
    use crate::domains::perform::{ClipMsg, PerformCtx, PerformMsg};
    use crate::domains::piano_roll::{PianoRollCtx, PianoRollMsg};
    use crate::domains::test_support::RecordingEngine;
    use crate::state::AppState;
    use foniq_engine::commands::EngineCommand;

    #[test]
    fn live_edits_only_publish_sources_for_playing_or_queued_clips() {
        for (playing, queued) in [(false, false), (true, false), (false, true)] {
            let track = TrackId::new();
            let clip = crate::domains::perform::clip_record::empty_midi_clip(
                ClipId::new(),
                track,
                0,
                "Take".into(),
                4.0,
            );
            let mut state = crate::domains::perform::PerformState::default();
            state.layout = PerformLayout::Clips;
            Arc::make_mut(&mut state.clips).clips.push(clip.clone());
            state.clip_editor.running = true;
            let other = ClipId::new();
            state
                .clip_editor
                .queued
                .insert(track, Some(if queued { clip.id } else { other }));
            if playing {
                state.clip_editor.playing.insert(track, clip.clone());
            }
            let before = Arc::clone(&state.clips);
            Arc::make_mut(&mut Arc::make_mut(&mut state.clips).clips[0].timeline)
                .ensure(track)
                .note_clips[0]
                .name = "Edited".into();
            let mut engine = RecordingEngine::default();
            refresh_edited_clips(&before, &mut state, None, 100.0, &mut engine);
            if playing || queued {
                assert!(matches!(&engine.0[..], [EngineCommand::EditClip { .. }]));
                assert_eq!(state.clip_editor.pending.len(), 2);
            } else {
                assert!(
                    engine.0.is_empty(),
                    "idle edits must not prepare engine sources"
                );
                assert!(state.clip_editor.pending.is_empty());
                assert_eq!(state.clip_editor.next_request, 0);
            }
        }
    }

    #[test]
    fn undoing_an_edit_of_a_playing_clip_reaches_the_engine() {
        let mut app = super::super::test_support::app();
        let (commands, mut sent) = rtrb::RingBuffer::new(64);
        app.cmd_tx = crate::domains::EngineCommandQueue::new(
            commands,
            foniq_engine::transport_ring::transport_ring().0,
        );
        app.state.view.workspace = crate::state::Workspace::Perform;
        app.state.perform.layout = PerformLayout::Clips;
        let track = TrackId::new();
        std::sync::Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(crate::state::ProjectTrack::new(track, "Keys".into(), 0));
        let clip = crate::domains::perform::clip_record::empty_midi_clip(
            ClipId::new(),
            track,
            0,
            "Take".into(),
            4.0,
        );
        let id = clip.id;
        Arc::make_mut(&mut app.state.perform.clips)
            .clips
            .push(clip.clone());
        app.state.perform.clip_editor.running = true;
        app.state.perform.clip_editor.playing.insert(track, clip);

        let _ = app
            .update_and_refresh_clips(Message::Perform(PerformMsg::Clips(ClipMsg::Duplicate(id))));
        let snapshot = app.state.project_snapshot();
        Arc::make_mut(&mut Arc::make_mut(&mut app.state.perform.clips).clips[0].timeline)
            .ensure(track)
            .note_clips[0]
            .name = "Edited".into();
        app.state.project.history.push_edit(snapshot, None);
        while sent.pop().is_ok() {}

        let _ = app
            .update_and_refresh_clips(Message::Project(crate::domains::project::ProjectMsg::Undo));

        let commands: Vec<_> = std::iter::from_fn(|| sent.pop().ok()).collect();
        assert!(
            commands
                .iter()
                .any(|command| matches!(command, EngineCommand::EditClip { .. })),
            "{} commands",
            commands.len()
        );
    }

    #[test]
    fn a_follow_action_whose_media_is_not_ready_is_tried_again() {
        use foniq_core::follow_action::{FollowAction, FollowKind};

        let mut app = super::super::test_support::app();
        app.state.view.workspace = crate::state::Workspace::Perform;
        app.state.perform.layout = PerformLayout::Clips;
        let track = TrackId::new();
        let clip = |row| {
            crate::domains::perform::clip_record::empty_midi_clip(
                ClipId::new(),
                track,
                row,
                "Part".into(),
                4.0,
            )
        };
        let mut first = clip(0);
        first.launch.follow = Some(FollowAction {
            a: FollowKind::Next,
            ..Default::default()
        });
        // The next Clip's audio has not arrived yet.
        let mut next = clip(1);
        let mut waiting = crate::state::UiClip::test_clip(0, 64);
        waiting.audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: Vec::new(),
            sample_rate: 48_000,
        });
        Arc::make_mut(&mut next.timeline)
            .ensure(track)
            .clips
            .push(waiting);
        let next_id = next.id;
        Arc::make_mut(&mut app.state.perform.clips)
            .clips
            .extend([first.clone(), next]);
        app.state.perform.clip_editor.running = true;
        app.state.perform.clip_editor.playing.insert(track, first);
        app.state.perform.clip_editor.started_at.insert(track, 0);
        let period = (4.0 * app.state.transport.samples_per_beat()) as u64;
        app.state.perform.performance_position_samples = period - 1;

        app.run_follow_actions();
        assert_eq!(app.state.status_text, "Clip media is not ready");
        assert!(app.state.perform.clip_editor.queued.is_empty());

        Arc::make_mut(&mut app.state.perform.clips)
            .clips
            .iter_mut()
            .find(|clip| clip.id == next_id)
            .map(|clip| {
                Arc::make_mut(&mut clip.timeline)
                    .ensure(track)
                    .clips
                    .clear()
            })
            .unwrap();
        app.run_follow_actions();
        assert_eq!(
            app.state.perform.clip_editor.queued.get(&track),
            Some(&Some(next_id))
        );
    }

    #[test]
    fn a_live_edit_keeps_a_queued_clips_own_launch_mode() {
        use foniq_core::perform::ClipLaunchMode;
        let track = TrackId::new();
        let mut clip = crate::domains::perform::clip_record::empty_midi_clip(
            ClipId::new(),
            track,
            0,
            "Take".into(),
            4.0,
        );
        clip.launch.mode = Some(ClipLaunchMode::AtEnd);
        let mut state = crate::domains::perform::PerformState::default();
        state.layout = PerformLayout::Clips;
        Arc::make_mut(&mut state.clips).clips.push(clip.clone());
        state.edit_track_launch(track, |options| options.mode = ClipLaunchMode::Legato);
        state.clip_editor.running = true;
        state.clip_editor.queued.insert(track, Some(clip.id));
        let before = Arc::clone(&state.clips);
        Arc::make_mut(&mut Arc::make_mut(&mut state.clips).clips[0].timeline)
            .ensure(track)
            .note_clips[0]
            .name = "Edited".into();
        let mut engine = RecordingEngine::default();
        refresh_edited_clips(&before, &mut state, None, 100.0, &mut engine);
        assert!(matches!(
            &engine.0[..],
            [EngineCommand::EditClip { queued, .. }] if queued.launch_mode == ClipLaunchMode::AtEnd
        ));
    }

    #[test]
    fn deleting_the_part_in_the_shared_editor_stops_its_resident_clip() {
        let track = TrackId::new();
        let clip = crate::domains::perform::clip_record::empty_midi_clip(
            ClipId::new(),
            track,
            0,
            "Take".into(),
            4.0,
        );
        let mut state = crate::domains::perform::PerformState::default();
        state.layout = PerformLayout::Clips;
        Arc::make_mut(&mut state.clips).clips.push(clip.clone());
        state.clip_editor.running = true;
        state.clip_editor.playing.insert(track, clip.clone());
        state.select_launcher_clip(clip.id);
        let before = Arc::clone(&state.clips);
        Arc::make_mut(&mut state.clip_editor.editor.timeline)
            .ensure(track)
            .note_clips
            .clear();
        state.commit_selected_timeline();
        let mut engine = RecordingEngine::default();
        refresh_edited_clips(&before, &mut state, None, 100.0, &mut engine);
        assert!(
            matches!(&engine.0[..], [EngineCommand::QueueClips { clips, .. }] if clips.len() == 1 && clips[0].track_id == track && clips[0].clip_id.is_none())
        );
    }

    #[test]
    fn removing_a_queued_clip_stops_on_the_playing_clips_quantization() {
        use crate::domains::perform::clip_record::empty_midi_clip;
        use foniq_core::perform::MusicalBoundary;
        let track = TrackId::new();
        let playing = empty_midi_clip(ClipId::new(), track, 0, "Break".into(), 4.0);
        let mut fill = empty_midi_clip(ClipId::new(), track, 1, "Fill".into(), 4.0);
        fill.launch.quantization = Some(MusicalBoundary::Sixteenth);
        let mut state = crate::domains::perform::PerformState::default();
        state.layout = PerformLayout::Clips;
        Arc::make_mut(&mut state.clips)
            .clips
            .extend([playing.clone(), fill.clone()]);
        state.clip_editor.running = true;
        state.clip_editor.playing.insert(track, playing);
        state.clip_editor.queued.insert(track, Some(fill.id));
        let before = Arc::clone(&state.clips);
        Arc::make_mut(&mut state.clips)
            .clips
            .retain(|clip| clip.id != fill.id);
        let mut engine = RecordingEngine::default();
        refresh_edited_clips(&before, &mut state, None, 100.0, &mut engine);
        assert!(matches!(
            &engine.0[..],
            [EngineCommand::QueueClips {
                quantization: MusicalBoundary::OneBar,
                ..
            }]
        ));
    }

    #[test]
    fn piano_roll_edit_publishes_new_source_without_relaunching() {
        let mut state = AppState::default();
        state.perform.layout = PerformLayout::Clips;
        let track = TrackId::new();
        let mut project_track = crate::state::ProjectTrack::new(track, "Test".into(), 0);
        project_track.kind = foniq_core::midi::TrackKind::Midi;
        let tracks = vec![project_track];
        let mut engine = RecordingEngine::default();
        state.perform.update(
            PerformMsg::Clips(ClipMsg::CreateMidi {
                track_id: track,
                row: 0,
            }),
            &mut engine,
            PerformCtx {
                workspace_visible: true,
                project_tracks: &tracks,
                ..Default::default()
            },
        );
        let id = state.perform.clip_editor.selected.unwrap();
        state.perform.clip_editor.running = true;
        state
            .perform
            .clip_editor
            .playing
            .insert(track, state.perform.clips.by_id(id).unwrap().clone());
        let before = Arc::clone(&state.perform.clips);
        state.piano_roll.update(
            PianoRollMsg::AddNote {
                track_id: track,
                clip_id: id,
                pitch: 42,
                start_beat: 0.5,
                duration_beats: 0.25,
            },
            &mut crate::domains::DiscardingEngine,
            state.perform.timeline_editor_mut(),
            PianoRollCtx::default(),
        );
        state.perform.commit_selected_timeline();
        refresh_edited_clips(&before, &mut state.perform, None, 4.0, &mut engine);
        assert_eq!(
            engine.0.len(),
            1,
            "the audible source must follow editor changes"
        );
        let foniq_engine::commands::EngineCommand::EditClip { active, queued } = &engine.0[0]
        else {
            panic!("expected a source edit")
        };
        assert_eq!(active.source.note_clips[0].notes[0].pitch, 42);
        assert_eq!(queued.source.note_clips[0].notes[0].pitch, 42);
        assert_ne!(active.request_id, queued.request_id);
        let acknowledged = state.perform.clip_editor.pending[&active.request_id].clone();
        assert!(before
            .by_id(id)
            .unwrap()
            .timeline
            .get(track)
            .unwrap()
            .note_clips[0]
            .notes
            .is_empty());

        let edited = Arc::clone(&state.perform.clips);
        engine.0.clear();
        refresh_edited_clips(&edited, &mut state.perform, None, 4.0, &mut engine);
        assert!(
            engine.0.is_empty(),
            "selection and timer messages must not refresh content"
        );

        // Undo restores canonical content while the runtime selection can be elsewhere.
        state.perform.clip_editor.selected = None;
        state.perform.clips = before;
        refresh_edited_clips(&edited, &mut state.perform, None, 4.0, &mut engine);
        let foniq_engine::commands::EngineCommand::EditClip { active, .. } = &engine.0[0] else {
            panic!("expected undo source")
        };
        assert!(active.source.note_clips[0].notes.is_empty());
        assert_eq!(
            acknowledged.timeline.get(track).unwrap().note_clips[0]
                .notes
                .len(),
            1,
            "Capture retains the acknowledged version"
        );
        engine.0.clear();
        let undone = Arc::clone(&state.perform.clips);
        state.perform.clips = edited;
        refresh_edited_clips(&undone, &mut state.perform, Some(id), 4.0, &mut engine);
        assert!(
            engine.0.is_empty(),
            "recording owns its live preview updates"
        );
    }
}

#[cfg(test)]
mod clipboard_tests {
    use std::sync::Arc;

    use foniq_core::id::TrackId;

    use crate::domains::arrangement::ArrangementMsg;
    use crate::domains::perform::{ClipMsg, PerformMsg};
    use crate::domains::project::ProjectMsg;
    use crate::message::Message;
    use crate::state::{ProjectTrack, Workspace};

    #[test]
    fn copy_and_paste_shortcuts_copy_a_launcher_clip_as_one_undo_step() {
        let mut app = super::super::test_support::app();
        let mut track = ProjectTrack::new(TrackId::new(), "Bass".into(), 0);
        track.kind = foniq_core::midi::TrackKind::Midi;
        let track_id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        app.state.view.workspace = Workspace::Perform;
        app.state.perform.layout = foniq_project::PerformLayout::Clips;
        let clips = |msg| Message::Perform(PerformMsg::Clips(msg));

        let _ = app.update(clips(ClipMsg::CreateMidi { track_id, row: 0 }));
        let _ = app.update(Message::Arrangement(ArrangementMsg::CopySelectedClips));
        let _ = app.update(clips(ClipMsg::SelectSlot { track_id, row: 1 }));
        let _ = app.update(Message::Arrangement(ArrangementMsg::PasteClips));
        assert!(app.state.perform.clips.at(track_id, 1).is_some());

        let _ = app.update(Message::Project(ProjectMsg::Undo));
        assert!(app.state.perform.clips.at(track_id, 1).is_none());
        assert!(app.state.perform.clips.at(track_id, 0).is_some());
    }

    #[test]
    fn a_launcher_edit_that_changes_nothing_leaves_no_undo_step() {
        let mut app = super::super::test_support::app();
        let mut midi = ProjectTrack::new(TrackId::new(), "Bass".into(), 0);
        midi.kind = foniq_core::midi::TrackKind::Midi;
        let audio = ProjectTrack::new(TrackId::new(), "Vocals".into(), 1);
        let (midi_id, audio_id) = (midi.id, audio.id);
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .extend([midi, audio]);
        app.state.view.workspace = Workspace::Perform;
        app.state.perform.layout = foniq_project::PerformLayout::Clips;
        let clips = |msg| Message::Perform(PerformMsg::Clips(msg));
        let _ = app.update(clips(ClipMsg::CreateMidi {
            track_id: midi_id,
            row: 0,
        }));
        let clip = app.state.perform.clip_editor.selected.unwrap();
        let _ = app.update(Message::Arrangement(ArrangementMsg::CopySelectedClips));
        let steps = app.state.project.history.undo.len();
        app.state.project.dirty = false;

        let _ = app.update(clips(ClipMsg::SelectSlot {
            track_id: audio_id,
            row: 0,
        }));
        let _ = app.update(Message::Arrangement(ArrangementMsg::PasteClips));
        let _ = app.update(Message::Arrangement(ArrangementMsg::CutSelectedClips));
        let _ = app.update(clips(ClipMsg::Drop {
            clip,
            track_id: audio_id,
            row: 1,
            copy: false,
        }));
        assert_eq!(app.state.project.history.undo.len(), steps);
        assert!(!app.state.project.dirty);
    }
}
