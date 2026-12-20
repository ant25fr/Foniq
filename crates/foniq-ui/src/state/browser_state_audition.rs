//! Browser state: waveforms, auditions, previews, drags and dock widths.

use super::*;

impl BrowserState {
    pub fn begin_waveform_load(&mut self, source: &MediaSourceRef) {
        if self.selected_source.as_ref() == Some(source) {
            self.waveform_loading = true;
        }
    }

    /// Mint a fresh audition request token; any older in-flight decode
    /// or WARP preparation becomes stale.
    pub fn begin_audition_load(&mut self, source: &MediaSourceRef) -> u64 {
        // Whatever way a sample other than the shown one is reached (a click,
        // an arrow key, the sample map), it starts at its beginning.
        if self.waveform_source.as_ref() != Some(source) {
            self.audition_start_at = None;
            self.audition_continues = false;
            self.audition_position_frames = 0;
        }
        self.begin_waveform_load(source);
        self.audition_head = AuditionHead::None;
        if self.selected_source.as_ref() == Some(source) {
            self.audition_loading = true;
        }
        self.audition_generation = self.audition_generation.wrapping_add(1);
        self.audition_generation
    }

    /// Start preparing an alternate treatment for an already decoded source.
    /// Unlike [`Self::begin_audition_load`], this does not mark the selected
    /// waveform as loading again.
    pub fn begin_audition_preparation(&mut self, source: &MediaSourceRef) -> u64 {
        if self.selected_source.as_ref() == Some(source) {
            self.audition_loading = true;
        }
        self.audition_generation = self.audition_generation.wrapping_add(1);
        self.audition_generation
    }

    pub fn audition_request_is_current(&self, generation: u64) -> bool {
        self.audition_generation == generation
    }

    /// Invalidate only background decode/WARP preparation. Unlike an explicit
    /// Stop this deliberately leaves the currently audible voice alone.
    pub fn cancel_audition_preparation(&mut self) {
        self.audition_generation = self.audition_generation.wrapping_add(1);
        self.audition_loading = false;
    }

    /// Explicit user cancellation: clears audition state and
    /// invalidates every in-flight audition request token.
    pub fn cancel_audition_requests(&mut self) {
        self.audition_generation = self.audition_generation.wrapping_add(1);
        self.stop_audition_state();
    }

    pub fn install_audition(
        &mut self,
        generation: u64,
        source: MediaSourceRef,
        analysed: crate::message::AnalysedBrowserAudio,
    ) -> bool {
        if !self.audition_request_is_current(generation) {
            return false;
        }
        if !self.install_waveform(source, analysed) {
            return false;
        }
        self.audition_loading = false;
        true
    }

    pub fn stop_audition_state(&mut self) {
        self.audition_head = AuditionHead::None;
        self.audition_loading = false;
        self.audition_playing = false;
        self.audition_queued = false;
        self.audition_position_frames = 0;
        self.audition_playback_mode = None;
    }

    pub fn toggle_audition_enabled(&mut self) -> bool {
        self.audition_enabled = !self.audition_enabled;
        self.audition_enabled
    }

    pub fn set_audition_gain(&mut self, gain: f32) {
        self.audition_gain = gain.clamp(0.0, 2.0);
    }

    pub fn mark_audition_requested(&mut self, queued: bool, mode: AuditionMode) {
        self.audition_loading = false;
        self.audition_queued = queued;
        self.audition_playing = !queued;
        self.audition_position_frames = 0;
        self.audition_playback_mode = Some(mode);
    }

    pub fn audition_playhead_fraction(&self) -> Option<f32> {
        let frames = self.audition_audio.current()?.num_frames();
        (self.audition_playing && frames > 0)
            .then(|| (self.audition_position_frames as f64 / frames as f64).clamp(0.0, 1.0) as f32)
    }

    /// The footer waveform's playhead: the playing audition's position, or
    /// the position dragged while stopped, relative to the shown audio.
    pub fn preview_playhead_fraction(&self) -> Option<f32> {
        if let Some(fraction) = self.audition_playhead_fraction() {
            return Some(fraction);
        }
        let audio = self.waveform_audio.as_ref()?;
        let frames = audio.num_frames();
        (frames > 0 && self.audition_position_frames > 0)
            .then(|| (self.audition_position_frames as f64 / frames as f64).clamp(0.0, 1.0) as f32)
    }

    pub fn audition_status(&self) -> AuditionStatus {
        if self.audition_loading
            && self.audition_playing
            && self.audition_playback_mode == Some(AuditionMode::Raw)
        {
            AuditionStatus::Warping
        } else if self.audition_loading {
            AuditionStatus::Preparing
        } else if self.audition_queued {
            AuditionStatus::Queued
        } else if self.audition_playing {
            match self.audition_playback_mode {
                Some(AuditionMode::Raw) if self.audition_mode == AuditionMode::Warp => {
                    AuditionStatus::Warping
                }
                mode => AuditionStatus::Playing(mode),
            }
        } else if self.waveform_error.is_some() {
            AuditionStatus::Unavailable
        } else if self.waveform_audio.is_some() || self.midi_preview.is_some() {
            AuditionStatus::Ready(self.audition_mode)
        } else {
            AuditionStatus::Select
        }
    }

    /// Whether the selection is a local MIDI file, shown as notes rather
    /// than a waveform.
    pub fn selected_is_midi(&self) -> bool {
        self.selected_source.as_ref().is_some_and(|source| {
            crate::domains::browser::DragMedia::of(source)
                == crate::domains::browser::DragMedia::Midi
        })
    }

    /// The track that plays the shown MIDI file, given the MIDI target a new
    /// audition would play on.
    pub fn midi_audition_player(&self, target: Option<TrackId>) -> Option<TrackId> {
        match &self.midi_audition {
            Some(started)
                if (self.audition_playing || self.audition_queued) && self.shows_started_midi() =>
            {
                started.target
            }
            _ => target,
        }
    }

    /// Whether the MIDI file last handed to the Audition Bus is the one shown.
    pub(super) fn shows_started_midi(&self) -> bool {
        self.audition_pattern.current().is_some()
            && self.midi_preview.as_ref().is_some_and(|preview| {
                self.midi_audition
                    .as_ref()
                    .is_some_and(|started| started.source == preview.source)
            })
    }

    /// Where the playhead sits in the MIDI strip, at `samples_per_beat`.
    pub fn midi_audition_playhead(&self, samples_per_beat: f64) -> Option<f32> {
        let pattern = self.audition_pattern.current()?;
        if !self.audition_playing || !self.shows_started_midi() {
            return None;
        }
        crate::domains::midi_audition::playhead_fraction(
            pattern,
            self.audition_position_frames,
            samples_per_beat,
            self.audition_playback_mode
                .is_some_and(crate::state::AuditionMode::loops),
        )
    }

    /// Shows `preview` if its file is still the selected one.
    pub fn install_midi_preview(
        &mut self,
        preview: crate::domains::midi_audition::MidiPreview,
    ) -> bool {
        if self.selected_source.as_ref() != Some(&preview.source) {
            return false;
        }

        self.waveform_loading = false;
        self.waveform_error = None;
        self.midi_preview = Some(preview);
        true
    }

    pub fn midi_preview_for(
        &self,
        source: &MediaSourceRef,
    ) -> Option<&crate::domains::midi_audition::MidiPreview> {
        self.midi_preview
            .as_ref()
            .filter(|preview| &preview.source == source)
    }

    /// The shown sound's loop fit, read at the octave of `project_bpm`
    /// (see [`crate::warp::LoopGridFit::nearest_reading`]).
    pub fn loop_fit_at(&self, project_bpm: f64) -> Option<crate::warp::LoopGridFit> {
        let fit = self.waveform_loop_fit?;
        let name = self
            .waveform_source
            .as_ref()
            .map(MediaSourceRef::display_name)
            .unwrap_or_default();
        Some(fit.nearest_reading(&name, project_bpm))
    }

    pub fn import_input_for_source(
        &self,
        source: &MediaSourceRef,
        project_bpm: f64,
    ) -> AuditionImportInput {
        AuditionImportInput {
            mode: self.audition_mode,
            source_bpm: if self.waveform_source.as_ref() == Some(source) {
                self.loop_fit_at(project_bpm).map(|fit| fit.source_bpm)
            } else {
                None
            },
        }
    }

    pub fn audition_playback_plan(
        &self,
        source: &MediaSourceRef,
        project_bpm: f64,
    ) -> BrowserAuditionPlan {
        match self.audition_mode {
            AuditionMode::Raw => BrowserAuditionPlan::Raw,
            AuditionMode::Warp if self.waveform_source.as_ref() == Some(source) => self
                .loop_fit_at(project_bpm)
                .map(|fit| BrowserAuditionPlan::Warp {
                    source_bpm: fit.source_bpm,
                })
                .unwrap_or(BrowserAuditionPlan::Raw),
            AuditionMode::Warp => BrowserAuditionPlan::Raw,
        }
    }

    pub fn waveform_for_source(&self, source: &MediaSourceRef) -> Option<Arc<DecodedAudio>> {
        if self.waveform_source.as_ref() != Some(source) {
            return None;
        }
        self.waveform_audio.clone()
    }

    pub fn begin_pending_drag(
        &mut self,
        sources: Vec<MediaSourceRef>,
        label: String,
        origin_x: f32,
        origin_y: f32,
    ) {
        self.cancel_media_drag();
        self.new_track_group = None;
        let mut sources = sources;
        let Some(source) = sources.first().cloned() else {
            return;
        };
        let extra = sources.split_off(1);
        // A multi-row drag is labelled with its count: "kick.wav +2".
        let label = if extra.is_empty() {
            label
        } else {
            format!("{label} +{}", extra.len())
        };
        self.pending_drag = Some(PendingMediaDrag {
            source,
            extra,
            label,
            origin_x,
            origin_y,
        });
    }

    /// Start a pending drag of a device row (instrument, effect, plug-in);
    /// it becomes a tag drag once the pointer moves far enough.
    pub fn begin_pending_taggable_drag(
        &mut self,
        item: BrowserTaggable,
        label: String,
        origin_x: f32,
        origin_y: f32,
    ) {
        self.cancel_media_drag();
        self.pending_taggable = Some(PendingTaggableDrag {
            item,
            label,
            origin_x,
            origin_y,
        });
    }

    /// Past the drag threshold, the pending device drag becomes active.
    pub fn move_pending_taggable_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(pending) = self.pending_taggable.as_ref() else {
            return false;
        };
        let dx = x - pending.origin_x;
        let dy = y - pending.origin_y;
        if dx * dx + dy * dy <= MEDIA_DRAG_THRESHOLD_PX * MEDIA_DRAG_THRESHOLD_PX {
            return false;
        }
        let Some(pending) = self.pending_taggable.take() else {
            return false;
        };
        self.tag_drag = Some(pending.item);
        self.drag_label = Some(pending.label);
        self.drag_target = None;
        true
    }

    /// Whether any drag is in flight, media or device.
    pub fn drag_in_flight(&self) -> bool {
        self.drag_source.is_some() || self.tag_drag.is_some()
    }

    /// Every source the active drag carries, primary first; empty when no
    /// drag is active. Takes the drag's sources but leaves the rest of the
    /// drag state for `cancel_media_drag`.
    pub fn take_drag_sources(&mut self) -> Vec<MediaSourceRef> {
        let mut sources = Vec::new();
        if let Some(source) = self.drag_source.take() {
            sources.push(source);
        }
        sources.append(&mut self.drag_extra);
        sources
    }

    /// A catalog entry's duration in samples at `sample_rate`, when known;
    /// used to place a multi-row drop's clips one after another.
    pub fn entry_duration_samples(&self, source: &MediaSourceRef, sample_rate: u32) -> u64 {
        let seconds = self
            .entry_for_source(source)
            .and_then(|entry| entry.duration_seconds)
            .unwrap_or(0.0);
        if sample_rate == 0 || !(seconds.is_finite() && seconds > 0.0) {
            return 0;
        }
        (seconds * sample_rate as f64) as u64
    }

    pub fn move_pending_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(pending) = self.pending_drag.as_ref() else {
            return false;
        };
        let dx = x - pending.origin_x;
        let dy = y - pending.origin_y;
        if dx * dx + dy * dy <= MEDIA_DRAG_THRESHOLD_PX * MEDIA_DRAG_THRESHOLD_PX {
            return false;
        }
        let Some(pending) = self.pending_drag.take() else {
            return false;
        };
        self.drag_source = Some(pending.source);
        self.drag_extra = pending.extra;
        self.drag_label = Some(pending.label);
        self.drag_target = None;
        true
    }

    pub fn cancel_pending_drag(&mut self) {
        self.pending_drag = None;
        self.pending_taggable = None;
    }

    pub fn cancel_media_drag(&mut self) {
        self.pending_drag = None;
        self.pending_taggable = None;
        self.tag_drag = None;
        self.rack_hover = None;
        self.drag_source = None;
        self.drag_extra.clear();
        self.drag_label = None;
        self.drag_target = None;
        self.desktop_drop = None;
        self.ghost_cache = None;
    }

    /// The drag's name, how it imports and its musical length, as the lane
    /// it hovers previews it.
    pub fn drag_detail(&self, project_bpm: f64) -> Option<String> {
        let label = self.drag_label.as_ref()?;
        // A device has no import mode or length.
        if self.tag_drag.is_some() {
            return Some(label.clone());
        }
        if self.drag_media() == Some(crate::domains::browser::DragMedia::Midi) {
            return Some(format!("{label} · MIDI"));
        }
        let mode = match self.audition_mode {
            AuditionMode::Raw => "RAW",
            AuditionMode::Warp => "WARP",
        };
        Some(match self.drag_preview_beats(project_bpm) {
            Some(beats) => format!("{label} · {mode} · {beats:.2} beats"),
            None => format!("{label} · {mode}"),
        })
    }

    pub fn drag_preview_beats(&self, project_bpm: f64) -> Option<f64> {
        let source = self.drag_source.as_ref()?;
        if self.waveform_source.as_ref()? != source {
            return None;
        }
        let audio = self.waveform_audio.as_ref()?;
        if audio.sample_rate == 0 || audio.num_frames() == 0 {
            return None;
        }
        let seconds = audio.num_frames() as f64 / audio.sample_rate as f64;
        self.audition_mode
            .imported_beats(seconds, self.waveform_loop_fit, project_bpm)
    }

    /// Decoded preview for a local file decoded recently, if still cached.
    pub fn cached_preview(
        &self,
        path: &std::path::Path,
    ) -> Option<crate::message::AnalysedBrowserAudio> {
        self.preview_cache
            .get(path)
            .map(|cached| (**cached).clone())
    }

    /// Keeps a decoded preview for its file, evicting the oldest entries
    /// past the entry-count or total-frames budget.
    pub fn remember_preview(
        &mut self,
        path: PathBuf,
        analysed: crate::message::AnalysedBrowserAudio,
    ) {
        const MAX_ENTRIES: usize = 6;
        const MAX_FRAMES: u64 = 30_000_000;
        self.preview_cache_order.retain(|entry| *entry != path);
        self.preview_cache_order.push_back(path.clone());
        self.preview_cache.insert(path, Arc::new(analysed));
        let mut total: u64 = self
            .preview_cache
            .values()
            .map(|cached| cached.audio.num_frames() as u64)
            .sum();
        while (self.preview_cache.len() > MAX_ENTRIES || total > MAX_FRAMES)
            && self.preview_cache_order.len() > 1
        {
            let Some(oldest) = self.preview_cache_order.pop_front() else {
                break;
            };
            if let Some(removed) = self.preview_cache.remove(&oldest) {
                total = total.saturating_sub(removed.audio.num_frames() as u64);
            }
        }
    }

    pub fn install_waveform(
        &mut self,
        source: MediaSourceRef,
        analysed: crate::message::AnalysedBrowserAudio,
    ) -> bool {
        if self.selected_source.as_ref() != Some(&source) {
            return false;
        }
        if let MediaSourceRef::LocalFile { path } = &source {
            self.remember_preview(path.clone(), analysed.clone());
        }
        let channels = analysed.audio.num_channels();
        let sample_rate = analysed.audio.sample_rate;
        let duration_seconds = if sample_rate > 0 {
            Some(analysed.audio.num_frames() as f64 / sample_rate as f64)
        } else {
            None
        };
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.source == source) {
            entry.duration_seconds = duration_seconds;
            entry.channels = Some(channels);
            entry.sample_rate = Some(sample_rate);
        }
        self.waveform_source = Some(source);
        self.waveform_audio = Some(analysed.audio);
        self.waveform_loop_fit = analysed.loop_fit;
        self.waveform_loading = false;
        self.waveform_error = None;
        true
    }

    /// Stores the preview's asynchronously analysed loop fit.
    pub fn set_waveform_loop_fit(&mut self, fit: Option<crate::warp::LoopGridFit>) {
        self.waveform_loop_fit = fit;
    }

    /// Keeps a cached preview's loop fit in step with the shown waveform.
    pub fn update_cached_preview_fit(
        &mut self,
        path: &std::path::Path,
        fit: Option<crate::warp::LoopGridFit>,
    ) {
        if let Some(cached) = self.preview_cache.get_mut(path) {
            Arc::make_mut(cached).loop_fit = fit;
        }
    }

    pub fn fail_waveform_load(&mut self, source: &MediaSourceRef, error: String) {
        if self.selected_source.as_ref() == Some(source) {
            self.waveform_loading = false;
            self.waveform_error = Some(error);
        }
    }

    pub(super) fn clear_waveform(&mut self) {
        self.midi_preview = None;
        self.waveform_source = None;
        self.waveform_audio = None;
        self.waveform_loop_fit = None;
        self.waveform_loading = false;
        self.waveform_error = None;
    }

    pub fn set_dock_width(&mut self, width: f32) {
        self.dock_width = width.clamp(BROWSER_DOCK_MIN_WIDTH, BROWSER_DOCK_MAX_WIDTH);
    }

    /// Width a live splitter drag should store: unlike a preference
    /// restored from settings, a drag also respects the window cap
    /// applied by [`Self::effective_dock_width`], so the handle keeps
    /// tracking the cursor instead of freezing at the yield point.
    pub fn dock_drag_width(&self, cursor_x: f32, window_width: f32) -> f32 {
        crate::shell_layout::browser_width_at(cursor_x)
            .min(window_width - ARRANGE_MIN_WIDTH_WITH_BROWSER)
    }

    /// Whether keyboard shortcuts act on the Browser: it is open and the
    /// producer last worked in it.
    pub fn has_keyboard_focus(&self) -> bool {
        self.open && self.keyboard_focus
    }

    pub fn effective_dock_width(&self, window_width: f32) -> f32 {
        let available = (window_width - ARRANGE_MIN_WIDTH_WITH_BROWSER)
            .clamp(BROWSER_DOCK_MIN_WIDTH, BROWSER_DOCK_MAX_WIDTH);
        self.dock_width.min(available).max(BROWSER_DOCK_MIN_WIDTH)
    }

    pub fn places_pane_width(&self, window_width: f32) -> f32 {
        (self.effective_dock_width(window_width) * 0.36)
            .clamp(BROWSER_PLACES_MIN_WIDTH, BROWSER_PLACES_MAX_WIDTH)
    }

    /// The single Results table keeps Name and Status visible throughout the
    /// resize range, then promotes BPM and Length into dedicated columns once
    /// the Results pane has enough room to keep every column readable.
    pub fn results_use_wide_columns(&self, window_width: f32) -> bool {
        let results_width =
            self.effective_dock_width(window_width) - self.places_pane_width(window_width);
        results_width >= 400.0
    }
}
