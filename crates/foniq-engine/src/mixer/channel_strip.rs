//! EngineTrack channel-strip state, source rendering, and effects.

use super::*;
use crate::playback_source::ArrangementPlaybackSource;
use foniq_core::constants::{DEFAULT_TRACK_GAIN, DEFAULT_TRACK_PAN};

#[cfg(test)]
thread_local! { static SEND_SCAN_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

impl EngineTrack {
    pub fn new(id: TrackId) -> Self {
        Self::with_playback_source(id, ArrangementPlaybackSource::prepare_empty())
    }

    /// Wrap already-resident timeline content in a project-owned channel strip.
    pub fn with_playback_source(id: TrackId, playback_source: PreparedPlaybackSource) -> Self {
        Self {
            id,
            playback_source: Box::new(playback_source),
            launcher_source: Box::default(),
            empty_launcher_source: Box::default(),
            active_clip: None,
            queued_clip: None,
            gain: DEFAULT_TRACK_GAIN,
            pan: DEFAULT_TRACK_PAN,
            mute: false,
            automation_mute: None,
            automation_overrides: AutomationOverrides::default(),
            mute_ramp: GainRamp::default(),
            gain_glide: Default::default(),
            pan_glide: Default::default(),
            send_glides: Vec::with_capacity(super::CHANNEL_CAPACITY),
            launch_declick: GainRamp::default(),
            pickup_launch_notes: false,
            written_controllers: foniq_core::midi_expression::MidiExpression::AT_REST,
            hardware_controllers: foniq_core::midi_expression::MidiExpression::AT_REST,
            solo: false,
            frozen: None,
            modulation: ModulationState::default(),
            held_peaks: (0.0, 0.0),
            midi_effects: Default::default(),
            swing_offset: None,
            track_delay: super::track_delay::TrackDelay::default(),
            midi_output: None,
            hardware_notes: Vec::with_capacity(foniq_core::note_output::NoteOutput::CAPACITY),
            hardware_held: 0,
            hardware_release_pending: false,
            automation_swing_offset: None,
            mix_buffer: Vec::with_capacity(crate::routing::MAX_BLOCK_FRAMES * 2),
            effects: Vec::with_capacity(super::DEVICE_CHAIN_CAPACITY),
            sends: Vec::with_capacity(super::CHANNEL_CAPACITY),
            pre_fader_sends: Vec::with_capacity(super::CHANNEL_CAPACITY),
            instrument: None,
            timed_note_ons: Vec::with_capacity(super::groove::SCHEDULED_NOTES_PER_BLOCK),
            timed_note_offs: Vec::with_capacity(super::groove::SCHEDULED_NOTES_PER_BLOCK),
            active_notes: 0,
            note_owners: [None; 128],
            live_held: 0,
            live_owned: 0,
            pending_note_activity: 0,
            suppress_source_notes: false,
            played_notes: foniq_core::note_output::NoteOutput::default(),
            played_this_block: false,
            note_epoch: 0,
            routed_notes: super::routed_notes::RoutedNotes::default(),
            audition_notes: super::RoutedNotes::default(),
            live_notes: super::RoutedNotes::default(),
            live_incoming: Vec::with_capacity(super::LIVE_BLOCK_NOTES),
            chain_failed: false,
            chain_failure_unreported: false,
        }
    }

    pub(crate) fn set_send(&mut self, bus_id: TrackId, amount: f32) {
        // A send first raised while the channel plays rises from where it
        // was, which is nothing.
        if self.gain_glide.started() && self.send_glides.iter().all(|(id, _)| *id != bus_id) {
            let mut glides = super::SendGlides::default();
            glides.gain.snap(self.static_send_amount(bus_id));
            self.keep_send_glides(bus_id, glides);
        }
        let can_insert =
            self.sends.len() < super::CHANNEL_CAPACITY && self.sends.len() < self.sends.capacity();
        match self.sends.iter_mut().find(|(id, _)| *id == bus_id) {
            Some(send) => send.1 = amount,
            // Each admitted return channel needs at most one slot. Invalid
            // target lists cannot grow callback-owned storage beyond that bound.
            None if can_insert => {
                self.sends.push((bus_id, amount));
            }
            None => {}
        }
    }

    pub(crate) fn set_send_pre_fader(&mut self, bus_id: TrackId, pre_fader: bool) {
        let position = self.pre_fader_sends.iter().position(|id| *id == bus_id);
        match position {
            Some(index) if !pre_fader => {
                self.pre_fader_sends.swap_remove(index);
            }
            // Bounded like the sends, so the callback never grows it.
            None if pre_fader
                && self.pre_fader_sends.len() < super::CHANNEL_CAPACITY
                && self.pre_fader_sends.len() < self.pre_fader_sends.capacity() =>
            {
                self.pre_fader_sends.push(bus_id);
            }
            _ => {}
        }
    }

    #[cfg(test)]
    /// Apply automation at `beat`; return gain and pan mix overrides.
    pub fn apply_automation(&mut self, beat: f64) -> (Option<f32>, Option<f32>) {
        self.apply_scoped_automation(beat, None)
    }

    pub(crate) fn apply_node_automation(
        &mut self,
        beat: f64,
        stage: foniq_core::routing::NodeStage,
    ) -> (Option<f32>, Option<f32>) {
        self.apply_scoped_automation(beat, Some(stage))
    }

    fn apply_scoped_automation(
        &mut self,
        beat: f64,
        stage: Option<foniq_core::routing::NodeStage>,
    ) -> (Option<f32>, Option<f32>) {
        use foniq_core::automation::AutomationTarget;
        let mut gain = None;
        let mut pan = None;
        let mut swing_offset = None;
        let mut mute = None;
        let mut has_mute_lane = false;
        for lane_idx in 0..self.playback_source.automation.len() {
            let lane = &self.playback_source.automation[lane_idx];
            if let Some(stage) = stage {
                if crate::compensation_controls::automation_stage(lane.target) != stage {
                    continue;
                }
            }

            if lane.target == AutomationTarget::TrackMute {
                has_mute_lane = true;
            }
            let Some(value) = lane.value_at(beat) else {
                continue;
            };
            let overridden = self.automation_overrides.contains(lane.target);
            match lane.target {
                // Gain's native range is 0..2; pan is already 0..1.
                AutomationTarget::TrackGain if !overridden => gain = Some(value * 2.0),
                AutomationTarget::TrackPan if !overridden => pan = Some(value),
                AutomationTarget::TrackMute => {
                    mute = Some(value >= 0.5);
                }
                AutomationTarget::TrackSwingOffset if !overridden => {
                    swing_offset = Some(SwingOffset::from_normalized(value));
                }
                AutomationTarget::EffectParam {
                    effect_id,
                    param_index,
                } if !overridden => {
                    if let Some(slot) = self.effects.iter_mut().find(|e| e.id == effect_id) {
                        // Lanes are normalized 0..1; parameters live in
                        // their native descriptor range.
                        let native = match slot.effect.param_descriptors().get(param_index) {
                            Some(d) => d.min + value * (d.max - d.min),
                            None => value,
                        };
                        slot.effect.set_automated_param(param_index, native);
                    }
                }
                AutomationTarget::InstrumentParam { param_index } if !overridden => {
                    if let Some(instrument) = self.instrument.as_mut() {
                        let native = match instrument.param_descriptors().get(param_index) {
                            Some(d) => d.min + value * (d.max - d.min),
                            None => value,
                        };
                        instrument.set_param(param_index, native);
                    }
                }
                AutomationTarget::PluginParam { .. } => {}
                AutomationTarget::Send { bus_id } if stage.is_none() => {
                    self.set_send(bus_id, value);
                }
                AutomationTarget::TrackGain
                | AutomationTarget::TrackPan
                | AutomationTarget::TrackSwingOffset
                | AutomationTarget::EffectParam { .. }
                | AutomationTarget::InstrumentParam { .. }
                | AutomationTarget::Send { .. }
                // The transport reads the tempo lane itself.
                | AutomationTarget::Tempo => {}
            }
        }
        if stage.is_none() || stage == Some(foniq_core::routing::NodeStage::Source) {
            self.automation_swing_offset = swing_offset;
        }
        if stage.is_none() || stage == Some(foniq_core::routing::NodeStage::AfterFader) {
            if has_mute_lane {
                self.set_automation_mute(mute, true);
            } else {
                self.set_automation_mute(None, true);
            }
        }
        (gain, pan)
    }

    #[cfg(test)]
    pub(crate) fn take_send_scan_calls() -> usize {
        SEND_SCAN_CALLS.with(|count| count.replace(0))
    }

    pub(crate) fn static_send_amount(&self, bus: TrackId) -> f32 {
        #[cfg(test)]
        SEND_SCAN_CALLS.with(|count| count.set(count.get() + 1));
        self.sends
            .iter()
            .find(|(id, _)| *id == bus)
            .map_or(0.0, |(_, value)| *value)
    }

    /// Forgets where fader, pan and sends stood, so that the next block takes
    /// their settings at once: a new plan has its own blend on the output.
    pub(crate) fn settle_glides(&mut self) {
        self.gain_glide = Default::default();
        self.pan_glide = Default::default();
        self.send_glides.clear();
    }

    /// Where the glides of the send into `bus` stand, to be played from and
    /// given back with [`Self::keep_send_glides`]. One never heard starts on
    /// its settings.
    pub(crate) fn send_glides(&self, bus: TrackId) -> super::SendGlides {
        self.send_glides
            .iter()
            .find(|(id, _)| *id == bus)
            .map_or_else(Default::default, |(_, glides)| *glides)
    }

    pub(crate) fn keep_send_glides(&mut self, bus: TrackId, glides: super::SendGlides) {
        if let Some(kept) = self.send_glides.iter_mut().find(|(id, _)| *id == bus) {
            kept.1 = glides;
            return;
        }
        if self.send_glides.len() == self.send_glides.capacity() {
            // Entries of buses that are gone make room; never grow here.
            let sends = &self.sends;
            self.send_glides
                .retain(|(id, _)| sends.iter().any(|(kept, _)| kept == id));
        }
        if self.send_glides.len() < self.send_glides.capacity() {
            self.send_glides.push((bus, glides));
        }
    }

    pub(crate) fn apply_delayed_automation(
        &mut self,
        controls: &[crate::compensation_controls::PreparedAutomationControl],
        offset: usize,
        stage: foniq_core::routing::NodeStage,
    ) -> (Option<f32>, Option<f32>) {
        use foniq_core::automation::AutomationTarget;
        if stage == foniq_core::routing::NodeStage::Source {
            // NaN denotes an absent lane, not a latched automation override.
            self.automation_swing_offset = None;
        }
        let mut gain = None;
        let mut pan = None;
        for control in controls {
            let value = control.values[offset];
            if value.is_nan() || self.automation_overrides.contains(control.target) {
                continue;
            }
            match control.target {
                AutomationTarget::TrackGain => gain = Some(value * 2.0),
                AutomationTarget::TrackPan => pan = Some(value),
                AutomationTarget::EffectParam {
                    effect_id,
                    param_index,
                } => {
                    if let Some(slot) = self.effects.iter_mut().find(|slot| slot.id == effect_id) {
                        let native = slot
                            .effect
                            .param_descriptors()
                            .get(param_index)
                            .map_or(value, |descriptor| {
                                descriptor.min + value * (descriptor.max - descriptor.min)
                            });
                        slot.effect.set_automated_param(param_index, native);
                    }
                }
                AutomationTarget::InstrumentParam { param_index } => {
                    if let Some(instrument) = self.instrument.as_mut() {
                        let native = instrument
                            .param_descriptors()
                            .get(param_index)
                            .map_or(value, |descriptor| {
                                descriptor.min + value * (descriptor.max - descriptor.min)
                            });
                        instrument.set_param(param_index, native);
                    }
                }
                AutomationTarget::TrackSwingOffset => {
                    self.automation_swing_offset = Some(SwingOffset::from_normalized(value))
                }
                _ => {}
            }
        }
        (gain, pan)
    }

    pub(crate) fn delayed_mix_values(
        &self,
        controls: &[crate::compensation_controls::PreparedAutomationControl],
        offset: usize,
    ) -> (Option<f32>, Option<f32>) {
        let mut gain = None;
        let mut pan = None;
        for control in controls {
            let value = control.values[offset];
            if value.is_nan() || self.automation_overrides.contains(control.target) {
                continue;
            }
            match control.target {
                foniq_core::automation::AutomationTarget::TrackGain => gain = Some(value * 2.0),
                foniq_core::automation::AutomationTarget::TrackPan => pan = Some(value),
                _ => {}
            }
        }
        (gain, pan)
    }

    pub(crate) fn apply_delayed_mute_envelope(
        &mut self,
        values: &[f32],
        frames: usize,
        channels: usize,
    ) {
        for (frame, &value) in values.iter().take(frames).enumerate() {
            self.set_automation_mute((!value.is_nan()).then_some(value >= 0.5), false);
            let gain = self.mute_ramp.next_gain();
            for sample in &mut self.mix_buffer[frame * channels..(frame + 1) * channels] {
                *sample *= gain;
            }
        }
    }

    pub(crate) fn has_automation_target(
        &self,
        target: foniq_core::automation::AutomationTarget,
    ) -> bool {
        self.playback_source
            .automation
            .iter()
            .any(|lane| lane.target == target)
    }

    pub(crate) fn set_manual_mute(&mut self, muted: bool, immediate: bool) {
        self.mute = muted;
        let effective_muted = self.effective_muted();
        self.mute_ramp.set_muted(effective_muted, immediate);
    }

    pub(crate) fn is_automation_overridden(
        &self,
        target: foniq_core::automation::AutomationTarget,
    ) -> bool {
        self.automation_overrides.contains(target)
    }

    pub(crate) fn set_automation_override(
        &mut self,
        target: foniq_core::automation::AutomationTarget,
        overridden: bool,
    ) -> bool {
        let changed = self.automation_overrides.set(target, overridden);
        if changed && target == foniq_core::automation::AutomationTarget::TrackMute {
            let effective_muted = self.effective_muted();
            self.mute_ramp.set_muted(effective_muted, false);
        }
        changed
    }

    pub(crate) fn normalized_target_value(
        &self,
        target: foniq_core::automation::AutomationTarget,
        beat: f64,
        timeline: PlaybackTimeline,
    ) -> f32 {
        let source = if timeline == PlaybackTimeline::Clips {
            if self.active_clip.is_some() {
                self.launcher_source.as_ref()
            } else {
                self.empty_launcher_source.as_ref()
            }
        } else {
            self.playback_source.as_ref()
        };
        if let Some(value) = source
            .automation
            .iter()
            .find(|lane| lane.target == target)
            .and_then(|lane| lane.value_at(beat))
        {
            return value.clamp(0.0, 1.0);
        }
        match target {
            foniq_core::automation::AutomationTarget::TrackGain => {
                (self.gain / 2.0).clamp(0.0, 1.0)
            }
            foniq_core::automation::AutomationTarget::TrackPan => self.pan.clamp(0.0, 1.0),
            foniq_core::automation::AutomationTarget::Send { bus_id } => {
                self.static_send_amount(bus_id).clamp(0.0, 1.0)
            }
            foniq_core::automation::AutomationTarget::TrackMute => {
                if self.effective_muted() {
                    1.0
                } else {
                    0.0
                }
            }
            foniq_core::automation::AutomationTarget::TrackSwingOffset => self
                .swing_offset
                .unwrap_or_default()
                .normalized()
                .clamp(0.0, 1.0),
            foniq_core::automation::AutomationTarget::EffectParam {
                effect_id,
                param_index,
            } => self
                .effects
                .iter()
                .find(|slot| slot.id == effect_id)
                .and_then(|slot| {
                    let descriptor = slot.effect.param_descriptors().get(param_index)?;
                    let span = descriptor.max - descriptor.min;
                    (span.abs() > f32::EPSILON)
                        .then(|| (slot.effect.get_param(param_index) - descriptor.min) / span)
                })
                .unwrap_or(0.0)
                .clamp(0.0, 1.0),
            foniq_core::automation::AutomationTarget::InstrumentParam { param_index } => self
                .instrument
                .as_ref()
                .and_then(|instrument| {
                    let descriptor = instrument.param_descriptors().get(param_index)?;
                    let span = descriptor.max - descriptor.min;
                    (span.abs() > f32::EPSILON)
                        .then(|| (instrument.get_param(param_index) - descriptor.min) / span)
                })
                .unwrap_or(0.0)
                .clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    pub(crate) fn effective_muted(&self) -> bool {
        if self
            .automation_overrides
            .contains(foniq_core::automation::AutomationTarget::TrackMute)
        {
            self.mute
        } else {
            self.automation_mute.unwrap_or(self.mute)
        }
    }

    fn set_automation_mute(&mut self, muted: Option<bool>, immediate_first_value: bool) {
        if self.automation_mute == muted {
            return;
        }
        let first_value = self.automation_mute.is_none() && muted.is_some();
        self.automation_mute = muted;
        if !self
            .automation_overrides
            .contains(foniq_core::automation::AutomationTarget::TrackMute)
        {
            let effective_muted = self.effective_muted();
            self.mute_ramp
                .set_muted(effective_muted, immediate_first_value && first_value);
        }
    }

    /// Apply the shared live/automation mute ramp after effects and before
    /// the dry/sends split. TrackMute points inside this block take effect at
    /// their exact sample rather than waiting for the next callback.
    pub(crate) fn apply_mute_envelope(
        &mut self,
        position_samples: u64,
        frames: usize,
        channels: usize,
        samples_per_beat: f64,
    ) {
        let mute_lane_index =
            self.playback_source.automation.iter().position(|lane| {
                lane.target == foniq_core::automation::AutomationTarget::TrackMute
            });
        let mut next_point = mute_lane_index.map_or(0, |index| {
            let start_beat = if samples_per_beat > 0.0 {
                position_samples as f64 / samples_per_beat
            } else {
                0.0
            };
            self.playback_source.automation[index]
                .points
                .partition_point(|point| point.beat <= start_beat)
        });

        for frame in 0..frames {
            if let Some(index) = mute_lane_index {
                loop {
                    let next = self.playback_source.automation[index]
                        .points
                        .get(next_point)
                        .copied();
                    let Some(point) = next else {
                        break;
                    };
                    let point_sample = (point.beat * samples_per_beat).round().max(0.0) as u64;
                    if point_sample > position_samples.saturating_add(frame as u64) {
                        break;
                    }
                    self.set_automation_mute(Some(point.value >= 0.5), false);
                    next_point += 1;
                }
            }

            let gain = self.mute_ramp.next_gain();
            let start = frame * channels;
            let end = (start + channels).min(self.mix_buffer.len());
            for sample in &mut self.mix_buffer[start..end] {
                *sample *= gain;
            }
        }
    }

    /// Zero the mix buffer: an idle block for a track with no source
    /// signal, so the effect chain can still run (tails, queued
    /// plugin param changes).
    pub fn clear_buffer(&mut self, frames: usize, channels: usize) {
        let buf_size = frames * channels;
        self.ensure_buffer(buf_size);
        for s in self.mix_buffer[..buf_size].iter_mut() {
            *s = 0.0;
        }
    }

    pub(crate) fn release_edited_launcher_notes(
        &mut self,
        source: &crate::playback_source::PreparedPlaybackSource,
    ) {
        for clip in &source.note_clips {
            if let Some(old) = self
                .launcher_source
                .note_clips
                .iter()
                .find(|old| old.id == clip.id)
            {
                clip.inherit_groove_latch(old);
            }
        }
        for pitch in super::pitch_mask::pitches(self.active_notes) {
            let unchanged = self
                .launcher_source
                .note_clips
                .iter()
                .filter(|clip| clip.notes.iter().any(|note| note.pitch == pitch))
                .all(|old| {
                    source
                        .note_clips
                        .iter()
                        .any(|new| old.id == new.id && old.same_pitch_schedule(new, pitch))
                });
            // The old note-off disappears with an edited schedule. Unchanged voices
            // keep sustaining, and live instrument input is not in this mask.
            if !unchanged {
                if let Some(instrument) = self.instrument.as_mut() {
                    instrument.note_off(pitch);
                }
                self.active_notes &= !(1u128 << pitch);
            }
        }
    }

    /// Send note-offs for the notes `clip_id` started that it no longer
    /// holds at Arrangement `beat`, after an edit moved or resized it.
    pub(crate) fn release_notes_left_by(&mut self, clip_id: ClipId, beat: f64) {
        let clip = self
            .playback_source
            .note_clips
            .iter()
            .find(|clip| clip.id == clip_id);
        for pitch in super::pitch_mask::pitches(self.active_notes) {
            if self.note_owners[pitch as usize] != Some(clip_id)
                || clip.is_some_and(|clip| clip.holds_note_at(pitch, beat))
            {
                continue;
            }
            if let Some(instrument) = self.instrument.as_mut() {
                instrument.note_off(pitch);
            }
            self.active_notes &= !(1u128 << pitch);
        }
    }

    /// Send note-offs for every sounding note. Call whenever the
    /// playhead moves discontinuously; the offs reach the instrument
    /// immediately (built-ins) or on its next render (plugins).
    pub fn flush_notes(&mut self) {
        if self.midi_output.is_some() {
            self.hardware_release_pending = true;
        }
        self.reset_groove_latches();
        self.pickup_launch_notes = false;
        self.write_controllers(foniq_core::midi_expression::MidiExpression::AT_REST);
        if self.active_notes == 0 {
            return;
        }
        if let Some(instrument) = self.instrument.as_mut() {
            for pitch in 0..128u8 {
                if self.active_notes & (1u128 << pitch) != 0 {
                    instrument.note_off(pitch);
                }
            }
        }
        self.active_notes = 0;
    }

    /// Ensure the mix buffer has at least `size` elements.
    pub fn ensure_buffer(&mut self, size: usize) {
        if self.mix_buffer.len() < size {
            self.mix_buffer.resize(size, 0.0);
        }
    }

    /// Where the clip playing at `beat` holds the wheels and aftertouch:
    /// rest where no clip writes them.
    pub(crate) fn controllers_under(
        &self,
        beat: f64,
    ) -> [foniq_core::midi_expression::MidiExpression; 3] {
        self.playback_source
            .note_clips
            .iter()
            .find(|clip| {
                !clip.muted
                    && !clip.controllers.is_empty()
                    && beat >= clip.position_beats
                    && beat < clip.position_beats + clip.duration_beats
            })
            .map_or(
                foniq_core::midi_expression::MidiExpression::AT_REST,
                |clip| {
                    let content = clip.timeline().source_at(beat - clip.position_beats);
                    foniq_core::midi_expression::controllers_at(&clip.controllers, content)
                },
            )
    }

    /// Hands the instrument the gestures that differ from the ones it last
    /// had from a clip. A wheel moved by hand holds until the clip's next.
    pub(crate) fn write_controllers(
        &mut self,
        wanted: [foniq_core::midi_expression::MidiExpression; 3],
    ) {
        use foniq_core::midi_expression::MidiExpression;
        if wanted == self.written_controllers {
            return;
        }
        let before = std::mem::replace(&mut self.written_controllers, wanted);
        let Some(instrument) = self.instrument.as_mut() else {
            return;
        };
        let mut swing = None;
        for (gesture, before) in wanted.into_iter().zip(before) {
            if gesture == before {
                continue;
            }
            match gesture {
                MidiExpression::PitchBend(value) => {
                    let full = if value < 0 { 8192.0 } else { 8191.0 };
                    instrument.set_pitch_bend(
                        f32::from(value) / full * foniq_instruments::PITCH_BEND_RANGE_SEMITONES,
                    );
                }
                MidiExpression::ModWheel(_) | MidiExpression::Pressure(_) => {
                    // The built-in instruments swing by the larger of the two.
                    let amount = wanted
                        .iter()
                        .filter_map(|gesture| match gesture {
                            MidiExpression::ModWheel(value) | MidiExpression::Pressure(value) => {
                                Some(*value)
                            }
                            MidiExpression::PitchBend(_) => None,
                        })
                        .max()
                        .unwrap_or_default();
                    swing = Some(f32::from(amount.min(127)) / 127.0);
                }
            }
            instrument.expression(gesture);
        }
        if let Some(amount) = swing {
            instrument.set_modulation(amount);
        }
    }

    /// Render all active clips into the mix_buffer for the given position.
    /// Returns `true` if any audio was rendered.
    ///
    /// `loop_region` is the active arrangement loop (if any). When
    /// provided, any frame within this block whose global position
    /// would land past `loop_end` is wrapped back to `loop_start +
    /// overshoot` before clip content is looked up. Without this, a
    /// block that straddles the loop boundary would play clip audio
    /// past the loop end before the transport wraps on the next
    /// block — which surfaces as a "double beat" when the clip
    /// extends slightly past the looped region (common with warped
    /// samples that aren't exactly one bar).
    /// The frozen clip's audio alone, at `pos` on the timeline.
    pub(crate) fn render_frozen(
        &mut self,
        clip: ClipId,
        pos: u64,
        frames: usize,
        channels: usize,
        loop_region: Option<(u64, u64)>,
    ) {
        let buf_size = frames * channels;
        self.ensure_buffer(buf_size);
        self.playback_source.render_audio_of(
            Some(clip),
            &mut self.mix_buffer[..buf_size],
            pos,
            frames,
            channels,
            loop_region,
        );
    }

    /// Render `positions` of the timeline into `frames` of output, so audio
    /// re-pitches with an automated tempo.
    pub(crate) fn render_repitched(
        &mut self,
        pos: u64,
        positions: usize,
        frames: usize,
        channels: usize,
        loop_region: Option<(u64, u64)>,
    ) {
        if positions == frames {
            self.render(pos, frames, channels, loop_region);
            return;
        }
        self.ensure_buffer(positions.max(frames) * channels);
        self.playback_source.render_audio(
            &mut self.mix_buffer[..positions * channels],
            pos,
            positions,
            channels,
            loop_region,
        );
        repitch(&mut self.mix_buffer, positions, frames, channels);
        self.apply_launch_declick(frames, channels);
    }

    pub fn render(
        &mut self,
        pos: u64,
        frames: usize,
        channels: usize,
        loop_region: Option<(u64, u64)>,
    ) -> bool {
        let buf_size = frames * channels;
        self.ensure_buffer(buf_size);
        let rendered = self.playback_source.render_audio(
            &mut self.mix_buffer[..buf_size],
            pos,
            frames,
            channels,
            loop_region,
        );
        self.apply_launch_declick(frames, channels);
        rendered
    }

    /// [`Self::render_frozen`] through an automated tempo.
    pub(crate) fn render_frozen_repitched(
        &mut self,
        clip: ClipId,
        pos: u64,
        positions: usize,
        frames: usize,
        channels: usize,
        loop_region: Option<(u64, u64)>,
    ) {
        self.ensure_buffer(positions.max(frames) * channels);
        self.render_frozen(clip, pos, positions, channels, loop_region);
        if positions != frames {
            repitch(&mut self.mix_buffer, positions, frames, channels);
        }
    }

    /// A frozen track `latency` frames late: its clip is read where playback
    /// was then, and is silent where nothing was playing. `positions` and
    /// `frames` are the current block's.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_frozen_delayed(
        &mut self,
        clip: ClipId,
        clock: &crate::compensation_controls::ChannelClock,
        latency: u32,
        positions: usize,
        frames: usize,
        channels: usize,
    ) {
        self.ensure_buffer(frames * channels);
        let mut offset = 0;
        while offset < frames {
            let run = clock.delayed_run(latency, offset, frames, (positions, frames));
            let length = run.end - offset;
            let at = offset * channels;
            match run.played {
                Some((start, played)) => {
                    // Later runs overwrite what a faster one rendered past
                    // its own frames.
                    let room = played.max(length) * channels;
                    self.ensure_buffer(at + room);
                    let part = &mut self.mix_buffer[at..at + room];
                    self.playback_source.render_audio_of(
                        Some(clip),
                        &mut part[..played * channels],
                        start,
                        played,
                        channels,
                        None,
                    );
                    if played != length {
                        repitch(part, played, length, channels);
                    }
                }
                None => self.mix_buffer[at..at + length * channels].fill(0.0),
            }
            offset = run.end;
        }
    }
}

/// Resample the first `from` interleaved frames of `buffer` to `to` frames in
/// place, by linear interpolation.
fn repitch(buffer: &mut [f32], from: usize, to: usize, channels: usize) {
    let mut write = |frame: usize| {
        let exact = frame as f64 * from as f64 / to as f64;
        let first = (exact as usize).min(from - 1);
        let second = (first + 1).min(from - 1);
        let blend = (exact - first as f64) as f32;
        for channel in 0..channels {
            let a = buffer[first * channels + channel];
            let b = buffer[second * channels + channel];
            buffer[frame * channels + channel] = a + (b - a) * blend;
        }
    };
    // Reading stays ahead of writing: forward when shrinking, backward when
    // stretching.
    if from > to {
        (0..to).for_each(&mut write);
    } else {
        (0..to).rev().for_each(&mut write);
    }
}

#[cfg(test)]
mod instrument_override_tests {
    use super::*;
    use foniq_core::automation::{AutomationLane, AutomationPoint, AutomationTarget};

    #[test]
    fn an_instrument_parameter_taken_back_ignores_its_lane() {
        let mut track = EngineTrack::new(TrackId::new());
        track.instrument = Some(foniq_instruments::create_instrument(
            foniq_core::midi::InstrumentKind::SubtractiveSynth,
            48_000.0,
        ));
        let target = AutomationTarget::InstrumentParam { param_index: 3 };
        let mut lane = AutomationLane::new(target);
        lane.insert_point(AutomationPoint {
            beat: 0.0,
            value: 0.0,
            curve: 0.0,
        });
        track.playback_source.automation.push(lane);
        let sustain = |track: &EngineTrack| track.instrument.as_ref().unwrap().get_param(3);
        let manual = sustain(&track);

        track.set_automation_override(target, true);
        track.apply_automation(0.0);
        assert_eq!(sustain(&track), manual);

        track.set_automation_override(target, false);
        track.apply_automation(0.0);
        assert_eq!(sustain(&track), 0.0);
    }
}
