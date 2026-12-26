//! Arming a MIDI track, the record button's choice between the two kinds of
//! take, and landing what the keyboards played as a clip.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use foniq_core::id::{ClipId, TrackId};
use foniq_engine::commands::EngineCommand;

use crate::domains::hardware_keys::HardwareKeys;
use crate::domains::midi_recording::Landing;
use crate::domains::transport::TransportMsg;
use crate::domains::EngineHandle;
use crate::message::Message;
use crate::state::{ArrangementSelection, AudioStreamHealth, UiNoteClip, Workspace};
use foniq_engine::live_midi::LiveNote;

use super::*;

/// The engine commands a keyboard event asks for, held to be looked at
/// before they go.
pub(super) struct Played {
    commands: Vec<EngineCommand>,
    sample_rate: u32,
}

impl EngineHandle for Played {
    fn send(&mut self, command: EngineCommand) {
        self.commands.push(command);
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

/// How long before the position the engine stamps a key was heard to be
/// played: what the event took to get there, what the output still holds,
/// and half a block, on average, before the engine took the command.
fn lead(since_received: Duration, buffer: u32, periods: u32, sample_rate: u32) -> Duration {
    let frames = f64::from(buffer) * (f64::from(periods) + 0.5);
    since_received + Duration::from_secs_f64(frames / f64::from(sample_rate.max(1)))
}

impl App {
    /// Runs `play` over the hardware keys and sends what it asks, having
    /// each key of the track being recorded placed in the song. `received` is
    /// when the event came in.
    pub(super) fn take_played_keys(
        &mut self,
        play: impl FnOnce(&mut HardwareKeys, &mut Played),
        received: Instant,
    ) {
        let mut played = Played {
            commands: Vec::new(),
            sample_rate: self.state.transport.sample_rate,
        };
        let keys = self.direct_midi.clone();
        play(&mut keys.keys(), &mut played);
        for command in played.commands {
            let key = match &command {
                EngineCommand::ExternalNoteOn {
                    track_id,
                    pitch,
                    velocity,
                } => Some((*track_id, *pitch, Some(*velocity))),
                EngineCommand::ExternalNoteOff { track_id, pitch } => {
                    Some((*track_id, *pitch, None))
                }
                _ => None,
            };
            let gesture = match &command {
                EngineCommand::ExternalExpression {
                    track_id,
                    expression,
                } => Some((*track_id, *expression)),
                _ => None,
            };
            self.send_command(command);
            if let Some((track, expression)) = gesture {
                let beats = self.beats_since(received);
                let take = &mut self.state.midi_recording;
                if let Some(token) = take.expect_gesture(track, expression, beats) {
                    self.send_command(EngineCommand::StampMidiInput { token });
                }
            }
            if let Some((track, pitch, velocity)) = key {
                self.show_played_drum(track, pitch, velocity);
                self.place_played_key(track, pitch, velocity, received);
            }
        }
    }

    /// Keys the driver's thread already played: they only join the take.
    pub(super) fn take_keys_played_directly(&mut self, notes: &[LiveNote], received: Instant) {
        for note in notes {
            let velocity = (note.velocity > 0).then_some(note.velocity);
            self.show_played_drum(note.track_id, note.pitch, velocity);
            self.place_played_key(note.track_id, note.pitch, velocity, received);
        }
    }

    /// Has an Analog Drums card show the drum just struck.
    fn show_played_drum(&mut self, track: TrackId, pitch: u8, velocity: Option<u8>) {
        use foniq_instruments::analog_drums::Drum;
        let Some(drum) = velocity.and_then(|_| Drum::from_note(pitch)) else {
            return;
        };
        let is_drums = self.state.find_track(track).is_some_and(|track| {
            track.instrument_kind == Some(foniq_core::midi::InstrumentKind::AnalogDrums)
        });
        if is_drums {
            self.instrument_panels.entry(track).or_default().update(
                crate::domains::instrument_card::InstrumentCardMsg::ShowDrum(track, drum as usize),
            );
        }
    }

    /// Has a key of the track being recorded placed in the song.
    fn place_played_key(
        &mut self,
        track: TrackId,
        pitch: u8,
        velocity: Option<u8>,
        received: Instant,
    ) {
        let beats = self.beats_since(received);
        if let Some(token) = self
            .state
            .midi_recording
            .expect(track, pitch, velocity, beats)
        {
            self.send_command(EngineCommand::StampMidiInput { token });
        }
    }

    /// Beats between hearing what came in at `received` and now.
    fn beats_since(&self, received: Instant) -> f64 {
        let audio = &self.state.audio_settings;
        let seconds = lead(
            received.elapsed(),
            audio.buffer_size,
            audio.output_periods,
            self.state.transport.sample_rate,
        )
        .as_secs_f64();
        let offset = f64::from(self.state.midi_timing_offset_ms) / 1_000.0;
        (seconds + offset) * self.state.transport.bpm / 60.0
    }

    /// The engine placed a key: it joins the take.
    pub(super) fn place_recorded_key(&mut self, token: u32, position: u64) {
        let per_beat = self.state.transport.samples_per_beat();
        if per_beat > 0.0 {
            self.state
                .midi_recording
                .stamped(token, position as f64 / per_beat);
        }
    }

    pub(super) fn toggle_midi_track_arm(&mut self, track_id: TrackId) -> Task<Message> {
        if self.state.midi_recording.is_busy() {
            self.state.status_text = "Stop recording before changing the armed track".into();
            return Task::none();
        }
        let Some(track) = self.state.find_track(track_id) else {
            return Task::none();
        };
        let name = track.name.clone();
        if self.state.midi_recording.armed == Some(track_id) {
            self.state.midi_recording.armed = None;
            // The armed track is saved with the project.
            self.state.project.dirty = true;
            self.state.status_text = format!("{name} disarmed");
            return Task::none();
        }
        if !track.is_playable_midi_target() {
            self.state.status_text = format!("Add an instrument to {name} before arming it");
            return Task::none();
        }
        if self.refuse_frozen_track(track_id) {
            return Task::none();
        }
        // One track is armed at a time, as when Live arms exclusively.
        let mut task = Task::none();
        if let Some(audio) = self.state.audio_recording.armed_track {
            if self.state.audio_recording.is_busy() {
                self.state.status_text = "Stop recording before changing the armed track".into();
                return Task::none();
            }
            task = self.update(Message::ToggleAudioTrackArm(audio));
        }
        self.state.midi_recording.armed = Some(track_id);
        self.state.project.dirty = true;
        self.state.status_text = if self.midi_ports.open.is_empty() {
            format!("{name} armed · turn on a MIDI input in Settings > MIDI")
        } else {
            format!("{name} armed for MIDI")
        };
        task
    }

    /// The record button: ends the take under way, or starts the kind the
    /// armed track records.
    pub(super) fn toggle_recording(&mut self) -> Task<Message> {
        if self.state.midi_recording.is_recording() {
            self.stop_midi_recording();
            return self.update(Message::Transport(TransportMsg::Stop));
        }
        if self.state.midi_recording.is_busy() {
            self.state.status_text = "Finishing the recorded take…".into();
            return Task::none();
        }
        if self.state.audio_recording.is_busy() || self.state.midi_recording.armed.is_none() {
            return self.toggle_audio_recording();
        }
        self.begin_midi_recording()
    }

    fn begin_midi_recording(&mut self) -> Task<Message> {
        let refusal = if self.state.view.workspace != Workspace::Arrange {
            Some("MIDI recording is available in Arrange")
        } else if self.state.tempo_lane().is_some() {
            Some("Remove the tempo automation to record")
        } else if self.state.perform.clip_record.is_active()
            || self.state.perform.capture.is_active()
        {
            Some("Stop Perform playback before recording")
        } else if !matches!(self.state.audio_stream_health, AudioStreamHealth::Running) {
            Some("Recording needs a running audio output")
        } else {
            None
        };
        if let Some(refusal) = refusal {
            self.state.status_text = refusal.into();
            return Task::none();
        }
        let Some(track) = self.state.midi_recording.armed else {
            return Task::none();
        };
        if self.refuse_frozen_track(track) {
            return Task::none();
        }
        let transport = &self.state.transport;
        let playing = transport.will_play();
        let start = if playing {
            transport.position_beats()
        } else {
            transport.play_start_beats
        };
        let loop_region = transport
            .loop_enabled
            .then_some((transport.loop_start_beats, transport.loop_end_beats));
        if !self.state.midi_recording.begin(start, loop_region) {
            return Task::none();
        }
        let count_in = if playing {
            0
        } else {
            self.state.record_count_in
        };
        if count_in > 0 {
            self.state.midi_recording.wait_for_count_in();
        }
        // The take may run past the last clip: this goes ahead of Play so
        // the song does not stop at its old end.
        self.send_command(EngineCommand::SetArrangementRecording(true));
        self.state.status_text = if self.midi_ports.open.is_empty() {
            "Recording MIDI · no MIDI input is on (Settings > MIDI)".into()
        } else {
            "Recording MIDI".into()
        };
        if playing {
            Task::none()
        } else {
            self.play_for_take(count_in)
        }
    }

    /// Starts the song for a take, behind `count_in` bars.
    pub(super) fn play_for_take(&mut self, count_in: u8) -> Task<Message> {
        self.update(Message::Transport(if count_in > 0 {
            TransportMsg::PlayWithCountIn(count_in)
        } else {
            TransportMsg::Play
        }))
    }

    /// Ends the take where the song is now; it lands once its last keys are
    /// placed.
    pub(super) fn stop_midi_recording(&mut self) {
        if !self.state.midi_recording.is_recording() {
            return;
        }
        let end = self.state.transport.position_beats();
        self.state.midi_recording.stop(end, Instant::now());
        self.state.status_text = "Finishing the recorded take…".into();
    }

    /// Each tick: forgets an armed track that is gone, ends a take the
    /// transport left behind, and lands a finished one.
    pub(super) fn settle_midi_recording(&mut self, now: Instant) {
        let armed_gone = self.state.midi_recording.armed.is_some_and(|id| {
            self.state
                .find_track(id)
                .is_none_or(|track| !track.is_playable_midi_target())
        });
        if armed_gone {
            self.state.midi_recording.armed = None;
            self.state.midi_recording.discard();
        }
        if self.state.midi_recording.is_recording()
            && self.state.transport.playback == crate::state::PlaybackPhase::Stopped
        {
            self.stop_midi_recording();
        }
        // The count is the sign that the keys are being taken.
        let count = self.state.midi_recording.note_count();
        if self.state.midi_recording.is_recording() && count > 0 {
            self.state.status_text = format!(
                "Recording MIDI · {count} note{}",
                if count == 1 { "" } else { "s" }
            );
        }
        let grid = self.state.record_quantize.then_some(self.state.record_grid);
        match self.state.midi_recording.finish(now, grid) {
            Some(Some(landing)) => self.land_midi_take(landing),
            Some(None) => self.state.status_text = "Nothing was played: no clip recorded".into(),
            None => {}
        }
    }

    /// The take becomes a clip, over whatever it covers on its track.
    pub(super) fn land_midi_take(&mut self, mut landing: Landing) {
        if self.state.find_track(landing.track).is_none() {
            return;
        }
        self.push_undo_snapshot(None);
        let mut name = None;
        if self.state.record_overdub {
            // The clips under the take hand it their notes, then make way.
            // A muted one is not heard, so its notes stay out of the take.
            let end = landing.position_beats + landing.duration_beats;
            let under: Vec<UiNoteClip> = self
                .state
                .arrange_content(landing.track)
                .map_or(&[][..], |content| &content.note_clips[..])
                .iter()
                .filter(|clip| {
                    !clip.muted
                        && clip.position_beats < end
                        && clip.position_beats + clip.duration_beats > landing.position_beats
                })
                .cloned()
                .collect();
            name = under.first().map(|clip| clip.name.clone());
            landing.take_in(&under);
            for clip in &under {
                self.state.arrangement.replace_note_clip(
                    &mut self.cmd_tx,
                    landing.track,
                    clip.id,
                    Vec::new(),
                );
            }
        }
        let Landing {
            track,
            position_beats,
            duration_beats,
            notes,
            controllers,
        } = landing;
        let id = ClipId::new();
        let count = notes.len();
        let number = self
            .state
            .arrange_content(track)
            .map_or(0, |content| content.note_clips.len())
            + 1;
        let clip = UiNoteClip {
            muted: false,
            id,
            name: name.unwrap_or_else(|| format!("Take {number}")),
            position_beats,
            duration_beats,
            notes,
            controllers,
            selected_notes: Default::default(),
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: duration_beats,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
        };
        let per_beat = self.state.transport.samples_per_beat();
        let selection = ArrangementSelection::NoteClip {
            track_id: track,
            clip_id: id,
        };
        let arrangement = &mut self.state.arrangement;
        arrangement.add_imported_note_clips(&mut self.cmd_tx, vec![(track, clip)]);
        arrangement.overwrite_under_import(
            &mut self.cmd_tx,
            &[selection],
            &HashSet::new(),
            per_beat,
        );
        arrangement.selected_note_clip = Some((track, id));
        arrangement.selected_clips.clear();
        arrangement.selected_clips.insert(selection);
        self.mark_project_dirty();
        self.state.status_text = format!(
            "Recorded {count} note{} · one undo step",
            if count == 1 { "" } else { "s" }
        );
    }
}

#[cfg(test)]
#[path = "midi_recording_tests.rs"]
mod tests;
