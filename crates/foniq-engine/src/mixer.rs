use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::InstrumentKind;
use foniq_core::perform::{NoteRepeatRate, SwingAmount, SwingOffset};
use foniq_core::time::TempoMap;
use foniq_instruments::Instrument;

use crate::note_repeat::{NoteRepeatTrigger, TrackNoteRepeats};
use crate::playback_source::PreparedPlaybackSource;
pub use crate::playback_source::{EngineClip, EngineNoteClip};
/// A fader gain the mix can be multiplied by. A damaged project file can hold
/// any number; +36 dB is far past every fader.
pub(crate) fn safe_gain(gain: f32) -> f32 {
    const CEILING: f32 = 64.0;
    if gain.is_finite() {
        gain.clamp(-CEILING, CEILING)
    } else {
        1.0
    }
}

mod channel_strip;
mod clip_launch;
#[cfg(test)]
mod clip_loop_tests;
mod effect_slot;
mod groove;
mod live_hold;
mod modulation;
pub(crate) use modulation::{ModulationClock, ModulationState};
mod glide;
#[cfg(test)]
mod live_hold_tests;
mod note_repeat;
mod pan;
mod pitch_mask;
mod render_context;
mod routed_notes;
mod track_delay;
pub use effect_slot::EffectSlot;
pub(crate) use effect_slot::MeterSide;
pub(crate) use glide::{glide_frames, Glide, SendGlides};
use groove::collect_timed_note_events;
pub(crate) use groove::frame_for_beat;
pub use pan::{any_solo, balance_pan, equal_power_pan, post_fader_pan_gain};
use render_context::InstrumentRenderBlock;
pub(crate) use render_context::InstrumentRenderContext;
pub(crate) use routed_notes::RoutedNotes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaybackTimeline {
    Arrange,
    Section,
    Clips,
}

const MUTE_RAMP_FRAMES: u32 = 64;

#[derive(Debug, Clone, Copy)]
pub(crate) struct QueuedTrackMute {
    pub muted: bool,
    pub effective_at_samples: u64,
    pub end_of_section: bool,
}

#[derive(Debug, Clone, Copy)]
struct GainRamp {
    gain: f32,
    target: f32,
    remaining: u32,
}

impl Default for GainRamp {
    fn default() -> Self {
        Self {
            gain: 1.0,
            target: 1.0,
            remaining: 0,
        }
    }
}

impl GainRamp {
    fn set_muted(&mut self, muted: bool, immediate: bool) {
        let target = if muted { 0.0 } else { 1.0 };
        if immediate {
            self.ramp_to(target, 0);
        } else if self.target != target {
            self.ramp_to(target, MUTE_RAMP_FRAMES);
        }
    }

    fn ramp_to(&mut self, target: f32, frames: u32) {
        self.target = target;
        self.remaining = frames;
        if frames == 0 {
            self.gain = target;
        }
    }

    fn next_gain(&mut self) -> f32 {
        if self.remaining == 0 {
            return self.gain;
        }
        self.gain += (self.target - self.gain) / self.remaining as f32;
        self.remaining -= 1;
        if self.remaining == 0 {
            self.gain = self.target;
        }
        self.gain
    }
}

/// Runtime manual-overrides for automated parameters. The fixed-capacity
/// storage keeps gesture changes allocation-free on the audio thread.
#[derive(Debug, Default)]
struct AutomationOverrides {
    targets: [Option<foniq_core::automation::AutomationTarget>; 16],
}

impl AutomationOverrides {
    fn contains(&self, target: foniq_core::automation::AutomationTarget) -> bool {
        self.targets.contains(&Some(target))
    }

    fn set(&mut self, target: foniq_core::automation::AutomationTarget, overridden: bool) -> bool {
        let existing = self.targets.iter().position(|entry| *entry == Some(target));
        match (existing, overridden) {
            (Some(_), true) | (None, false) => false,
            (Some(index), false) => {
                self.targets[index] = None;
                true
            }
            (None, true) => {
                let Some(slot) = self.targets.iter_mut().find(|entry| entry.is_none()) else {
                    return false;
                };
                *slot = Some(target);
                true
            }
        }
    }
}

/// Boxed so a channel prepared off the audio thread enters and leaves the
/// list by pointer: the callback never allocates or frees a channel.
#[allow(clippy::vec_box)]
pub type ChannelList = Vec<Box<EngineTrack>>;

/// Tracks, and separately buses, a project holds. Both lists are reserved at
/// this size so adding a channel never grows them in the callback; the UI
/// refuses more.
pub const CHANNEL_CAPACITY: usize = 256;

/// Devices one channel holds. The chain is reserved at this size so an
/// insertion never grows it in the callback; the UI refuses more.
pub const DEVICE_CHAIN_CAPACITY: usize = 32;

/// A track as it exists at runtime in the engine.
pub struct EngineTrack {
    pub id: TrackId,
    /// Time-based content feeding this shared channel strip. It is prepared
    /// outside the callback before any future source switch.
    pub playback_source: Box<PreparedPlaybackSource>,
    /// Resident Perform source. The engine swaps this pointer with
    /// `playback_source` only around Section rendering, preserving Arrange as
    /// the editable source while sharing the exact same renderer.
    pub section_playback_source: Box<PreparedPlaybackSource>,
    pub(crate) launcher_source: Box<PreparedPlaybackSource>,
    pub(crate) empty_launcher_source: Box<PreparedPlaybackSource>,
    pub(crate) active_clip: Option<crate::playback_source::ActiveClipPlayback>,
    pub(crate) queued_clip: Option<crate::playback_source::QueuedClipPlayback>,
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
    pub(crate) queued_mute: Option<QueuedTrackMute>,
    automation_mute: Option<bool>,
    automation_overrides: AutomationOverrides,
    mute_ramp: GainRamp,
    /// The fader and pan as last played.
    pub(crate) gain_glide: Glide,
    pub(crate) pan_glide: Glide,
    /// Each send as last played.
    send_glides: Vec<(TrackId, SendGlides)>,
    launch_declick: GainRamp,
    /// Set when a Clip starts mid-pattern, so the next render sounds the
    /// notes it would already be holding.
    pickup_launch_notes: bool,
    pub solo: bool,
    /// The rendered clip that stands for the track while it is frozen.
    pub frozen: Option<ClipId>,
    /// The channel's modulators and the values they move.
    pub(crate) modulation: ModulationState,
    /// Peaks held over render slices until a meter event is due.
    pub(crate) held_peaks: (f32, f32),
    /// Handed to each instrument the track gets.
    pub midi_effects: foniq_core::midi_effects::MidiEffects,
    pub swing_offset: Option<SwingOffset>,
    /// Track Delay: shifts the channel's output (sends included) later.
    pub(crate) track_delay: track_delay::TrackDelay,
    /// Block-evaluated automation override; manual FOLLOW/offset remains intact.
    automation_swing_offset: Option<SwingOffset>,
    /// Pre-allocated per-track mix buffer (interleaved stereo).
    pub mix_buffer: Vec<f32>,
    pub effects: Vec<EffectSlot>,
    /// Send amounts into bus channels: `(bus id, 0..1)`, post-fader unless
    /// listed in `pre_fader_sends`. Tracks and buses send, the master never
    /// does; the routing graph rejects sends that would form a loop.
    pub sends: Vec<(TrackId, f32)>,
    /// Buses this channel sends to before its fader and pan (after mute).
    pub pre_fader_sends: Vec<TrackId>,
    pub instrument: Option<Box<dyn Instrument>>,
    /// Reused block-scheduler scratch.
    timed_note_ons: Vec<groove::TimedNoteOn>,
    /// Reused block-scheduler scratch: (frame_offset, pitch).
    timed_note_offs: Vec<(u32, u8)>,
    note_repeats: TrackNoteRepeats,
    /// Clip pitches sounding on the instrument. Lets the engine kill
    /// hanging notes when the playhead jumps discontinuously
    /// (arrangement-loop wrap, seek, stop): the schedulers only see
    /// adjacent sample positions, so a jump would otherwise strand
    /// every sounding note in the "held down" state forever.
    active_notes: u128,
    /// The Clip whose note started each pitch in `active_notes`, so an edit
    /// of one Clip can release its own voices and leave the others.
    note_owners: [Option<ClipId>; 128],
    /// Pitches a live key is holding down.
    live_held: u128,
    /// Pitches a live key took over, until a Clip note-on reclaims them.
    live_owned: u128,
    /// Drum Rack pitches triggered by resident clips during this render block.
    /// Cosmetic feedback is deliberately lossy when the UI event ring is full.
    pending_note_activity: u128,
    pub(crate) suppress_source_notes: bool,
    /// What this track's instrument played this block, for its MIDI From
    /// receivers, which render after it.
    played_notes: foniq_core::note_output::NoteOutput,
    /// Whether `played_notes` came from rendering this block.
    played_this_block: bool,
    /// Counts instrument changes, so a receiver can tell that notes the old
    /// instrument started will never end.
    note_epoch: u64,
    pub(crate) routed_notes: routed_notes::RoutedNotes,
    /// The Browser's MIDI audition, played here and never recorded.
    pub(crate) audition_notes: RoutedNotes<u64>,
    /// The chain stopped on an internal error while rendering apart: it
    /// stays silent until its instrument is replaced.
    pub(crate) chain_failed: bool,
    /// The interface has not been told yet.
    pub(crate) chain_failure_unreported: bool,
}

/// The last timeline position output frame `frame` plays, in a block that
/// plays `positions` of them over `frames`. The two differ under an
/// automated tempo; asking about the last one lets no position go unheard.
fn last_position(start: u64, frame: usize, positions: usize, frames: usize) -> u64 {
    if frames == 0 {
        return start;
    }
    let reached = (frame as u64 + 1) * positions as u64 / frames as u64;
    start.saturating_add(reached).saturating_sub(1)
}

#[cfg(test)]
mod last_position_tests {
    use super::last_position;

    #[test]
    fn an_unchanged_tempo_asks_about_the_frames_own_position() {
        assert_eq!(last_position(1_000, 0, 64, 64), 1_000);
        assert_eq!(last_position(1_000, 63, 64, 64), 1_063);
    }

    #[test]
    fn every_block_reaches_its_last_position_whatever_the_tempo() {
        for (positions, frames) in [(150, 100), (64, 100), (1, 100)] {
            assert_eq!(
                last_position(1_000, frames - 1, positions, frames),
                999 + positions as u64
            );
        }
    }
}

impl EngineTrack {
    pub(crate) fn render_instrument(
        &mut self,
        context: InstrumentRenderContext<'_>,
        on_repeat: &mut dyn FnMut(NoteRepeatTrigger),
    ) -> bool {
        let InstrumentRenderContext {
            pos,
            repeat_pos,
            frames,
            positions,
            channels,
            tempo_map,
            project_swing,
            loop_pass,
        } = context;
        if self.instrument.is_none() {
            return false;
        }
        for clip in &self.playback_source.note_clips {
            clip.set_loop_pass(loop_pass);
        }

        let buf_size = frames * channels;
        self.ensure_buffer(buf_size);
        for s in self.mix_buffer[..buf_size].iter_mut() {
            *s = 0.0;
        }

        let spb = tempo_map.samples_per_beat();
        if spb <= 0.0 {
            return false;
        }

        let batch = self.instrument.as_ref().unwrap().supports_batch_render();
        let swing = self.effective_swing(project_swing);
        let block = InstrumentRenderBlock {
            pos,
            repeat_pos,
            frames,
            positions,
            channels,
            samples_per_beat: spb,
            bpm: tempo_map.bpm,
            sample_rate: tempo_map.sample_rate,
            swing,
        };

        if batch {
            self.render_instrument_batch(block, on_repeat)
        } else {
            self.render_instrument_per_frame(block, on_repeat)
        }
    }

    /// Batch render path: pre-collect all timed MIDI events, send them with
    /// frame offsets, then call `render()` once for the entire buffer.
    /// Used for external plugins (CLAP/VST3) that process efficiently in
    /// larger blocks.
    fn render_instrument_batch(
        &mut self,
        block: InstrumentRenderBlock,
        on_repeat: &mut dyn FnMut(NoteRepeatTrigger),
    ) -> bool {
        let InstrumentRenderBlock {
            pos,
            repeat_pos,
            frames,
            positions,
            channels,
            samples_per_beat: spb,
            bpm,
            sample_rate,
            swing,
        } = block;
        let buf_size = frames * channels;
        let mut rendered = false;
        let reports_drum_pad_activity = self
            .instrument
            .as_ref()
            .is_some_and(|instrument| instrument.instrument_kind() == InstrumentKind::DrumRack);

        self.timed_note_ons.clear();
        self.timed_note_offs.clear();
        self.collect_source_note_events(pos, positions, spb, swing);
        self.place_notes_in_frames(positions, frames);

        // Note Repeat is generated from live held notes rather than resident
        // clip events, so retain its frame walk while the clip scheduler is
        // block-indexed.
        for frame in 0..frames {
            let (triggers, count) = self.note_repeats.triggers_at(
                last_position(repeat_pos, frame, positions, frames),
                bpm,
                sample_rate,
                swing,
            );
            for trigger in triggers.into_iter().take(count).flatten() {
                let instrument = self.instrument.as_mut().unwrap();
                instrument.note_off_at(trigger.pitch, frame as u32);
                instrument.note_on_at(trigger.pitch, trigger.velocity, frame as u32);
                on_repeat(trigger);
                rendered = true;
            }
        }

        // Send all events with timing, then render the whole buffer at once
        let instrument = self.instrument.as_mut().unwrap();
        self.routed_notes.schedule(instrument.as_mut());
        self.audition_notes.schedule(instrument.as_mut());

        for &(frame, pitch) in &self.timed_note_offs {
            instrument.note_off_at(pitch, frame);
        }
        for &(frame, pitch, vel, _) in &self.timed_note_ons {
            instrument.note_on_at(pitch, vel, frame);
            if reports_drum_pad_activity {
                self.pending_note_activity |= 1u128 << pitch;
            }
            rendered = true;
        }
        // Update the sounding-note mask in event order: within one
        // block an off followed by an on at a later frame must leave
        // the note marked active.
        for &(_, pitch) in &self.timed_note_offs {
            self.active_notes &= !(1u128 << pitch);
        }
        for &(frame, pitch, _, clip_id) in &self.timed_note_ons {
            let killed_later = self
                .timed_note_offs
                .iter()
                .any(|&(off_frame, off_pitch)| off_pitch == pitch && off_frame > frame);
            if !killed_later {
                self.active_notes |= 1u128 << pitch;
                self.note_owners[pitch as usize] = Some(clip_id);
            }
        }

        instrument.render(&mut self.mix_buffer[..buf_size], channels);

        self.timed_note_ons.clear();
        self.timed_note_offs.clear();

        if !rendered {
            rendered = self.mix_buffer[..buf_size].iter().any(|&s| s != 0.0);
        }

        rendered
    }

    /// Per-frame render path: process one sample at a time with immediate
    /// note events. Used for built-in instruments (SubtractiveSynth, Sampler)
    /// which handle per-frame rendering efficiently.
    fn render_instrument_per_frame(
        &mut self,
        block: InstrumentRenderBlock,
        on_repeat: &mut dyn FnMut(NoteRepeatTrigger),
    ) -> bool {
        let InstrumentRenderBlock {
            pos,
            repeat_pos,
            frames,
            positions,
            channels,
            samples_per_beat: spb,
            bpm,
            sample_rate,
            swing,
        } = block;
        let buf_size = frames * channels;
        let mut rendered = false;
        let reports_drum_pad_activity = self
            .instrument
            .as_ref()
            .is_some_and(|instrument| instrument.instrument_kind() == InstrumentKind::DrumRack);
        self.timed_note_ons.clear();
        self.timed_note_offs.clear();
        self.collect_source_note_events(pos, positions, spb, swing);
        self.place_notes_in_frames(positions, frames);
        let mut note_on_index = 0;
        let mut note_off_index = 0;
        let mut routed = 0;
        let mut auditioned = 0;
        // Between two notes the instrument renders the whole span in one
        // call, exactly as frame by frame (`every_built_in_instrument_sounds_
        // the_same_in_spans_as_frame_by_frame`). Note Repeat keeps the frame
        // walk: it may trigger on any frame.
        let repeating = !self.note_repeats.is_idle();

        let mut frame = 0;
        while frame < frames {
            let (repeat_triggers, repeat_count) = if repeating {
                self.note_repeats.triggers_at(
                    last_position(repeat_pos, frame, positions, frames),
                    bpm,
                    sample_rate,
                    swing,
                )
            } else {
                Default::default()
            };

            let instrument = self.instrument.as_mut().unwrap();
            while note_off_index < self.timed_note_offs.len()
                && self.timed_note_offs[note_off_index].0 == frame as u32
            {
                let pitch = self.timed_note_offs[note_off_index].1;
                instrument.note_off(pitch);
                self.active_notes &= !(1u128 << pitch);
                note_off_index += 1;
            }
            while note_on_index < self.timed_note_ons.len()
                && self.timed_note_ons[note_on_index].0 == frame as u32
            {
                let (_, pitch, velocity, clip_id) = self.timed_note_ons[note_on_index];
                instrument.note_on(pitch, velocity);
                self.active_notes |= 1u128 << pitch;
                self.note_owners[pitch as usize] = Some(clip_id);
                if reports_drum_pad_activity {
                    self.pending_note_activity |= 1u128 << pitch;
                }
                rendered = true;
                note_on_index += 1;
            }
            for trigger in repeat_triggers.into_iter().take(repeat_count).flatten() {
                instrument.note_off(trigger.pitch);
                instrument.note_on(trigger.pitch, trigger.velocity);
                on_repeat(trigger);
                rendered = true;
            }
            self.routed_notes
                .play_due(frame as u32, &mut routed, instrument.as_mut());
            self.audition_notes
                .play_due(frame as u32, &mut auditioned, instrument.as_mut());

            // Up to the next event still to play; one waiting on a frame
            // already past is never played, as frame by frame.
            let next = if repeating {
                frame + 1
            } else {
                [
                    self.timed_note_offs
                        .get(note_off_index)
                        .map(|event| event.0),
                    self.timed_note_ons.get(note_on_index).map(|event| event.0),
                    self.routed_notes.due_after(routed),
                    self.audition_notes.due_after(auditioned),
                ]
                .into_iter()
                .flatten()
                .map(|due| due as usize)
                .filter(|&due| due > frame)
                .min()
                .unwrap_or(frames)
                .min(frames)
            };
            instrument.render(
                &mut self.mix_buffer[frame * channels..next * channels],
                channels,
            );
            frame = next;
        }

        self.timed_note_ons.clear();
        self.timed_note_offs.clear();

        if !rendered {
            rendered = self.mix_buffer[..buf_size].iter().any(|&s| s != 0.0);
        }

        rendered
    }

    /// Scheduled notes are counted in timeline positions; under an automated
    /// tempo, move them to the output frame that plays each.
    fn place_notes_in_frames(&mut self, positions: usize, frames: usize) {
        if positions == frames || positions == 0 {
            return;
        }
        let place = |position: u32| (u64::from(position) * frames as u64 / positions as u64) as u32;
        for event in &mut self.timed_note_ons {
            event.0 = place(event.0);
        }
        for event in &mut self.timed_note_offs {
            event.0 = place(event.0);
        }
    }

    fn collect_source_note_events(
        &mut self,
        pos: u64,
        frames: usize,
        samples_per_beat: f64,
        swing: SwingAmount,
    ) {
        if self.suppress_source_notes {
            return;
        }
        if std::mem::take(&mut self.pickup_launch_notes) {
            groove::collect_sounding_note_ons(
                &self.playback_source.note_clips,
                pos,
                samples_per_beat,
                swing,
                &mut self.timed_note_ons,
            );
        }
        collect_timed_note_events(
            &self.playback_source.note_clips,
            pos,
            frames,
            samples_per_beat,
            swing,
            &mut self.timed_note_ons,
            &mut self.timed_note_offs,
        );
        live_hold::yield_to_live_keys(
            &mut self.timed_note_ons,
            &mut self.timed_note_offs,
            self.live_held,
            &mut self.live_owned,
        );
    }

    /// A live key takes over its pitch, so a Clip voice already there is no
    /// longer the Clip's to release.
    pub(crate) fn hold_live_key(&mut self, pitch: u8) {
        if let Some(bit) = live_hold::pitch_bit(pitch) {
            self.live_held |= bit;
            self.live_owned |= bit;
            self.active_notes &= !bit;
            if let Some(owner) = self.note_owners.get_mut(usize::from(pitch)) {
                *owner = None;
            }
        }
    }

    /// Panic: every pitch let go on the instrument, whatever played it, and
    /// what the track remembers of held, repeated and routed notes forgotten.
    /// A plugin left a note on by mistake hears its release too.
    pub(crate) fn release_every_note(&mut self) {
        self.note_repeats.stop_all();
        self.reset_groove_latches();
        self.pickup_launch_notes = false;
        self.active_notes = 0;
        self.live_held = 0;
        self.live_owned = 0;
        self.note_owners = [None; 128];
        self.routed_notes.release();
        if let Some(instrument) = self.instrument.as_mut() {
            for pitch in 0..128u8 {
                instrument.note_off(pitch);
            }
        }
    }

    pub(crate) fn release_live_key(&mut self, pitch: u8) {
        if let Some(bit) = live_hold::pitch_bit(pitch) {
            self.live_held &= !bit;
        }
    }

    /// A track that skips rendering this block must not pass on last block's notes.
    pub(crate) fn forget_played_notes(&mut self) {
        self.played_notes.clear();
        self.played_this_block = false;
    }

    /// What a MIDI From receiver takes from this track this block.
    pub(crate) fn played_note_source(
        &self,
    ) -> (
        Option<routed_notes::NoteSource>,
        &[foniq_core::note_output::BlockNote],
    ) {
        let source = self.played_this_block.then_some(routed_notes::NoteSource {
            track: self.id,
            instrument: self.note_epoch,
        });
        (source, self.played_notes.notes())
    }

    pub(crate) fn replace_instrument(
        &mut self,
        instrument: Box<dyn Instrument>,
    ) -> Option<Box<dyn Instrument>> {
        self.note_epoch += 1;
        self.live_held = 0;
        self.live_owned = 0;
        self.chain_failed = false;
        self.instrument.replace(instrument)
    }

    pub(crate) fn take_instrument(&mut self) -> Option<Box<dyn Instrument>> {
        self.note_epoch += 1;
        self.instrument.take()
    }

    /// Whether a held pad repeats its note.
    pub(crate) fn repeats_notes(&self) -> bool {
        !self.note_repeats.is_idle()
    }

    pub(crate) fn keep_played_notes(&mut self) {
        self.played_this_block = true;
        self.played_notes.clear();
        if let Some(output) = self
            .instrument
            .as_ref()
            .and_then(|instrument| instrument.note_output())
        {
            for &note in output.notes() {
                self.played_notes.push(note);
            }
        }
    }

    pub(crate) fn take_note_activity(&mut self) -> u128 {
        std::mem::take(&mut self.pending_note_activity)
    }
}

#[cfg(test)]
mod note_play_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::audio_buffer::DecodedAudio;
    use foniq_core::id::ClipId;
    use std::sync::Arc;

    fn make_test_audio(frames: usize, value: f32) -> Arc<DecodedAudio> {
        Arc::new(DecodedAudio {
            channels: vec![vec![value; frames], vec![value; frames]],
            sample_rate: 44_100,
        })
    }

    #[test]
    fn pan_law_hard_left() {
        let (l, r) = equal_power_pan(0.0);
        assert!((l - 1.0).abs() < 1e-6);
        assert!(r.abs() < 1e-6);
    }

    #[test]
    fn channels_beyond_the_stereo_pair_skip_the_pan_gain() {
        let (left, right) = equal_power_pan(1.0);
        // A hard-right pan must not tilt a wider channel's later channels.
        assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 4, 0), left);
        assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 4, 1), right);
        assert_eq!(
            crate::mixer::post_fader_pan_gain(left, right, 4, 2),
            1.0,
            "channel 3 must pass the pan untouched, not ride the right gain"
        );
        assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 4, 3), 1.0);
        // Mono skips the pan entirely; stereo keeps its pair.
        assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 1, 0), 1.0);
        assert_eq!(crate::mixer::post_fader_pan_gain(left, right, 2, 1), right);
    }

    #[test]
    fn pan_law_hard_right() {
        let (l, r) = equal_power_pan(1.0);
        assert!(l.abs() < 1e-6);
        assert!((r - 1.0).abs() < 1e-6);
    }

    #[test]
    fn pan_law_center() {
        let (l, r) = equal_power_pan(0.5);
        let expected = std::f32::consts::FRAC_1_SQRT_2; // ~0.707
        assert!((l - expected).abs() < 1e-6);
        assert!((r - expected).abs() < 1e-6);
    }

    #[test]
    fn balance_law_passes_center_at_unity() {
        assert_eq!(balance_pan(0.5), (1.0, 1.0));
        assert_eq!(balance_pan(0.0), (1.0, 0.0));
        assert_eq!(balance_pan(1.0), (0.0, 1.0));
        let (l, r) = balance_pan(0.25);
        assert_eq!(l, 1.0);
        assert!((r - 0.5).abs() < 1e-6);
    }

    #[test]
    fn pan_law_clamps_out_of_range() {
        let (l, r) = equal_power_pan(-0.5);
        assert!((l - 1.0).abs() < 1e-6);
        assert!(r.abs() < 1e-6);

        let (l, r) = equal_power_pan(1.5);
        assert!(l.abs() < 1e-6);
        assert!((r - 1.0).abs() < 1e-6);
    }

    #[test]
    fn single_clip_render() {
        let audio = make_test_audio(64, 0.5);
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 64,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        let rendered = track.render(0, 8, 2, None);
        assert!(rendered);

        // Check that samples were written
        for sample in &track.mix_buffer[..16] {
            assert!((sample - 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn clip_with_offset() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![
                (0..64).map(|i| i as f32 / 64.0).collect(),
                (0..64).map(|i| i as f32 / 64.0).collect(),
            ],
            sample_rate: 44_100,
        });

        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: audio.clone(),
            position: 0,
            source_offset: 10,
            start_marker: 10,
            duration: 20,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        let rendered = track.render(0, 4, 2, None);
        assert!(rendered);

        // First frame should come from source_offset 10
        let expected = audio.sample(0, 10);
        assert!((track.mix_buffer[0] - expected).abs() < 1e-6);
    }

    #[test]
    fn no_clips_returns_false() {
        let mut track = EngineTrack::new(TrackId::new());
        let rendered = track.render(0, 8, 2, None);
        assert!(!rendered);
    }

    #[test]
    fn any_solo_detection() {
        let mut tracks = vec![
            Box::new(EngineTrack::new(TrackId::new())),
            Box::new(EngineTrack::new(TrackId::new())),
        ];
        assert!(!any_solo(&tracks));

        tracks[1].solo = true;
        assert!(any_solo(&tracks));
    }

    #[test]
    fn clip_not_active_before_position() {
        let audio = make_test_audio(100, 0.5);
        let clip = EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio,
            position: 100,
            source_offset: 0,
            start_marker: 0,
            duration: 50,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };
        // Requesting frames 0..50 — clip starts at 100, not active
        assert!(!clip.is_active(0, 50));
    }

    #[test]
    fn clip_active_when_overlapping() {
        let audio = make_test_audio(100, 0.5);
        let clip = EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio,
            position: 40,
            source_offset: 0,
            start_marker: 0,
            duration: 50,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        };
        // Requesting frames 30..60 — clip is at 40..90, overlaps
        assert!(clip.is_active(30, 30));
    }

    #[test]
    fn clip_loop_renders_audio_past_source() {
        let audio = make_test_audio(100, 0.5);
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 200,
            loop_enabled: true,
            loop_start: 0,
            loop_end: 100,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        // Render frames 100..108 (in looped region, past source length)
        let rendered = track.render(100, 8, 2, None);
        assert!(rendered);

        // Output should be source audio (0.5), not silence
        for (i, sample) in track.mix_buffer[..16].iter().enumerate() {
            assert!(
                (sample - 0.5).abs() < 1e-6,
                "sample {i}: expected 0.5, got {sample}"
            );
        }
    }

    #[test]
    fn clip_loop_wraps_correctly() {
        // Source: 100 frames with ascending values 0.0..0.99
        let audio = Arc::new(DecodedAudio {
            channels: vec![
                (0..100).map(|i| i as f32 / 100.0).collect(),
                (0..100).map(|i| i as f32 / 100.0).collect(),
            ],
            sample_rate: 44_100,
        });

        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: audio.clone(),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 250,
            loop_enabled: true,
            loop_start: 0,
            loop_end: 100,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        // Render all 250 frames
        let rendered = track.render(0, 250, 2, None);
        assert!(rendered);

        // frame 150 should wrap to source frame 50 (150 % 100 = 50)
        let val_150 = track.mix_buffer[150 * 2]; // left channel
        let expected_50 = audio.sample(0, 50);
        assert!(
            (val_150 - expected_50).abs() < 1e-6,
            "frame 150: expected {expected_50} (same as frame 50), got {val_150}",
        );

        // frame 200 should wrap to source frame 0 (200 % 100 = 0)
        let val_200 = track.mix_buffer[200 * 2];
        let expected_0 = audio.sample(0, 0);
        assert!(
            (val_200 - expected_0).abs() < 1e-6,
            "frame 200: expected {expected_0} (same as frame 0), got {val_200}",
        );
    }

    #[test]
    fn clip_loop_with_source_offset() {
        // Source: 100 frames ascending
        let audio = Arc::new(DecodedAudio {
            channels: vec![
                (0..100).map(|i| i as f32 / 100.0).collect(),
                (0..100).map(|i| i as f32 / 100.0).collect(),
            ],
            sample_rate: 44_100,
        });

        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: audio.clone(),
            position: 0,
            source_offset: 20,
            start_marker: 20,
            duration: 200,
            loop_enabled: true,
            loop_start: 20,
            loop_end: 100,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        let rendered = track.render(0, 200, 2, None);
        assert!(rendered);

        // First frame maps to source frame 20
        let val_0 = track.mix_buffer[0];
        assert!(
            (val_0 - audio.sample(0, 20)).abs() < 1e-6,
            "frame 0: expected source[20]={}, got {}",
            audio.sample(0, 20),
            val_0
        );

        // frame 80: source_offset + 80 = 100 which is >= loop_end (100)
        // wraps: loop_start + (100 - loop_start) % loop_len = 20 + (100 - 20) % 80 = 20 + 0 = 20
        let val_80 = track.mix_buffer[80 * 2];
        assert!(
            (val_80 - audio.sample(0, 20)).abs() < 1e-6,
            "frame 80: expected source[20]={}, got {}",
            audio.sample(0, 20),
            val_80
        );
    }

    #[test]
    fn clip_start_plays_once_before_loop_start_repeats() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![
                (0..100).map(|frame| frame as f32 / 100.0).collect(),
                (0..100).map(|frame| frame as f32 / 100.0).collect(),
            ],
            sample_rate: 44_100,
        });
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: Arc::clone(&audio),
            position: 0,
            source_offset: 0,
            start_marker: 10,
            duration: 60,
            loop_enabled: true,
            loop_start: 20,
            loop_end: 40,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        assert!(track.render(0, 40, 2, None));
        assert!((track.mix_buffer[0] - audio.sample(0, 10)).abs() < 1e-6);
        assert!((track.mix_buffer[10 * 2] - audio.sample(0, 20)).abs() < 1e-6);
        assert!((track.mix_buffer[30 * 2] - audio.sample(0, 20)).abs() < 1e-6);
    }

    #[test]
    fn clip_start_does_not_read_past_source_end_without_looping() {
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![1.0; 100], vec![1.0; 100]],
            sample_rate: 44_100,
        });
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio,
            position: 0,
            source_offset: 10,
            start_marker: 20,
            duration: 20,
            loop_enabled: false,
            loop_start: 10,
            loop_end: 30,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        assert!(track.render(0, 20, 2, None));
        assert_eq!(track.mix_buffer[9 * 2], 1.0);
        assert_eq!(track.mix_buffer[10 * 2], 0.0);
    }

    #[test]
    fn clip_no_loop_silence_past_source() {
        let audio = make_test_audio(100, 0.5);
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 200,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        // Render frames 100..108 (past source, no loop)
        let rendered = track.render(100, 8, 2, None);
        assert!(rendered); // clip is still "active" (duration=200)

        // Output should be silence since DecodedAudio returns 0.0 for out-of-bounds
        for (i, sample) in track.mix_buffer[..16].iter().enumerate() {
            assert!(
                sample.abs() < 1e-6,
                "sample {i}: expected silence, got {sample}"
            );
        }
    }

    #[test]
    fn arrangement_loop_wraps_mid_block_within_clip() {
        // Simulate the reported "double beat" bug: a clip that extends
        // past the arrangement loop end. Before the fix, the mixer
        // rendered the clip's audio past loop_end in the block that
        // straddled the boundary. With the loop-region wrap, frames
        // past loop_end are re-mapped to the start of the loop so
        // playback stays inside the bar.
        let audio = Arc::new(DecodedAudio {
            // Ramp from 0.0..1.0 so we can tell positions apart.
            channels: vec![
                (0..200).map(|i| i as f32 / 200.0).collect(),
                (0..200).map(|i| i as f32 / 200.0).collect(),
            ],
            sample_rate: 44_100,
        });
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: Arc::clone(&audio),
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 200,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });

        // Loop is [0, 100), clip extends to 200.
        // Render a block that crosses loop_end (pos=90, 20 frames -> 90..110).
        let rendered = track.render(90, 20, 2, Some((0, 100)));
        assert!(rendered);

        // Frames 0..10 (global 90..100) should read source[90..100].
        for f in 0..10 {
            let expected = (90 + f) as f32 / 200.0;
            let got = track.mix_buffer[f * 2];
            assert!(
                (got - expected).abs() < 1e-6,
                "pre-wrap frame {f}: expected {expected}, got {got}",
            );
        }
        // Frames 10..20 (global 100..110) should have wrapped to source[0..10],
        // NOT source[100..110]. This is the regression the fix prevents.
        for f in 10..20 {
            let expected = (f - 10) as f32 / 200.0;
            let got = track.mix_buffer[f * 2];
            assert!(
                (got - expected).abs() < 1e-6,
                "post-wrap frame {f}: expected source[{}]={}, got {} \
                 (would be {} without the fix)",
                f - 10,
                expected,
                got,
                (90 + f) as f32 / 200.0,
            );
        }
    }

    #[test]
    fn arrangement_loop_without_crossing_is_unchanged() {
        // When the block doesn't cross the loop boundary, behaviour
        // should be identical to rendering without a loop.
        let audio = Arc::new(DecodedAudio {
            channels: vec![
                (0..100).map(|i| i as f32 / 100.0).collect(),
                (0..100).map(|i| i as f32 / 100.0).collect(),
            ],
            sample_rate: 44_100,
        });
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio,
            position: 0,
            source_offset: 0,
            start_marker: 0,
            duration: 100,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });
        let rendered = track.render(10, 20, 2, Some((0, 100)));
        assert!(rendered);
        for f in 0..20 {
            let expected = (10 + f) as f32 / 100.0;
            let got = track.mix_buffer[f * 2];
            assert!(
                (got - expected).abs() < 1e-6,
                "frame {f}: expected {expected}, got {got}",
            );
        }
    }

    #[test]
    fn audio_past_the_arrangement_loop_plays_where_it_is() {
        // A playhead started past the loop end plays on: what it reads is
        // there, not wrapped back into the loop.
        let mut track = EngineTrack::new(TrackId::new());
        track.playback_source.push_audio_clip(EngineClip {
            gain_envelope: Default::default(),
            muted: false,
            tempo_rate: 1.0,
            follows_tempo: false,
            audition: false,
            id: ClipId::new(),
            audio: make_test_audio(64, 0.5),
            position: 200,
            source_offset: 0,
            start_marker: 0,
            duration: 64,
            loop_enabled: false,
            loop_start: 0,
            loop_end: 0,
            linear_gain: 1.0,
            fades: Default::default(),
            playback_direction: Default::default(),
            warp_markers: Default::default(),
        });
        for loop_end in [100, 200] {
            assert!(track.render(200, 8, 2, Some((0, loop_end))));
            assert_eq!(&track.mix_buffer[..16], &[0.5; 16]);
        }
    }
}
