use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::InstrumentKind;
use foniq_core::perform::{SwingAmount, SwingOffset};
use foniq_instruments::Instrument;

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
#[cfg(test)]
mod live_notes_tests;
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
    Clips,
}

const MUTE_RAMP_FRAMES: u32 = 64;
/// The most keys of one block a track places at their frames; one more is
/// played at once.
pub(crate) const LIVE_BLOCK_NOTES: usize = 64;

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
    pub(crate) launcher_source: Box<PreparedPlaybackSource>,
    pub(crate) empty_launcher_source: Box<PreparedPlaybackSource>,
    pub(crate) active_clip: Option<crate::playback_source::ActiveClipPlayback>,
    pub(crate) queued_clip: Option<crate::playback_source::QueuedClipPlayback>,
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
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
    /// The wheels and aftertouch the clips have last given the instrument.
    pub(crate) written_controllers: [foniq_core::midi_expression::MidiExpression; 3],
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
    /// The hardware port and channel this track's notes also go to.
    pub(crate) midi_output: Option<foniq_core::track::TrackMidiOutput>,
    /// The notes of this block bound for hardware, waiting for the engine to
    /// write them out. Fixed capacity: a full buffer drops, never grows.
    pub(crate) hardware_notes: Vec<foniq_core::note_output::BlockNote>,
    /// Pitches the hardware has been told to hold.
    pub(crate) hardware_held: u128,
    /// The playhead jumped or stopped: what the hardware holds is to end.
    pub(crate) hardware_release_pending: bool,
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
    /// The keys of a hardware keyboard, placed at the frame they came at.
    pub(crate) live_notes: RoutedNotes<u64>,
    /// The keys waiting for the block that renders them.
    pub(crate) live_incoming: Vec<foniq_core::note_output::BlockNote>,
    /// The chain stopped on an internal error while rendering apart: it
    /// stays silent until its instrument is replaced.
    pub(crate) chain_failed: bool,
    /// The interface has not been told yet.
    pub(crate) chain_failure_unreported: bool,
}

impl EngineTrack {
    pub(crate) fn effective_swing(&self, project_swing: SwingAmount) -> SwingAmount {
        project_swing.effective(self.automation_swing_offset.or(self.swing_offset))
    }

    /// Renders an instrument while the transport is stopped: routed and
    /// auditioned notes only.
    pub(crate) fn render_instrument_idle(&mut self, frames: usize, channels: usize) -> bool {
        if self.instrument.is_none() {
            return false;
        }
        let buf_size = frames * channels;
        self.ensure_buffer(buf_size);
        self.mix_buffer[..buf_size].fill(0.0);
        let Some(batch) = self.instrument.as_ref().map(|i| i.supports_batch_render()) else {
            return false;
        };
        if batch {
            let Some(instrument) = self.instrument.as_mut() else {
                return false;
            };
            self.routed_notes.schedule(instrument.as_mut());
            self.audition_notes.schedule(instrument.as_mut());
            self.live_notes.schedule(instrument.as_mut());
            instrument.render(&mut self.mix_buffer[..buf_size], channels);
        } else {
            // The instrument renders whole spans from one routed or
            // auditioned note to the next, each note on its frame, rather
            // than one call per frame (`docs/BUGS.md`, stopped load).
            let (mut routed, mut auditioned, mut live) = (0, 0, 0);
            let mut frame = 0;
            while frame < frames {
                let Some(instrument) = self.instrument.as_mut() else {
                    return false;
                };
                self.routed_notes
                    .play_due(frame as u32, &mut routed, instrument.as_mut());
                self.audition_notes
                    .play_due(frame as u32, &mut auditioned, instrument.as_mut());
                self.live_notes
                    .play_due(frame as u32, &mut live, instrument.as_mut());
                let next = [
                    self.routed_notes.due_after(routed),
                    self.audition_notes.due_after(auditioned),
                    self.live_notes.due_after(live),
                ]
                .into_iter()
                .flatten()
                .map(|due| due as usize)
                .filter(|&due| due > frame)
                .min()
                .unwrap_or(frames)
                .min(frames);
                instrument.render(
                    &mut self.mix_buffer[frame * channels..next * channels],
                    channels,
                );
                frame = next;
            }
        }
        self.mix_buffer[..buf_size].iter().any(|&s| s != 0.0)
    }

    pub(crate) fn render_instrument(&mut self, context: InstrumentRenderContext<'_>) -> bool {
        let InstrumentRenderContext {
            pos,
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

        let Some(batch) = self.instrument.as_ref().map(|i| i.supports_batch_render()) else {
            return false;
        };
        let swing = self.effective_swing(project_swing);
        let block = InstrumentRenderBlock {
            pos,
            frames,
            positions,
            channels,
            samples_per_beat: spb,
            swing,
        };

        if batch {
            self.render_instrument_batch(block)
        } else {
            self.render_instrument_per_frame(block)
        }
    }

    /// Batch render path: pre-collect all timed MIDI events, send them with
    /// frame offsets, then call `render()` once for the entire buffer.
    /// Used for external plugins (CLAP/VST3) that process efficiently in
    /// larger blocks.
    fn render_instrument_batch(&mut self, block: InstrumentRenderBlock) -> bool {
        let InstrumentRenderBlock {
            pos,
            frames,
            positions,
            channels,
            samples_per_beat: spb,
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
        self.mirror_hardware_notes();

        // Send all events with timing, then render the whole buffer at once
        let Some(instrument) = self.instrument.as_mut() else {
            return false;
        };
        self.routed_notes.schedule(instrument.as_mut());
        self.audition_notes.schedule(instrument.as_mut());
        self.live_notes.schedule(instrument.as_mut());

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
    fn render_instrument_per_frame(&mut self, block: InstrumentRenderBlock) -> bool {
        let InstrumentRenderBlock {
            pos,
            frames,
            positions,
            channels,
            samples_per_beat: spb,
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
        self.mirror_hardware_notes();
        let mut note_on_index = 0;
        let mut note_off_index = 0;
        let mut routed = 0;
        let mut auditioned = 0;
        let mut live = 0;
        // Between two notes the instrument renders the whole span in one
        // call, exactly as frame by frame (`every_built_in_instrument_sounds_
        // the_same_in_spans_as_frame_by_frame`).
        let mut frame = 0;
        while frame < frames {
            let Some(instrument) = self.instrument.as_mut() else {
                return false;
            };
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
            self.routed_notes
                .play_due(frame as u32, &mut routed, instrument.as_mut());
            self.audition_notes
                .play_due(frame as u32, &mut auditioned, instrument.as_mut());
            self.live_notes
                .play_due(frame as u32, &mut live, instrument.as_mut());

            // Up to the next event still to play; one waiting on a frame
            // already past is never played, as frame by frame.
            let next = [
                self.timed_note_offs
                    .get(note_off_index)
                    .map(|event| event.0),
                self.timed_note_ons.get(note_on_index).map(|event| event.0),
                self.routed_notes.due_after(routed),
                self.audition_notes.due_after(auditioned),
                self.live_notes.due_after(live),
            ]
            .into_iter()
            .flatten()
            .map(|due| due as usize)
            .filter(|&due| due > frame)
            .min()
            .unwrap_or(frames)
            .min(frames);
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

    /// Copies this block's note edges, as they were placed, for the hardware
    /// port of the track. Edges in order of frame, a release before a strike
    /// on the same frame.
    pub(crate) fn mirror_hardware_notes(&mut self) {
        use foniq_core::note_output::BlockNote;
        if self.midi_output.is_none() {
            return;
        }
        let room = foniq_core::note_output::NoteOutput::CAPACITY;
        for &(frame, pitch) in &self.timed_note_offs {
            if self.hardware_notes.len() < room {
                self.hardware_notes.push(BlockNote::off(frame, pitch));
            }
        }
        for &(frame, pitch, velocity, _) in &self.timed_note_ons {
            if self.hardware_notes.len() < room {
                self.hardware_notes.push(BlockNote::on(frame, pitch, velocity));
            }
        }
    }

    /// One note edge bound for the hardware port, when the track has one.
    pub(crate) fn push_hardware_note(&mut self, note: foniq_core::note_output::BlockNote) {
        if self.midi_output.is_some()
            && self.hardware_notes.len() < foniq_core::note_output::NoteOutput::CAPACITY
        {
            self.hardware_notes.push(note);
        }
    }

    /// A track with no instrument still plays its note clips to hardware.
    pub(crate) fn render_hardware_notes_only(&mut self, context: InstrumentRenderContext<'_>) {
        if self.midi_output.is_none() {
            return;
        }
        let InstrumentRenderContext {
            pos,
            frames,
            positions,
            tempo_map,
            project_swing,
            loop_pass,
            ..
        } = context;
        let spb = tempo_map.samples_per_beat();
        if spb <= 0.0 {
            return;
        }
        for clip in &self.playback_source.note_clips {
            clip.set_loop_pass(loop_pass);
        }
        let swing = self.effective_swing(project_swing);
        self.timed_note_ons.clear();
        self.timed_note_offs.clear();
        self.collect_source_note_events(pos, positions, spb, swing);
        self.place_notes_in_frames(positions, frames);
        self.mirror_hardware_notes();
        self.timed_note_ons.clear();
        self.timed_note_offs.clear();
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
        let written = self.controllers_under(pos as f64 / samples_per_beat);
        self.write_controllers(written);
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

    /// Queues a key that came `frame` frames into the block; `false` when
    /// the block holds as many as it can, which the caller plays at once.
    pub(crate) fn queue_live_note(&mut self, note: foniq_core::note_output::BlockNote) -> bool {
        if self.live_incoming.len() >= self.live_incoming.capacity() {
            return false;
        }
        self.live_incoming.push(note);
        true
    }

    /// Makes the queued keys this block's, at their frames.
    pub(crate) fn admit_live_notes(&mut self, frames: u32) {
        self.live_notes
            .admit(Some(self.note_epoch), &self.live_incoming, frames);
        self.live_incoming.clear();
    }

    /// The keys still waiting are dropped and the ones sounding are let go:
    /// a track that did not render this block must not play them late.
    pub(crate) fn forget_live_notes(&mut self) {
        self.live_incoming.clear();
        self.live_notes.release();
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
    /// what the track remembers of held and routed notes forgotten.
    /// A plugin left a note on by mistake hears its release too.
    pub(crate) fn release_every_note(&mut self) {
        self.reset_groove_latches();
        self.pickup_launch_notes = false;
        self.active_notes = 0;
        self.live_held = 0;
        self.live_owned = 0;
        self.note_owners = [None; 128];
        self.routed_notes.release();
        self.forget_live_notes();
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
        // A new instrument is at rest: the clip's wheels are given again.
        self.written_controllers = foniq_core::midi_expression::MidiExpression::AT_REST;
        self.instrument.replace(instrument)
    }

    pub(crate) fn take_instrument(&mut self) -> Option<Box<dyn Instrument>> {
        self.note_epoch += 1;
        self.instrument.take()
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
#[path = "mixer_tests.rs"]
mod tests;
