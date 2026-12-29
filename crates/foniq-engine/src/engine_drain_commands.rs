//! Audio-thread engine command dispatch (`AudioEngine::drain_commands`).
//! Split from engine.rs. Runs in the audio callback: keep allocation-free and lock-free.

use super::*;
use foniq_core::id::ClipId;

#[path = "engine_drain_commands_more.rs"]
mod more;

enum CommandSource {
    Transport,
    Main,
}

impl AudioEngine {
    /// Drain all pending commands from the ring buffer without blocking.
    pub(super) fn drain_commands(&mut self) {
        self.rendered_callback_frames = 0;
        self.drain_live_notes();
        self.flush_presentation();
        if self.pending_source_cleanup {
            self.pending_source_cleanup = false;
            self.continue_clear_clip_sources();
            if self.pending_source_cleanup {
                return;
            }
        }
        self.continue_capture_replay();
        if self.capture_replay.is_some() {
            return;
        }
        self.continue_clip_batch(self.performance_position);
        if self.clip_batch_blocks_commands() {
            return;
        }
        self.return_retired_routing();
        self.flush_retirements();
        self.clean_removed_bus_automation();
        self.continue_clip_insertion();
        loop {
            self.flush_retirements();
            if !self.flush_removed_clip_owners() {
                break;
            }
            if self.capture_replay.is_some() || self.clip_batch_blocks_commands() {
                break;
            }
            let Some(_) = self.next_command() else {
                break;
            };
            // Track-sized cancellation retains the remaining owners/intents.
            // Admission covers only the bounded command body.
            if self.scheduled_presentation.capacity() - self.scheduled_presentation.len()
                < presentation_queue::COMMAND_PRESENTATION_RESERVE
            {
                self.fail_presentation();
                break;
            }
            if self.scheduled_presentation.len() + 2 >= self.scheduled_presentation.capacity()
                || self.pending_bus_cleanup.is_some()
                || self.pending_retirements.available()
                    < self
                        .next_command()
                        .map_or(2, |cmd| cmd.retirement_reserve())
                || !self.channel_retirement.has_capacity()
            {
                break;
            }
            // A stalled UI must retain plan ownership, without callback
            // destruction or unbounded leaked retirement buffers.
            if self.retired_routing.is_some()
                && matches!(
                    self.next_command(),
                    Some(
                        EngineCommand::SetRouting(_)
                            | EngineCommand::UpdateAutomationRouting(_)
                            | EngineCommand::ResumeDeviceReconfiguration { .. }
                    )
                )
            {
                break;
            }
            let budget = self
                .next_command()
                .map_or(2, |cmd| cmd.retirement_reserve());
            let Some(mut allowance) = self.pending_retirements.reserve(budget) else {
                break;
            };
            let Some(mut cmd) = self.pop_next_command() else {
                break;
            };
            // A NaN or an infinity in a gain, a pan or a parameter is refused:
            // it would turn the output to NaN, and an effect could keep it.
            if cmd.has_non_finite_number() {
                continue;
            }
            cmd.clean_non_finite_payload();
            let bus_cleanup = self.dispatch_command(cmd, &mut allowance);
            // The command's conservative unused credits cannot block the
            // independently admitted, track-sized lane cleanup at this point.
            drop(allowance);
            if bus_cleanup {
                self.clean_removed_bus_automation();
            }
        }
    }

    /// The notes the MIDI driver sent straight here: taken before any
    /// command of the interface, and played at the frame of the block they
    /// were stamped with (the start, for one with no stamp). One that finds no
    /// room to be retired stays for the next block.
    fn drain_live_notes(&mut self) {
        // A key never lands before one that came ahead of it, whatever the
        // stamps say: an up must not overtake its down.
        let mut floor = 0;
        while let Ok(note) = self.live_note_rx.peek().copied() {
            if self.capture_replay.is_some() {
                // A replayed capture owns the live input: the key is dropped.
                let _ = self.live_note_rx.pop();
                continue;
            }
            // The room a command needs to be presented, as for any command.
            if self.scheduled_presentation.capacity() - self.scheduled_presentation.len()
                < presentation_queue::COMMAND_PRESENTATION_RESERVE
            {
                break;
            }
            let reserve = EngineCommand::ExternalNoteOn {
                track_id: note.track_id,
                pitch: note.pitch,
                velocity: 1,
            }
            .retirement_reserve();
            let Some(mut allowance) = self.pending_retirements.reserve(reserve) else {
                break;
            };
            let _ = self.live_note_rx.pop();
            floor = note.frame.max(floor);
            if note.velocity == 0 {
                self.command_external_note_off_at(note.track_id, note.pitch, floor, &mut allowance);
            } else {
                self.command_external_note_on_at(
                    note.track_id,
                    note.pitch,
                    note.velocity,
                    floor,
                    &mut allowance,
                );
            }
        }
    }

    /// A ready transport command first; otherwise the main ring, unless a
    /// content edit is waiting for storage.
    fn next_source(&self) -> Option<CommandSource> {
        if self.transport_rx.ready().is_some() {
            Some(CommandSource::Transport)
        } else if self.pending_clip_insertion.is_some() || self.cmd_rx.is_empty() {
            None
        } else {
            Some(CommandSource::Main)
        }
    }

    fn next_command(&self) -> Option<&EngineCommand> {
        match self.next_source()? {
            CommandSource::Transport => self.transport_rx.ready(),
            CommandSource::Main => self.cmd_rx.peek().ok(),
        }
    }

    fn pop_next_command(&mut self) -> Option<EngineCommand> {
        match self.next_source()? {
            CommandSource::Transport => self.transport_rx.pop_ready(),
            CommandSource::Main => {
                let cmd = self.cmd_rx.pop().ok()?;
                self.transport_rx.record_main_command(&cmd);
                Some(cmd)
            }
        }
    }

    fn arrangement_clip_mut(
        &mut self,
        track_id: TrackId,
        clip_id: ClipId,
    ) -> Option<&mut EngineClip> {
        self.tracks
            .iter_mut()
            .find(|track| track.id == track_id)
            .and_then(|track| {
                track
                    .playback_source
                    .clips
                    .iter_mut()
                    .find(|clip| clip.id == clip_id)
            })
    }

    fn dispatch_command(
        &mut self,
        mut cmd: EngineCommand,
        allowance: &mut RetirementAllowance,
    ) -> bool {
        // Whatever the command changes, resting effects hear it again.
        for node in &mut self.routing.as_mut().nodes {
            node.quiet_frames = 0;
        }
        self.prepare_device_edit(&mut cmd);
        if self.retain_device_parameter(&cmd) {
            return false;
        }
        if cmd.edits_effect_chain() {
            self.compensation_plan.expect_structural_plan();
        }
        match cmd {
            EngineCommand::SetRouting(prepared) => self.command_set_routing(prepared),
            EngineCommand::UpdateAutomationRouting(prepared) => {
                self.command_update_automation_routing(prepared)
            }
            EngineCommand::RejectRoutingUpdate { reason } => {
                self.command_reject_routing_update(reason, allowance)
            }
            EngineCommand::ResumeDeviceReconfiguration { device, routing } => {
                self.command_resume_device_reconfiguration(device, routing, allowance)
            }
            EngineCommand::RejectDeviceReconfiguration { device, reason } => {
                self.command_reject_device_reconfiguration(device, reason, allowance)
            }
            EngineCommand::StartPerformanceCapture => {
                self.command_start_performance_capture(allowance)
            }
            EngineCommand::StopPerformanceCapture => {
                self.command_stop_performance_capture(allowance)
            }
            EngineCommand::ExternalPitchBend {
                track_id,
                semitones,
            } => {
                if let Some(instrument) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| track.instrument.as_mut())
                {
                    instrument.set_pitch_bend(semitones);
                }
            }
            EngineCommand::ExternalExpression {
                track_id,
                expression,
            } => {
                if let Some(instrument) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| track.instrument.as_mut())
                {
                    instrument.expression(expression);
                }
            }
            EngineCommand::ExternalNoteExpression {
                track_id,
                pitch,
                expression,
            } => {
                if let Some(instrument) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| track.instrument.as_mut())
                {
                    instrument.set_note_expression(pitch, expression);
                }
            }
            EngineCommand::ExternalModulation { track_id, amount } => {
                if let Some(instrument) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| track.instrument.as_mut())
                {
                    instrument.set_modulation(amount);
                }
            }
            EngineCommand::ExternalNoteOn {
                track_id,
                pitch,
                velocity,
            } => self.command_external_note_on(track_id, pitch, velocity, allowance),
            EngineCommand::ExternalNoteOff { track_id, pitch } => {
                self.command_external_note_off(track_id, pitch, allowance)
            }
            EngineCommand::ArmClipRecord {
                free_length,
                prepared,
                count_in_bars,
            } => self.arm_clip_record(prepared, count_in_bars, free_length, allowance),
            EngineCommand::StopClipRecord { immediate } => {
                self.stop_clip_record(immediate, allowance)
            }
            EngineCommand::RefreshClip(prepared) => self.refresh_clip(prepared, allowance),
            EngineCommand::EditClip { active, queued } => self.edit_clip(active, queued, allowance),
            EngineCommand::BeginClipPerformance => self.begin_clip_performance(allowance),
            EngineCommand::QueueClips {
                clips,
                quantization,
            } => self.queue_clips(clips, quantization, None, allowance),
            EngineCommand::QueueClipsAt {
                clips,
                at,
                otherwise,
            } => self.queue_clips(clips, otherwise, Some(at), allowance),
            EngineCommand::QueueScene {
                clips,
                quantization,
                tempo,
                signature,
            } => self.queue_scene(clips, quantization, tempo, signature, allowance),
            EngineCommand::ResetPerformMeter => self.perform_meter = Default::default(),
            EngineCommand::Play => self.command_play(allowance),
            EngineCommand::PlayWithCountIn { bars } => {
                self.command_play_with_count_in(bars, allowance)
            }
            EngineCommand::Stop => self.command_stop(allowance),
            EngineCommand::Seek(pos) => self.command_seek(pos, allowance),
            EngineCommand::QueueJump { at, to } => self.command_queue_jump(at, to, allowance),
            EngineCommand::SetMetronomeVolume(volume) => {
                if volume.is_finite() {
                    self.metronome_volume = volume.clamp(0.0, 2.0);
                }
            }
            EngineCommand::ResetLoudness => self.loudness.reset(),
            EngineCommand::StampMidiInput { token } => {
                // The position heard, behind the one rendered by whatever
                // delay compensation holds the output back.
                let held_back = u64::from(self.routing.compensation.output_latency);
                let position = self.transport.position().saturating_sub(held_back);
                let _ = self
                    .event_tx
                    .push(EngineEvent::MidiInputStamped { token, position });
            }
            EngineCommand::SetLoudnessRestarts(restarts) => self.loudness_restarts = restarts,
            EngineCommand::SetMeterMap(meter) => {
                self.meter = meter;
            }
            EngineCommand::SetModulator {
                track_id,
                slot,
                settings,
            } => {
                if let Some(track) = self.channel_mut(track_id) {
                    track.modulation.set_modulator(usize::from(slot), settings);
                }
            }
            EngineCommand::SetModulationLink {
                track_id,
                slot,
                link,
                value,
            } => {
                if let Some(track) = self.channel_mut(track_id) {
                    track
                        .modulation
                        .set_link(usize::from(slot), usize::from(link), value);
                }
            }
            EngineCommand::SetMetronome(enabled) => {
                self.metronome = enabled;
            }
            EngineCommand::SetBpm(bpm) => self.set_project_tempo(bpm),
            EngineCommand::SetProjectSwing(swing) => {
                self.project_swing = swing;
            }
            EngineCommand::UnloadAudio => {
                self.cancel_presentation();
                let was_clip_performance = self.clip_performance;
                self.clear_clip_performance(allowance);
                self.stop_heard_capture(allowance);
                self.arrangement_audio_length = None;
                self.arrangement_recording = false;
                self.clock_domain = ClockDomain::Arrange;
                self.transport.set_audio_length(None);
                self.transport.stop();
                if was_clip_performance {
                    self.clip_event(EngineEvent::PlaybackStopped, allowance);
                } else {
                    self.present_event(EngineEvent::PlaybackStopped, allowance);
                }
            }
            other => return self.dispatch_command_part_1b(other, allowance),
        }
        false
    }

    fn dispatch_command_part_1b(
        &mut self,
        cmd: EngineCommand,
        allowance: &mut RetirementAllowance,
    ) -> bool {
        match cmd {
            // -- Multi-track commands --
            EngineCommand::AddTrack(track) => {
                if let Some(track) = admit_channel(&mut self.tracks, track) {
                    self.dispose_channel(track, allowance);
                }
                self.recalculate_audio_length();
            }
            EngineCommand::RemoveTrack(id) => {
                // What its hardware port holds ends with it.
                self.set_track_midi_output(id, None);
                if let Some(pos) = self.tracks.iter().position(|t| t.id == id) {
                    let track = self.tracks.remove(pos);
                    self.dispose_channel(track, allowance);
                }
                self.recalculate_audio_length();
            }
            EngineCommand::ReorderTracks(order) => {
                let mut destination = 0;
                for id in &order {
                    while let Some(offset) = self.tracks[destination..]
                        .iter()
                        .position(|track| track.id == *id)
                    {
                        // A stable prefix move keeps unspecified channels in
                        // order without the stable sort's scratch allocation.
                        self.tracks[destination..=destination + offset].rotate_right(1);
                        destination += 1;
                    }
                }
                self.retire_event(EngineEvent::RetiredTrackOrder(order), allowance);
            }
            EngineCommand::AddClip {
                insertion,
                track_id,
                clip_id,
                audio,
                position,
                source_offset,
                start_marker,
                duration,
                loop_enabled,
                loop_start,
                loop_end,
                linear_gain,
                fades,
                gain_envelope,
                playback_direction,
                warp_markers,
            } => {
                self.command_add_clip(
                    track_id,
                    EngineClip {
                        gain_envelope,
                        tempo_rate: 1.0,
                        follows_tempo: false,
                        audition: insertion.audition,
                        muted: insertion.muted,
                        id: clip_id,
                        audio,
                        position,
                        source_offset,
                        start_marker,
                        duration,
                        loop_enabled,
                        loop_start,
                        loop_end,
                        linear_gain,
                        fades: fades.clamped_to(duration),
                        playback_direction,
                        warp_markers,
                    },
                    insertion,
                    allowance,
                );
            }
            EngineCommand::RemoveClip(track_id, clip_id) => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track.playback_source.remove_audio_clips(clip_id);
                }
                self.recalculate_audio_length();
            }
            EngineCommand::ReplaceClipAudio {
                track_id,
                clip_id,
                audio,
                duration,
                source_offset,
                start_marker,
                loop_start,
                loop_end,
            } => {
                let retired = if let Some(clip) = self.arrangement_clip_mut(track_id, clip_id) {
                    let retired = std::mem::replace(&mut clip.audio, audio);
                    clip.duration = duration;
                    clip.fades = clip.fades.clamped_to(duration);
                    clip.source_offset = source_offset;
                    clip.start_marker = start_marker;
                    clip.loop_start = loop_start;
                    clip.loop_end = loop_end;
                    clip.tempo_rate = 1.0;
                    retired
                } else {
                    audio
                };
                self.retire_event(EngineEvent::RetiredAudioBuffer(retired), allowance);
                self.recalculate_audio_length();
            }
            EngineCommand::SetClipTempoRate {
                track_id,
                clip_id,
                tempo_rate,
            } => {
                if let Some(clip) = self.arrangement_clip_mut(track_id, clip_id) {
                    clip.tempo_rate = tempo_rate;
                }
                self.recalculate_audio_length();
            }
            EngineCommand::ReplaceClipBuffer {
                track_id,
                clip_id,
                audio,
            } => {
                let retired = if let Some(clip) = self.arrangement_clip_mut(track_id, clip_id) {
                    std::mem::replace(&mut clip.audio, audio)
                } else {
                    audio
                };
                self.retire_event(EngineEvent::RetiredAudioBuffer(retired), allowance);
            }
            other => return self.dispatch_command_part_2(other, allowance),
        }
        false
    }

    /// How long a synchronized audition waits for the next bar of the
    /// clock the project is heard on.
    fn frames_until_next_audition_bar(&self) -> u64 {
        let clock_position = self.effective_position();
        next_audition_boundary(clock_position, self.transport.bpm(), self.sample_rate, 4)
            .saturating_sub(clock_position)
    }

    pub(super) fn recalculate_audio_length(&mut self) {
        let samples_per_beat = if self.transport.bpm() > 0.0 {
            self.sample_rate as f64 * 60.0 / self.transport.bpm()
        } else {
            0.0
        };
        let total = calculate_total_length(
            self.tracks
                .iter()
                .map(|track| track.playback_source.as_ref()),
            samples_per_beat,
        );
        self.arrangement_audio_length = (total > 0).then_some(total);
        self.apply_arrangement_end();
    }

    /// Perform and arrangement recording run without an end.
    fn apply_arrangement_end(&mut self) {
        if !self.clip_performance && !self.arrangement_recording {
            self.transport.set_audio_length(self.arrangement_end());
        }
    }

    /// Where Arrange playback stops on its own.
    pub(super) fn arrangement_end(&self) -> Option<u64> {
        if self.content_rebuilds > 0 {
            None
        } else {
            self.arrangement_audio_length
        }
    }
}

/// Returns the channel when its reserved list is full, so it is retired
/// instead of growing the list in the callback.
fn admit_channel(
    channels: &mut crate::mixer::ChannelList,
    channel: Box<EngineTrack>,
) -> Option<Box<EngineTrack>> {
    if channels.len() < channels.capacity() {
        channels.push(channel);
        None
    } else {
        debug_assert!(false, "the UI keeps channels within CHANNEL_CAPACITY");
        Some(channel)
    }
}
