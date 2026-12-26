//! The later arms of `dispatch_command`, split from engine_drain_commands.rs.

use super::*;
use crate::engine_midi_audition::MidiAuditionVoice;

impl AudioEngine {
    /// Second part of `dispatch_command`: the commands for clips, tracks and sends.
    pub(super) fn dispatch_command_part_2(
        &mut self,
        cmd: EngineCommand,
        allowance: &mut RetirementAllowance,
    ) -> bool {
        match cmd {
            EngineCommand::MoveClip {
                track_id,
                clip_id,
                new_position,
            } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(clip) = track
                        .playback_source
                        .clips
                        .iter_mut()
                        .find(|c| c.id == clip_id)
                    {
                        clip.position = new_position;
                    }
                }
                self.recalculate_audio_length();
            }
            EngineCommand::SetClipGain {
                track_id,
                clip_id,
                linear_gain,
            } => {
                if let Some(clip) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| {
                        track
                            .playback_source
                            .clips
                            .iter_mut()
                            .find(|clip| clip.id == clip_id)
                    })
                {
                    clip.linear_gain = linear_gain;
                }
            }
            EngineCommand::SetClipMuted {
                track_id,
                clip_id,
                muted,
            } => {
                if let Some(track) = self.tracks.iter_mut().find(|track| track.id == track_id) {
                    let source = &mut track.playback_source;
                    for clip in source.clips.iter_mut().filter(|clip| clip.id == clip_id) {
                        clip.muted = muted;
                    }
                    for clip in source
                        .note_clips
                        .iter_mut()
                        .filter(|clip| clip.id == clip_id)
                    {
                        clip.muted = muted;
                    }
                    // A note held by the clip must not hang when it falls silent.
                    track.flush_notes();
                }
            }
            EngineCommand::SetClipFades {
                track_id,
                clip_id,
                fades,
            } => {
                if let Some(clip) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| {
                        track
                            .playback_source
                            .clips
                            .iter_mut()
                            .find(|clip| clip.id == clip_id)
                    })
                {
                    clip.fades = fades.clamped_to(clip.duration);
                }
            }
            EngineCommand::SetClipGainEnvelope {
                track_id,
                clip_id,
                mut envelope,
            } => {
                if let Some(clip) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| {
                        track
                            .playback_source
                            .clips
                            .iter_mut()
                            .find(|clip| clip.id == clip_id)
                    })
                {
                    std::mem::swap(&mut clip.gain_envelope, &mut envelope);
                }
                self.retire_event(EngineEvent::RetiredGainEnvelope(envelope), allowance);
            }
            EngineCommand::SetClipPlaybackDirection {
                track_id,
                clip_id,
                direction,
            } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    track
                        .playback_source
                        .set_clip_playback_direction(clip_id, direction);
                }
            }
            EngineCommand::SetClipWarpMarkers {
                track_id,
                clip_id,
                warp_markers,
            } => {
                let retired = if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id)
                {
                    track
                        .playback_source
                        .set_clip_warp_markers(clip_id, warp_markers)
                } else {
                    warp_markers
                };
                self.retire_event(EngineEvent::RetiredWarpMarkers(retired), allowance);
            }
            EngineCommand::SetClipBounds {
                track_id,
                clip_id,
                source_offset,
                start_marker,
                duration,
                loop_start,
                loop_end,
            } => {
                if let Some(clip) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| {
                        track
                            .playback_source
                            .clips
                            .iter_mut()
                            .find(|clip| clip.id == clip_id)
                    })
                {
                    clip.source_offset = source_offset;
                    clip.start_marker = start_marker;
                    clip.duration = duration;
                    clip.fades = clip.fades.clamped_to(duration);
                    clip.loop_start = loop_start;
                    clip.loop_end = loop_end;
                }
                self.recalculate_audio_length();
            }
            other => return self.dispatch_command_part_2b(other, allowance),
        }
        false
    }

    fn dispatch_command_part_2b(
        &mut self,
        cmd: EngineCommand,
        allowance: &mut RetirementAllowance,
    ) -> bool {
        let mut bus_cleanup = false;
        match cmd {
            EngineCommand::SetTrackGain(id, gain) => {
                self.set_track_gain(id, gain);
            }
            EngineCommand::SetAutomationLane {
                track_id,
                insertion,
            } => self.command_set_automation_lane(track_id, insertion, allowance),
            EngineCommand::RemoveAutomationLane { track_id, lane_id } => {
                self.remove_automation_lane(track_id, lane_id, allowance)
            }
            EngineCommand::SetTrackPan(id, pan) => {
                self.set_track_pan(id, pan);
            }
            EngineCommand::SetTrackMute(id, mute) => {
                self.set_track_mute(id, mute, allowance);
            }
            EngineCommand::SetAutomationOverride {
                track_id,
                target,
                overridden,
            } => {
                self.set_automation_override(track_id, target, overridden, allowance);
            }
            EngineCommand::UpdateAutomationGesture {
                track_id,
                target,
                normalized_value,
                begin,
            } => {
                self.update_automation_gesture(
                    track_id,
                    target,
                    normalized_value,
                    begin,
                    allowance,
                );
            }
            EngineCommand::EndAutomationGesture { track_id, target } => {
                self.end_automation_gesture(track_id, target, allowance);
            }

            // -- Busses --
            EngineCommand::AddBus(bus) => {
                if let Some(bus) = admit_channel(&mut self.buses, bus) {
                    self.dispose_channel(bus, allowance);
                }
            }
            EngineCommand::RemoveBus(id) => {
                if let Some(pos) = self.buses.iter().position(|b| b.id == id) {
                    let bus = self.buses.remove(pos);
                    self.dispose_channel(bus, allowance);
                }
                self.pending_bus_cleanup = Some((id, 0));
                bus_cleanup = true;
            }
            EngineCommand::SetSend {
                track_id,
                bus_id,
                amount,
            } => {
                if let Some(channel) = self.channel_mut(track_id).filter(|_| !track_id.is_master())
                {
                    channel.set_send(bus_id, amount.clamp(0.0, 1.0));
                }
            }
            EngineCommand::SetSendPreFader {
                track_id,
                bus_id,
                pre_fader,
            } => {
                // Tracks and returns send; the master does not.
                if let Some(channel) = self.channel_mut(track_id).filter(|_| !track_id.is_master())
                {
                    channel.set_send_pre_fader(bus_id, pre_fader);
                }
            }
            EngineCommand::SetMidiEffects(id, effects) => {
                if let Some(track) = self.tracks.iter_mut().find(|track| track.id == id) {
                    track.midi_effects = effects;
                    if let Some(instrument) = track.instrument.as_mut() {
                        instrument.set_midi_effects(effects);
                    }
                }
            }
            EngineCommand::SetTrackFrozen(id, frozen) => {
                if let Some(track) = self.tracks.iter_mut().find(|track| track.id == id) {
                    if track.frozen != frozen {
                        // Nothing may keep sounding across the change.
                        track.flush_notes();
                    }
                    track.frozen = frozen;
                    track.flush_notes();
                }
            }
            EngineCommand::SetTrackSolo(id, solo) => {
                if let Some(channel) = self.channel_mut(id) {
                    channel.solo = solo;
                }
            }
            EngineCommand::SetTrackSwingOffset(id, offset) => {
                self.set_track_swing_offset(id, offset);
            }
            EngineCommand::SetTrackDelay(id, milliseconds) => {
                if let Some(track) = self.tracks.iter_mut().find(|track| track.id == id) {
                    track.track_delay.set_milliseconds(milliseconds);
                }
            }
            EngineCommand::SetTrackMidiOutput(id, output) => {
                self.set_track_midi_output(id, output);
            }
            EngineCommand::SetMidiSync { settings, slots } => {
                self.midi_sync.set_settings(settings);
                self.midi_sync_slots = slots;
            }

            // -- Infrastructure --
            EngineCommand::SetMulticore(on) => self.multicore = on,
            EngineCommand::SetSampleRate(sr) => {
                self.sample_rate = sr;
                self.loudness.set_sample_rate(sr);
                self.recalculate_audio_length();
            }
            EngineCommand::SetEffectSpectrumTap(target) => {
                self.effect_spectrum.select(target);
            }
            EngineCommand::SetSecondEffectSpectrumTap(target) => {
                self.effect_spectrum.select_listener(1, target);
            }
            EngineCommand::SetSideSpectrumTap(target) => {
                self.side_spectrum.select(target);
                self.mid_spectrum.select(target);
            }
            other => return self.dispatch_command_part_2c(other, allowance),
        }
        bus_cleanup
    }

    fn dispatch_command_part_2c(
        &mut self,
        cmd: EngineCommand,
        allowance: &mut RetirementAllowance,
    ) -> bool {
        match cmd {
            EngineCommand::SetEffectMeterChannel {
                track_id,
                generation,
            } => self.set_effect_meter_channel(track_id, generation),

            // -- Arrangement recording / looping --
            EngineCommand::RemoveEffect(track_id, effect_id) => {
                self.command_remove_effect(track_id, effect_id, allowance)
            }
            EngineCommand::SetEffectParam {
                track_id,
                effect_id,
                param_index,
                value,
            } => self.command_set_effect_param(track_id, effect_id, param_index, value),
            EngineCommand::SetEffectBypass {
                track_id,
                effect_id,
                bypass,
            } => self.command_set_effect_bypass(track_id, effect_id, bypass),
            EngineCommand::MoveEffect {
                track_id,
                effect_id,
                new_index,
            } => self.command_move_effect(track_id, effect_id, new_index),
            EngineCommand::RemoveTrackInstrument(track_id) => {
                self.command_remove_track_instrument(track_id, allowance)
            }
            EngineCommand::SetNoteClipBounds {
                track_id,
                clip_id,
                duration_beats,
                start_marker_beats,
                loop_start_beats,
                loop_end_beats,
            } => self.command_set_note_clip_bounds(
                track_id,
                clip_id,
                duration_beats,
                start_marker_beats,
                loop_start_beats,
                loop_end_beats,
            ),
            EngineCommand::SetNoteClipGrooveGrid {
                track_id,
                clip_id,
                groove_grid,
            } => self.command_set_note_clip_groove_grid(track_id, clip_id, groove_grid),
            EngineCommand::AddNoteClip {
                track_id,
                insertion,
            } => self.command_add_note_clip(track_id, insertion, allowance),
            EngineCommand::RemoveNoteClip(track_id, clip_id) => {
                self.command_remove_note_clip(track_id, clip_id)
            }
            EngineCommand::BeginContentRebuild => {
                self.content_rebuilds += 1;
                self.apply_arrangement_end();
            }
            EngineCommand::EndContentRebuild => {
                debug_assert!(
                    self.content_rebuilds > 0,
                    "EndContentRebuild without a BeginContentRebuild"
                );
                self.content_rebuilds = self.content_rebuilds.saturating_sub(1);
                self.apply_arrangement_end();
            }
            EngineCommand::MoveNoteClip {
                track_id,
                clip_id,
                new_position_beats,
            } => self.command_move_note_clip(track_id, clip_id, new_position_beats),
            EngineCommand::AddNote {
                track_id,
                clip_id,
                insertion,
            } => self.command_add_note(track_id, clip_id, insertion, allowance),
            EngineCommand::RemoveNote {
                track_id,
                clip_id,
                note_index,
            } => self.command_remove_note(track_id, clip_id, note_index),
            EngineCommand::EditNote {
                track_id,
                clip_id,
                note_index,
                note,
            } => self.command_edit_note(track_id, clip_id, note_index, note),
            EngineCommand::SetInstrumentParam {
                track_id,
                param_index,
                value,
            } => self.command_set_instrument_param(track_id, param_index, value),
            EngineCommand::LoadSamplerSample {
                track_id,
                sample,
                sample_name,
            } => self.command_load_sampler_sample(track_id, sample, sample_name, allowance),
            EngineCommand::SetSamplerSlices { track_id, slices } => {
                self.command_set_sampler_slices(track_id, &slices)
            }
            EngineCommand::SetSamplerCuts { track_id, cuts } => {
                self.command_set_sampler_cuts(track_id, cuts)
            }
            EngineCommand::SetSamplerZoneSpec {
                track_id,
                index,
                spec,
            } => self.command_set_sampler_zone_spec(track_id, index, spec),
            EngineCommand::AddSamplerZone {
                track_id,
                sample,
                sample_name,
                spec,
            } => self.command_add_sampler_zone(track_id, sample, sample_name, spec, allowance),
            EngineCommand::RemoveSamplerZone { track_id, index } => {
                self.command_remove_sampler_zone(track_id, index, allowance)
            }
            EngineCommand::LoadDrumRackPadSample {
                track_id,
                pad_index,
                sample,
                sample_name,
            } => self.command_load_drum_rack_pad_sample(
                track_id,
                pad_index,
                sample,
                sample_name,
                allowance,
            ),
            EngineCommand::ClearDrumRackPad {
                track_id,
                pad_index,
            } => self.command_clear_drum_rack_pad(track_id, pad_index, allowance),
            EngineCommand::SetDrumRackPadState {
                track_id,
                pad_index,
                state,
            } => self.command_set_drum_rack_pad_state(track_id, pad_index, state, allowance),
            EngineCommand::SetDrumRackPadParam {
                track_id,
                pad_index,
                param_index,
                value,
            } => self.command_set_drum_rack_pad_param(track_id, pad_index, param_index, value),
            EngineCommand::SetArrangementRecording(active) => {
                self.arrangement_recording = active;
                self.transport
                    .set_audio_length(if active { None } else { self.arrangement_end() });
            }
            EngineCommand::SetArrangementLoop(enabled) => {
                self.transport.set_loop_enabled(enabled);
            }
            other => return self.dispatch_command_part_3(other, allowance),
        }
        false
    }

    /// Third part of `dispatch_command`: loops, recording and the audition bus.
    fn dispatch_command_part_3(
        &mut self,
        cmd: EngineCommand,
        allowance: &mut RetirementAllowance,
    ) -> bool {
        match cmd {
            EngineCommand::SetArrangementLoopRegion { start, end } => {
                self.transport.set_loop_region(start, end);
            }
            EngineCommand::SetClipLoop {
                track_id,
                clip_id,
                enabled,
                loop_start,
                loop_end,
            } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(clip) = track
                        .playback_source
                        .clips
                        .iter_mut()
                        .find(|c| c.id == clip_id)
                    {
                        clip.loop_enabled = enabled;
                        clip.loop_start = loop_start;
                        clip.loop_end = loop_end;
                    }
                }
            }
            EngineCommand::SetClipStartMarker {
                track_id,
                clip_id,
                start_marker,
            } => {
                if let Some(clip) = self
                    .tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .and_then(|track| {
                        track
                            .playback_source
                            .clips
                            .iter_mut()
                            .find(|clip| clip.id == clip_id)
                    })
                {
                    clip.start_marker = start_marker;
                }
            }
            EngineCommand::SetNoteClipLoop {
                track_id,
                clip_id,
                enabled,
                loop_start_beats,
                loop_end_beats,
            } => {
                if let Some(track) = self.tracks.iter_mut().find(|t| t.id == track_id) {
                    if let Some(clip) = track
                        .playback_source
                        .note_clips
                        .iter_mut()
                        .find(|c| c.id == clip_id)
                    {
                        clip.loop_enabled = enabled;
                        clip.loop_start_beats = loop_start_beats;
                        clip.loop_end_beats = loop_end_beats;
                    }
                    track.flush_notes();
                }
            }
            EngineCommand::SetNoteClipStartMarker {
                track_id,
                clip_id,
                start_marker_beats,
            } => {
                if let Some(track) = self.tracks.iter_mut().find(|track| track.id == track_id) {
                    if let Some(clip) = track
                        .playback_source
                        .note_clips
                        .iter_mut()
                        .find(|clip| clip.id == clip_id)
                    {
                        clip.start_marker_beats = start_marker_beats;
                        track.flush_notes();
                    }
                }
            }

            other => return self.dispatch_command_part_3b(other, allowance),
        }
        false
    }

    fn dispatch_command_part_3b(
        &mut self,
        cmd: EngineCommand,
        allowance: &mut RetirementAllowance,
    ) -> bool {
        match cmd {
            // -- Dedicated Audition Bus --
            EngineCommand::StartAudition {
                audio,
                start,
                looped,
            } => {
                self.audition.midi.stop();
                let fade_frames = audition_fade_frames(self.sample_rate);
                if self.transport.is_playing() && start == AuditionStart::NextBar {
                    let frames_until_start = self.frames_until_next_audition_bar();
                    self.audition
                        .queue(audio, frames_until_start, fade_frames, looped, true);
                    self.present_event(EngineEvent::AuditionQueued, allowance);
                } else {
                    self.audition.start(
                        audio,
                        fade_frames,
                        looped,
                        start == AuditionStart::NextBar,
                    );
                    self.present_event(EngineEvent::AuditionStarted, allowance);
                }
            }
            EngineCommand::ReplaceAuditionAudio { audio } => {
                let retired = self.audition.replace_audio(audio);
                self.retire_event(EngineEvent::RetiredAudioBuffer(retired), allowance);
            }
            EngineCommand::StopAudition => {
                // A queued-only audition has no voice to fade, so
                // process_audition would never emit a terminal
                // event; emit it here or a buffered AuditionQueued
                // polled after the stop leaves the UI stuck QUEUED.
                let queued_only = self.audition.queued.is_some()
                    && self.audition.active.is_none()
                    && !self.audition.has_outgoing();
                let fadeless = queued_only
                    || (self.audition.midi.is_running()
                        && self.audition.active.is_none()
                        && !self.audition.has_outgoing());
                self.audition.stop(audition_fade_frames(self.sample_rate));
                self.audition.midi.stop();
                if fadeless {
                    self.present_event(EngineEvent::AuditionStopped, allowance);
                }
            }
            EngineCommand::SeekAudition { position_frames } => {
                self.audition.seek(position_frames);
            }
            EngineCommand::SetAuditionGain(gain) => {
                self.audition.gain = gain.clamp(0.0, 2.0);
            }
            EngineCommand::StartMidiAudition {
                pattern,
                target,
                start,
                looped,
            } => {
                self.audition.stop(audition_fade_frames(self.sample_rate));
                let synchronized = start == AuditionStart::NextBar;
                let voice = MidiAuditionVoice::new(pattern, target, looped, synchronized);
                if self.transport.is_playing() && synchronized {
                    let frames_until_start = self.frames_until_next_audition_bar();
                    self.audition.midi.queue(voice, frames_until_start);
                    self.present_event(EngineEvent::AuditionQueued, allowance);
                } else {
                    self.audition.midi.start(voice);
                    self.present_event(EngineEvent::AuditionStarted, allowance);
                }
            }
            EngineCommand::SetAuditionVoice(voice) => {
                if let Some(old) = self.audition.midi.replace_preview_voice(voice) {
                    self.dispose_instrument(old, allowance);
                }
            }

            EngineCommand::AllNotesOff => {
                for track in &mut self.tracks {
                    track.release_every_note();
                    // As a MIDI reset: the wheels and pressure go back to
                    // rest, whatever moved them.
                    if let Some(instrument) = track.instrument.as_mut() {
                        instrument.set_pitch_bend(0.0);
                        instrument.set_modulation(0.0);
                        for expression in foniq_core::midi_expression::MidiExpression::AT_REST {
                            instrument.expression(expression);
                        }
                    }
                }
                self.audition.midi.release_preview_voice();
            }

            EngineCommand::InsertEffect {
                track_id,
                effect_id,
                effect,
                position,
            } => self.command_insert_effect(track_id, effect_id, effect, position, allowance),
            EngineCommand::AuditionNote {
                track_id,
                pitch,
                velocity,
                on,
            } => self.command_audition_note(track_id, pitch, velocity, on),
            EngineCommand::SetInstrument {
                track_id,
                instrument,
            } => self.command_set_instrument(track_id, instrument, allowance),
            EngineCommand::SetRouting { .. }
            | EngineCommand::SetArrangementLoopRegion { .. }
            | EngineCommand::SetClipLoop { .. }
            | EngineCommand::SetClipStartMarker { .. }
            | EngineCommand::SetNoteClipLoop { .. }
            | EngineCommand::SetNoteClipStartMarker { .. }
            | EngineCommand::UpdateAutomationRouting { .. }
            | EngineCommand::RejectRoutingUpdate { .. }
            | EngineCommand::ResumeDeviceReconfiguration { .. }
            | EngineCommand::RejectDeviceReconfiguration { .. }
            | EngineCommand::StartPerformanceCapture
            | EngineCommand::StopPerformanceCapture
            | EngineCommand::ExternalPitchBend { .. }
            | EngineCommand::ExternalExpression { .. }
            | EngineCommand::ExternalModulation { .. }
            | EngineCommand::ExternalNoteExpression { .. }
            | EngineCommand::ExternalNoteOn { .. }
            | EngineCommand::ExternalNoteOff { .. }
            | EngineCommand::ArmClipRecord { .. }
            | EngineCommand::StopClipRecord { .. }
            | EngineCommand::RefreshClip { .. }
            | EngineCommand::EditClip { .. }
            | EngineCommand::BeginClipPerformance
            | EngineCommand::QueueClips { .. }
            | EngineCommand::QueueClipsAt { .. }
            | EngineCommand::QueueScene { .. }
            | EngineCommand::ResetPerformMeter
            | EngineCommand::Play
            | EngineCommand::PlayWithCountIn { .. }
            | EngineCommand::Stop
            | EngineCommand::Seek { .. }
            | EngineCommand::QueueJump { .. }
            | EngineCommand::SetMetronomeVolume { .. }
            | EngineCommand::ResetLoudness
            | EngineCommand::StampMidiInput { .. }
            | EngineCommand::SetLoudnessRestarts { .. }
            | EngineCommand::SetMeterMap { .. }
            | EngineCommand::SetModulator { .. }
            | EngineCommand::SetModulationLink { .. }
            | EngineCommand::SetMetronome { .. }
            | EngineCommand::SetBpm { .. }
            | EngineCommand::SetProjectSwing { .. }
            | EngineCommand::UnloadAudio
            | EngineCommand::AddTrack { .. }
            | EngineCommand::RemoveTrack { .. }
            | EngineCommand::ReorderTracks { .. }
            | EngineCommand::AddClip { .. }
            | EngineCommand::RemoveClip { .. }
            | EngineCommand::ReplaceClipAudio { .. }
            | EngineCommand::SetClipTempoRate { .. }
            | EngineCommand::ReplaceClipBuffer { .. }
            | EngineCommand::MoveClip { .. }
            | EngineCommand::SetClipGain { .. }
            | EngineCommand::SetClipMuted { .. }
            | EngineCommand::SetClipFades { .. }
            | EngineCommand::SetClipGainEnvelope { .. }
            | EngineCommand::SetClipPlaybackDirection { .. }
            | EngineCommand::SetClipWarpMarkers { .. }
            | EngineCommand::SetClipBounds { .. }
            | EngineCommand::SetTrackGain { .. }
            | EngineCommand::SetAutomationLane { .. }
            | EngineCommand::RemoveAutomationLane { .. }
            | EngineCommand::SetTrackPan { .. }
            | EngineCommand::SetTrackMute { .. }
            | EngineCommand::SetAutomationOverride { .. }
            | EngineCommand::UpdateAutomationGesture { .. }
            | EngineCommand::EndAutomationGesture { .. }
            | EngineCommand::AddBus { .. }
            | EngineCommand::RemoveBus { .. }
            | EngineCommand::SetSend { .. }
            | EngineCommand::SetSendPreFader { .. }
            | EngineCommand::SetMidiEffects { .. }
            | EngineCommand::SetTrackFrozen { .. }
            | EngineCommand::SetTrackSolo { .. }
            | EngineCommand::SetTrackSwingOffset { .. }
            | EngineCommand::SetTrackDelay { .. }
            | EngineCommand::SetTrackMidiOutput { .. }
            | EngineCommand::SetMidiSync { .. }
            | EngineCommand::SetMulticore { .. }
            | EngineCommand::SetSampleRate { .. }
            | EngineCommand::SetEffectSpectrumTap { .. }
            | EngineCommand::SetSecondEffectSpectrumTap { .. }
            | EngineCommand::SetSideSpectrumTap { .. }
            | EngineCommand::SetEffectMeterChannel { .. }
            | EngineCommand::RemoveEffect { .. }
            | EngineCommand::SetEffectParam { .. }
            | EngineCommand::SetEffectBypass { .. }
            | EngineCommand::MoveEffect { .. }
            | EngineCommand::RemoveTrackInstrument { .. }
            | EngineCommand::SetNoteClipBounds { .. }
            | EngineCommand::SetNoteClipGrooveGrid { .. }
            | EngineCommand::AddNoteClip { .. }
            | EngineCommand::RemoveNoteClip { .. }
            | EngineCommand::BeginContentRebuild
            | EngineCommand::EndContentRebuild
            | EngineCommand::MoveNoteClip { .. }
            | EngineCommand::AddNote { .. }
            | EngineCommand::RemoveNote { .. }
            | EngineCommand::EditNote { .. }
            | EngineCommand::SetInstrumentParam { .. }
            | EngineCommand::LoadSamplerSample { .. }
            | EngineCommand::SetSamplerSlices { .. }
            | EngineCommand::SetSamplerZoneSpec { .. }
            | EngineCommand::SetSamplerCuts { .. }
            | EngineCommand::AddSamplerZone { .. }
            | EngineCommand::RemoveSamplerZone { .. }
            | EngineCommand::LoadDrumRackPadSample { .. }
            | EngineCommand::ClearDrumRackPad { .. }
            | EngineCommand::SetDrumRackPadState { .. }
            | EngineCommand::SetDrumRackPadParam { .. }
            | EngineCommand::SetArrangementRecording { .. }
            | EngineCommand::SetArrangementLoop { .. } => {}
        }
        false
    }
}
