//! Methods of [`AppState`]: time, tracks, timelines and audio health.

use super::*;

impl AppState {
    /// Capture the complete canonical project state shared by Undo, Capture,
    /// engine-event commits, and project replay.
    /// Arrange's tempo lane, when it draws anything.
    pub fn tempo_lane(&self) -> Option<&foniq_core::automation::AutomationLane> {
        self.arrange_content(foniq_core::id::TrackId::MASTER)
            .and_then(|content| foniq_core::tempo::tempo_lane(&content.automation))
    }

    /// Copy the project's signatures into the grids, so bar snaps land on
    /// bar lines. The clip editor counts from its clip's own start: in its
    /// scene's signature, else in those the song has from where the Arrange
    /// Clip begins.
    pub fn sync_grid_meter(&mut self) {
        let meter = self.transport.meter;
        self.view.arrange_grid.meter = meter;
        self.view.clip_grid.meter = self
            .launcher_clip_signature()
            .map(foniq_core::meter::MeterMap::uniform)
            .or_else(|| self.arrange_clip_meter())
            .unwrap_or_else(|| foniq_core::meter::MeterMap::uniform(meter.signature_at_bar(0)));
    }

    /// The signatures from where the Arrange note Clip open in the editor
    /// begins.
    fn arrange_clip_meter(&self) -> Option<foniq_core::meter::MeterMap> {
        if self.view.workspace == Workspace::Perform {
            return None;
        }
        let (track_id, clip_id) = self.arrangement.selected_note_clip?;
        let clip = self
            .arrange_content(track_id)?
            .note_clips
            .iter()
            .find(|clip| clip.id == clip_id)?;
        Some(self.transport.meter.counted_from(clip.position_beats))
    }

    /// The signature of the scene whose row holds the Clip open in the
    /// Clips view, when that scene sets one: its bars are counted in it.
    pub fn launcher_clip_signature(&self) -> Option<foniq_core::meter::TimeSignature> {
        if self.view.workspace != Workspace::Perform {
            return None;
        }
        let clip = self
            .perform
            .clips
            .by_id(self.perform.clip_editor.selected?)?;
        self.perform.clips.scene(clip.row)?.signature
    }

    pub fn project_snapshot(&self) -> ProjectSnapshot {
        ProjectSnapshot {
            project_tracks: Arc::clone(&self.project_tracks),
            arrange_timeline: Arc::clone(&self.arrangement.timeline),
            sections: Arc::clone(&self.perform.sections),
            launcher_clips: Arc::clone(&self.perform.clips),
            bpm: self.transport.bpm,
            meter: self.transport.meter,
            project_swing: self.perform.project_swing(),
            loop_enabled: self.transport.loop_enabled,
            loop_start_beats: self.transport.loop_start_beats,
            loop_end_beats: self.transport.loop_end_beats,
        }
    }

    pub fn apply_audio_stream_event(
        &mut self,
        event: foniq_audio_io::audio_stream::AudioStreamEvent,
    ) {
        use foniq_audio_io::audio_stream::AudioStreamEvent;

        match event {
            AudioStreamEvent::Running => {
                self.audio_stream_health = AudioStreamHealth::Running;
            }
            AudioStreamEvent::Error(cause) => {
                self.status_text = format!("Audio stream error: {cause}");
                self.audio_stream_health = AudioStreamHealth::Error(cause);
                self.audio_cpu_load_percent = 0.0;
            }
            AudioStreamEvent::Rebuilding => {
                self.status_text = "Rebuilding audio stream…".into();
                self.audio_stream_health = AudioStreamHealth::Rebuilding;
            }
            AudioStreamEvent::Recovered => {
                self.status_text = "Audio stream recovered".into();
                self.audio_stream_health = AudioStreamHealth::Running;
            }
            AudioStreamEvent::ConfigurationRejected(cause) => {
                self.status_text = format!(
                    "Audio configuration rejected — previous output remains active: {cause}"
                );
                self.audio_stream_health = AudioStreamHealth::Running;
            }
        }
    }

    /// Takes the stream's dropout count, saying so when it has grown.
    pub fn observe_audio_dropouts(&mut self, count: u32, now: std::time::Instant) {
        if count > self.audio_dropouts {
            self.audio_dropout_at = Some(now);
            self.status_text = format!(
                "Audio dropout ({count} so far) · a larger buffer in Settings gives more room"
            );
        }
        self.audio_dropouts = count;
    }

    /// Whether the load indicator still shows a recent dropout at `now`.
    pub fn audio_dropped_out(&self, now: std::time::Instant) -> bool {
        self.audio_dropout_at.is_some_and(|at| {
            now.saturating_duration_since(at) < crate::widgets::level_meter::CLIP_HOLD
        })
    }

    pub fn update_audio_cpu_load(&mut self, measured_percent: Option<f32>) {
        let running = matches!(self.audio_stream_health, AudioStreamHealth::Running);
        match measured_percent.filter(|_| running) {
            Some(measured) => {
                if let Some(shown) = self.cpu_load.take(measured, std::time::Instant::now()) {
                    self.audio_cpu_load_percent = shown;
                }
            }
            // Without a stream there is nothing to average.
            None => {
                self.cpu_load = Default::default();
                self.audio_cpu_load_percent = 0.0;
            }
        }
    }

    pub fn position_seconds(&self) -> f64 {
        self.transport.position_samples as f64 / self.transport.sample_rate as f64
    }

    pub fn duration_seconds(&self) -> f64 {
        let samples = self.total_duration_samples();
        if samples > 0 {
            samples as f64 / self.transport.sample_rate as f64
        } else {
            0.0
        }
    }

    pub fn format_time(seconds: f64) -> String {
        let mins = (seconds / 60.0) as u32;
        let secs = seconds % 60.0;
        format!("{mins:02}:{secs:05.2}")
    }

    /// Where the song's last clip ends, in beats; zero for an empty song.
    pub fn song_beats(&self) -> f64 {
        if self.transport.bpm > 0.0 {
            self.duration_seconds() * self.transport.bpm / 60.0
        } else {
            0.0
        }
    }

    /// How long the song lasts as heard, under the tempo lane when there is
    /// one.
    pub fn song_seconds(&self) -> f64 {
        match self.tempo_lane() {
            Some(lane) => foniq_core::tempo::seconds_at(
                std::slice::from_ref(lane),
                self.song_beats(),
                self.transport.bpm,
            ),
            None => self.duration_seconds(),
        }
    }

    /// Total duration in beats across all tracks, with generous padding.
    pub fn total_beats(&self) -> f64 {
        let content_beats = self.song_beats();
        if content_beats > 0.0 {
            // Pad by 32 beats or 25% of content, whichever is larger
            let padding = (content_beats * 0.25).max(32.0);
            (content_beats + padding).max(64.0)
        } else {
            // Minimum 64 beats for empty projects
            64.0
        }
    }

    pub fn find_track(&self, id: TrackId) -> Option<&ProjectTrack> {
        self.project_tracks.find(id)
    }

    /// Whether any channel, bus or the master still holds this effect.
    pub fn has_effect(&self, id: foniq_core::id::EffectId) -> bool {
        let project = &self.project_tracks;
        project
            .tracks
            .iter()
            .chain(&project.buses)
            .chain(std::iter::once(&project.master))
            .any(|track| track.effects.iter().any(|effect| effect.id == id))
    }

    pub fn find_track_mut(&mut self, id: TrackId) -> Option<&mut ProjectTrack> {
        Arc::make_mut(&mut self.project_tracks).find_mut(id)
    }

    pub fn arrange_content(&self, id: TrackId) -> Option<&TrackTimelineContent> {
        self.arrangement.timeline.get(id)
    }

    pub fn arrange_content_mut(&mut self, id: TrackId) -> &mut TrackTimelineContent {
        Arc::make_mut(&mut self.arrangement.timeline).ensure(id)
    }

    /// The Timeline Editor currently visible to the producer.
    ///
    /// Workspace identity is resolved here at the application boundary; the
    /// editor and its widgets only receive the resolved target.
    pub fn active_timeline_editor(&self) -> &TimelineEditorState {
        if self.view.workspace == Workspace::Perform {
            self.perform.timeline_editor()
        } else {
            &self.arrangement.editor
        }
    }

    pub fn active_timeline_editor_mut(&mut self) -> &mut TimelineEditorState {
        if self.view.workspace == Workspace::Perform {
            self.perform.timeline_editor_mut()
        } else {
            &mut self.arrangement.editor
        }
    }

    pub fn active_timeline_content(&self, id: TrackId) -> Option<&TrackTimelineContent> {
        self.active_timeline_editor().timeline.get(id)
    }

    /// Total duration in samples across all tracks (max clip end position).
    pub fn total_duration_samples(&self) -> u64 {
        let audio_max = self
            .arrangement
            .timeline
            .by_track
            .values()
            .flat_map(|content| content.clips.iter())
            .map(|c| c.position.saturating_add(c.duration))
            .max()
            .unwrap_or(0);

        // Include note clips: convert beat positions to samples
        let spb = if self.transport.bpm > 0.0 {
            self.transport.sample_rate as f64 * 60.0 / self.transport.bpm
        } else {
            0.0
        };
        let note_max = if spb > 0.0 {
            self.arrangement
                .timeline
                .by_track
                .values()
                .flat_map(|content| content.note_clips.iter())
                .map(|c| ((c.position_beats + c.duration_beats) * spb) as u64)
                .max()
                .unwrap_or(0)
        } else {
            0
        };

        audio_max.max(note_max)
    }
}
