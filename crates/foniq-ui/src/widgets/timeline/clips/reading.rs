//! Reading the canvas: where clips, handles and fades lie.

use super::*;

impl TrackClipCanvas {
    #[allow(clippy::too_many_arguments)]
    pub fn from_track(
        track: &ProjectTrack,
        content: &TrackTimelineContent,
        playhead_beats: f64,
        zoom_level: f32,
        grid: GridConfig,
        scroll_offset_beats: f64,
        viewport_width: f32,
        total_beats: f64,
        sample_rate: u32,
        selected: bool,
        track_color: Color,
        bpm: f64,
        track_id: TrackId,
        track_ids: Vec<TrackId>,
        selected_clips: HashSet<ClipId>,
        loop_enabled: bool,
        loop_start_beats: f64,
        loop_end_beats: f64,
        time_selection_active: bool,
        selection_start_beats: f64,
        selection_end_beats: f64,
        time_selection_track: Option<TrackId>,
        sample_drop_active: bool,
    ) -> Self {
        let timing = lane_timing::start();
        let geometry = TimelineGeometry::from_zoom(zoom_level, scroll_offset_beats);
        let visible_beats = geometry.visible_beats(viewport_width.max(1.0));
        let prefetch = visible_beats * 0.25;
        let visible_start = (scroll_offset_beats - prefetch).max(0.0);
        let visible_end = scroll_offset_beats + visible_beats + prefetch;
        let samples_per_beat = if bpm > 0.0 {
            sample_rate as f64 * 60.0 / bpm
        } else {
            1.0
        };
        let clips: Vec<_> = content
            .clips
            .iter()
            .filter(|clip| {
                let start = clip.position as f64 / samples_per_beat;
                let end = start + clip.duration as f64 / samples_per_beat;
                start < visible_end && end > visible_start
            })
            .map(|c| TimelineClip {
                muted: c.muted,
                clip_id: c.id,
                position: c.position,
                duration: c.duration,
                name: c.name.clone(),
                peaks: compute_clip_peaks(c),
                peak_span_frames: None,
                loop_enabled: c.loop_enabled,
                loop_start: c.loop_start,
                loop_end: c.loop_end,
                gain_db: c.gain_db.db(),
                gain_envelope: c.gain_envelope.clone(),
                fade_in_frames: c.fades.fade_in_frames(),
                fade_out_frames: c.fades.fade_out_frames(),
                fade_in_curve: c.fades.fade_in_curve(),
                fade_out_curve: c.fades.fade_out_curve(),
                crossfade_in_from: c.fades.crossfade_in_from(),
                crossfade_out_to: c.fades.crossfade_out_to(),
                warp_stale: c.warped
                    && c.warped_to_bpm
                        .map(|b| (b - bpm).abs() > 0.01)
                        .unwrap_or(false),
                color: c.color_index.map(crate::theme::clip_color),
                stretch: c.shown_stretch(),
            })
            .collect();
        let clips_by_id: HashMap<_, _> = clips.iter().map(|clip| (clip.clip_id, clip)).collect();
        let crossfades = clips
            .iter()
            .filter_map(|outgoing| {
                let incoming_id = outgoing.crossfade_out_to?;
                let incoming = clips_by_id.get(&incoming_id)?;
                if incoming.crossfade_in_from != Some(outgoing.clip_id) {
                    return None;
                }
                let overlap_start = incoming.position.max(outgoing.position);
                let overlap_end = incoming
                    .position
                    .saturating_add(incoming.duration)
                    .min(outgoing.position.saturating_add(outgoing.duration));
                let overlap = overlap_end.saturating_sub(overlap_start);
                (overlap > 0
                    && outgoing.fade_out_frames == overlap
                    && incoming.fade_in_frames == overlap
                    && outgoing.fade_out_curve == incoming.fade_in_curve)
                    .then_some(TimelineCrossfade {
                        outgoing_id: outgoing.clip_id,
                        incoming_id,
                        overlap_start,
                        overlap_end,
                        curve: outgoing.fade_out_curve,
                    })
            })
            .collect();
        let note_clips = content
            .note_clips
            .iter()
            .filter(|clip| {
                clip.position_beats < visible_end
                    && clip.position_beats + clip.duration_beats > visible_start
            })
            .map(|c| TimelineNoteClip {
                muted: c.muted,
                clip_id: c.id,
                color: c.color_index.map(crate::theme::clip_color),
                position_beats: c.position_beats,
                duration_beats: c.duration_beats,
                name: c.name.clone(),
                notes: note_clip_summary(c, geometry.pixels_per_beat()),
                start_marker_beats: c.start_marker_beats,
                loop_enabled: c.loop_enabled,
                loop_start_beats: c.loop_start_beats,
                loop_end_beats: c.loop_end_beats,
            })
            .collect();
        let lane = Self {
            track_id,
            track_ids,
            row_spans: Vec::new(),
            marquee: None,
            selected_clips,
            clips,
            crossfades,
            note_clips,
            recording_preview: None,
            audio_recording_preview: None,
            playhead_beats,
            zoom_level,
            grid,
            scroll_offset_beats,
            total_beats,
            sample_rate,
            bpm,
            meter: Default::default(),
            selected,
            track_color,
            muted: track.mute,
            is_instrument: track.kind.is_midi(),
            loop_enabled,
            loop_start_beats,
            loop_end_beats,
            time_selection_active,
            selection_start_beats,
            selection_end_beats,
            time_selection_track,
            sample_drop_active,
            sample_drop_refusal: None,
            snap_targets: Arc::default(),
            clip_drag: None,
            drop_zone: None,
            drop_ghost: None,
            wheel_zoom: Default::default(),
            copy_gestures: Default::default(),
        };
        lane_timing::finish(timing, lane_timing::Phase::Build);
        lane
    }

    /// Opt this lane into box selection by handing it the column layout
    /// and the live rubber-band. Surfaces that lay their lanes out in one
    /// vertical column (Arrange, Section construction) can both use it.
    pub fn with_marquee(
        mut self,
        row_spans: Vec<TrackRowSpan>,
        marquee: Option<ArrangementMarqueeRect>,
    ) -> Self {
        self.row_spans = row_spans;
        self.marquee = marquee;
        self
    }

    pub fn with_snap_targets(mut self, snap_targets: Arc<SnapTargets>) -> Self {
        self.snap_targets = snap_targets;
        self
    }

    pub fn with_drop_refusal(mut self, refusal: Option<String>) -> Self {
        self.sample_drop_refusal = refusal;
        self
    }

    pub fn with_drop_zone(mut self, zone: Option<crate::domains::drop_zone::DropZone>) -> Self {
        self.drop_zone = zone;
        self
    }

    /// Shows the Clip a Browser drag would land here, in place of the
    /// lane's drop zone.
    pub fn with_drop_ghost(mut self, ghost: Option<super::LaneGhost>) -> Self {
        self.drop_ghost = ghost;
        self
    }

    pub fn with_clip_drag(mut self, clip_drag: Option<ClipDragPreview>) -> Self {
        self.clip_drag = clip_drag;
        self
    }

    pub fn with_recording_preview(mut self, preview: TimelineNoteClip) -> Self {
        self.recording_preview = Some(preview);
        self
    }

    /// Draws the MIDI take being recorded as the Clip it would make.
    pub fn with_note_take_preview(self, clip: &crate::state::UiNoteClip) -> Self {
        let notes = note_clip_summary(clip, self.pixels_per_beat());
        let preview = TimelineNoteClip {
            muted: clip.muted,
            clip_id: clip.id,
            color: None,
            position_beats: clip.position_beats,
            duration_beats: clip.duration_beats,
            name: clip.name.clone(),
            notes,
            start_marker_beats: 0.0,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: clip.duration_beats,
        };
        self.with_recording_preview(preview)
    }

    pub fn with_audio_recording_preview(mut self, preview: TimelineClip) -> Self {
        self.audio_recording_preview = Some(preview);
        self
    }

    pub(in crate::widgets::timeline) fn geometry(&self) -> TimelineGeometry {
        TimelineGeometry::from_zoom(self.zoom_level, self.scroll_offset_beats)
    }

    pub(in crate::widgets::timeline) fn pixels_per_beat(&self) -> f32 {
        self.geometry().pixels_per_beat()
    }

    pub(in crate::widgets::timeline) fn beat_to_x(&self, beat: f64) -> f32 {
        self.geometry().beat_to_x(beat)
    }

    pub(in crate::widgets::timeline) fn x_to_beat(&self, x: f32) -> f64 {
        self.geometry().x_to_beat(x)
    }

    pub(in crate::widgets::timeline) fn snapped_beat(&self, beat: f64) -> f64 {
        self.grid.snap_beat(beat, self.pixels_per_beat())
    }

    pub(in crate::widgets::timeline) fn snap_context(&self, free: bool) -> SnapContext {
        self.grid.snap_context(self.pixels_per_beat(), free)
    }

    /// Offset of this lane's row from the top of the column, converting
    /// between lane-local and column coordinates.
    pub(in crate::widgets::timeline) fn row_top(&self) -> f32 {
        self.row_spans
            .iter()
            .find(|row| row.track_id == self.track_id)
            .map(|row| row.top)
            .unwrap_or(0.0)
    }

    /// Index of the lane sitting at a column-space y.
    pub(in crate::widgets::timeline) fn resolve_lane_at(&self, column_y: f32) -> Option<usize> {
        self.row_spans
            .iter()
            .position(|row| column_y >= row.top && column_y < row.bottom())
    }
}
