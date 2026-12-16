//! Building the widget and mapping beats and pitches to the canvas.

use super::*;

impl PianoRollWidget {
    #[allow(clippy::too_many_arguments)]
    pub fn from_clip(
        track_id: TrackId,
        clip: &UiNoteClip,
        playhead_beats: f64,
        total_beats: f64,
        track_color: Color,
        grid: GridConfig,
        scroll_y: f32,
        edit_mode: PianoRollEditMode,
    ) -> Self {
        Self {
            track_id,
            clip: Some(PianoRollClipData {
                clip_id: clip.id,
                notes: clip.notes.clone(),
                selected_notes: clip.selected_notes.clone(),
                start_marker_beats: clip.start_marker_beats,
                loop_enabled: clip.loop_enabled,
                loop_start_beats: clip.loop_start_beats,
                loop_end_beats: clip.loop_end_beats,
            }),
            playhead_beats,
            total_beats,
            track_color,
            grid,
            scroll_y,
            edit_mode,
            reserve_arrow_keys: false,
            view: None,
            wheel_zoom: Default::default(),
            pad_labels: Vec::new(),
            scale: None,
            step_cursor: None,
            step_velocity: 100,
        }
    }

    pub fn empty(track_id: TrackId, playhead_beats: f64, track_color: Color) -> Self {
        Self {
            track_id,
            clip: None,
            playhead_beats,
            total_beats: 16.0,
            track_color,
            grid: GridConfig::new(SnapGrid::EIGHTH, true, false, 0),
            scroll_y: default_scroll_y(200.0),
            edit_mode: PianoRollEditMode::default(),
            reserve_arrow_keys: false,
            view: None,
            wheel_zoom: Default::default(),
            pad_labels: Vec::new(),
            scale: None,
            step_cursor: None,
            step_velocity: 100,
        }
    }

    pub(super) fn clip_view(&self) -> ClipEditorView {
        clip_editor_view(self.clip.as_ref(), self.total_beats, self.view)
    }

    pub(super) fn geometry(&self, bounds: &Rectangle) -> TimelineGeometry {
        view_geometry(self.clip_view(), bounds.width)
    }

    pub(super) fn beat_to_x(&self, beat: f64, bounds: &Rectangle) -> f32 {
        self.geometry(bounds).beat_to_x(beat)
    }

    pub(super) fn x_to_beat(&self, x: f32, bounds: &Rectangle) -> f64 {
        self.geometry(bounds).x_to_beat(x)
    }

    pub(super) fn pixels_per_beat(&self, bounds: &Rectangle) -> f32 {
        self.geometry(bounds).pixels_per_beat()
    }

    pub(super) fn effective_grid(&self, bounds: &Rectangle) -> SnapGrid {
        self.grid.effective_grid(self.pixels_per_beat(bounds))
    }

    pub(super) fn snapped_beat(&self, beat: f64, bounds: &Rectangle) -> f64 {
        self.grid.snap_beat(beat, self.pixels_per_beat(bounds))
    }

    /// Snap for note *creation*: the new note starts in the grid cell the
    /// pointer is over. Nearest-line snapping would drop a click in the
    /// right half of a cell into the following one.
    pub(super) fn snapped_beat_floor(&self, beat: f64, bounds: &Rectangle) -> f64 {
        self.grid
            .snap_beat_floor(beat, self.pixels_per_beat(bounds))
    }

    /// The drum name for `pitch` when this roll edits a drum instrument and
    /// the pitch plays one of its drums.
    pub(super) fn pad_label(&self, pitch: u8) -> Option<&str> {
        let index = foniq_core::track::drum_rack_pad_index(pitch)?;
        self.pad_labels
            .get(index)
            .map(String::as_str)
            .filter(|label| !label.is_empty())
    }

    pub(super) fn pitch_to_y(&self, pitch: u8) -> f32 {
        let row = (HIGH_NOTE.saturating_sub(pitch).saturating_sub(1)) as f32;
        row * KEY_HEIGHT + RULER_HEIGHT - self.scroll_y
    }

    pub(super) fn y_to_pitch(&self, y: f32) -> u8 {
        let adjusted = y - RULER_HEIGHT + self.scroll_y;
        let row = (adjusted / KEY_HEIGHT) as u8;
        HIGH_NOTE.saturating_sub(1).saturating_sub(row)
    }

    /// Hit test: find note at position, return (index, near_right_edge).
    pub(super) fn hit_test_note(&self, pos: Point, bounds: &Rectangle) -> Option<(usize, bool)> {
        let clip_data = self.clip.as_ref()?;
        let geometry = self.geometry(bounds);

        // Reverse order: notes are drawn front-to-back, so the last one
        // painted is the one visually on top and must win the hit.
        for (idx, note) in clip_data.notes.iter().enumerate().rev() {
            if !(LOW_NOTE..HIGH_NOTE).contains(&note.pitch) {
                continue;
            }

            let x = self.beat_to_x(note.start_beat, bounds);
            let y = self.pitch_to_y(note.pitch);
            let note_w = geometry.width_for_beats(note.duration_beats).max(4.0);
            let note_h = KEY_HEIGHT - 1.0;

            if pos.x >= x && pos.x <= x + note_w && pos.y >= y + 0.5 && pos.y <= y + 0.5 + note_h {
                let near_right = pos.x >= x + note_w - RESIZE_HANDLE_PX;
                return Some((idx, near_right));
            }
        }
        None
    }

    /// Musical extent of a rubber-band rectangle, clipped to the grid.
    /// `None` when the box misses the note grid entirely.
    pub(super) fn marquee_region(
        &self,
        anchor: Point,
        current: Point,
        bounds: &Rectangle,
    ) -> Option<MarqueeRegion> {
        let x0 = anchor.x.min(current.x).max(KEY_WIDTH);
        let x1 = anchor.x.max(current.x);
        let y0 = anchor.y.min(current.y).max(RULER_HEIGHT);
        let y1 = anchor.y.max(current.y);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }

        // Screen y grows downward while pitch grows upward, so the top
        // edge of the box yields the high pitch.
        let high_pitch = self.y_to_pitch(y0);
        let low_pitch = self.y_to_pitch(y1);

        Some(MarqueeRegion {
            start_beat: self.x_to_beat(x0, bounds).max(0.0),
            end_beat: self.x_to_beat(x1, bounds).max(0.0),
            low_pitch: low_pitch.min(high_pitch),
            high_pitch: low_pitch.max(high_pitch),
        })
    }
}
