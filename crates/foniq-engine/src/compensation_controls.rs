//! Delayed musical coordinates and automation values share the source clock.

use crate::guarded_history::GuardedHistory;
use foniq_core::automation::{AutomationLane, AutomationTarget};
use foniq_core::id::TrackId;
use foniq_dsp::compensation_delay::CompensationDelay;

/// Marks a recorded position that does not carry on from the one before it.
/// Timeline positions never reach this bit.
const BREAK: u64 = 1 << 63;
/// Marks the first frame of a recorded block: a tempo slice, when the tempo
/// is automated.
const BLOCK: u64 = 1 << 62;
/// Marks a frame recorded while playback stood still.
const STILL: u64 = 1 << 61;
const MARKS: u64 = BREAK | BLOCK | STILL;

/// A stretch of delayed output frames read from one recorded block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DelayedRun {
    /// Output frame of the current block where the stretch ends.
    pub end: usize,
    /// First position and number of positions it played; `None` where
    /// nothing was playing.
    pub played: Option<(u64, usize)>,
}

/// The position `offset` output frames into a block that covers `positions`
/// of the timeline in `frames`. The two differ under an automated tempo.
pub(crate) fn position_in_block(
    position: u64,
    offset: usize,
    positions: usize,
    frames: usize,
) -> u64 {
    if frames == 0 {
        return position;
    }
    position.saturating_add(offset as u64 * positions as u64 / frames as u64)
}

/// The timeline position each output frame of a channel played, so that a
/// delayed device reads where its audio left from.
#[derive(Debug)]
pub struct ChannelClock {
    pub track: TrackId,
    positions: GuardedHistory<u64>,
    block_start: u64,
    history_start: u64,
    /// Positions and output frames of the first block, which date what played
    /// before the history begins.
    history_rate: (u64, u64),
    /// Where the next block starts if it carries on, and whether it moves.
    next: u64,
    moving: bool,
    /// History index of the latest block that did not carry on.
    last_break: u64,
}

impl ChannelClock {
    pub fn prepare(track: TrackId, max_delay: u32, frames: usize) -> Result<Self, String> {
        if max_delay > crate::compensation::MAX_PATH_LATENCY {
            return Err("Channel clock delay exceeds the supported path budget".into());
        }
        let count =
            GuardedHistory::<u64>::required_count(max_delay, frames).map_err(str::to_owned)?;
        let positions = GuardedHistory::prepare(count).map_err(str::to_owned)?;
        Ok(Self {
            track,
            positions,
            block_start: 0,
            history_start: 0,
            history_rate: (1, 1),
            next: 0,
            moving: false,
            last_break: 0,
        })
    }
    pub fn storage_bytes(&self) -> usize {
        self.positions.storage_bytes()
    }
    pub fn clear(&mut self) {
        self.positions.clear();
        self.block_start = 0;
    }
    pub fn retain_from(&mut self, previous: &mut Self) {
        if self.positions.retain_from(&mut previous.positions) {
            self.block_start = previous.block_start;
            self.history_start = previous.history_start;
            self.history_rate = previous.history_rate;
            self.next = previous.next;
            self.moving = previous.moving;
            self.last_break = previous.last_break;
        }
    }
    /// Moves every position kept, and the one the next block carries on from,
    /// as a change of tempo moves the Clip they belong to.
    pub fn rescale(&mut self, mut moved: impl FnMut(u64) -> u64) {
        self.positions
            .map_in_place(|position| moved(position & !MARKS) | (position & MARKS));
        self.next = moved(self.next);
        self.history_start = moved(self.history_start);
    }
    /// Records a block that plays one position per output frame, or stands.
    pub fn record(&mut self, position: u64, frames: usize, advancing: bool) {
        self.record_span(position, frames, if advancing { frames } else { 0 });
    }

    /// Records a block of `frames` output frames covering `positions` of the
    /// timeline; none while the transport stands.
    pub fn record_span(&mut self, position: u64, frames: usize, positions: usize) {
        self.block_start = self.positions.written();
        if frames == 0 {
            return;
        }
        let first = self.positions.written() == 0;
        if first {
            self.history_start = position;
            self.history_rate = if positions == 0 {
                (1, 1)
            } else {
                (positions as u64, frames as u64)
            };
        }
        let moving = positions > 0;
        let carries_on = !first && position == self.next && moving == self.moving;
        if !carries_on {
            self.last_break = self.block_start;
        }
        for offset in 0..frames {
            let played = position_in_block(position, offset, positions, frames);
            let mut mark = if moving { 0 } else { STILL };
            if offset == 0 {
                mark |= BLOCK;
                if !carries_on {
                    mark |= BREAK;
                }
            }
            self.positions.push(played | mark);
        }
        self.next = position.saturating_add(positions as u64);
        self.moving = moving;
    }
    pub fn before_block(&self, delay: u32) -> Option<u64> {
        self.positions
            .before_block(delay)
            .map(|position| position & !MARKS)
    }
    pub fn has_context(&self, delay: u32, offset: usize) -> bool {
        self.recorded(delay, offset).is_some()
    }
    fn recorded(&self, delay: u32, offset: usize) -> Option<u64> {
        self.block_start
            .saturating_add(offset as u64)
            .checked_sub(delay as u64)
            .and_then(|index| self.positions.get(index))
    }
    /// Where the run of frames from `offset` stops carrying on: a loop wrap,
    /// a seek, the transport starting or stopping, or the history's start.
    pub fn segment_end(&self, delay: u32, offset: usize, limit: usize) -> usize {
        let valid = self.has_context(delay, offset);
        let mut end = offset + 1;
        while end < limit {
            match self.recorded(delay, end) {
                Some(position) if valid && position & BREAK == 0 => end += 1,
                None if !valid => end += 1,
                _ => break,
            }
        }
        end
    }

    /// Where the recorded block holding `offset` stops, at most `limit`.
    pub fn block_end(&self, delay: u32, offset: usize, limit: usize) -> usize {
        let valid = self.has_context(delay, offset);
        let mut end = offset + 1;
        while end < limit {
            match self.recorded(delay, end) {
                Some(position) if valid && position & BLOCK == 0 => end += 1,
                None if !valid => end += 1,
                _ => break,
            }
        }
        end
    }

    /// What the delayed frames from `offset` played, up to the end of their
    /// recorded block. `rate` is the current block's positions and frames,
    /// used where a run of one frame leaves its own rate unknown.
    pub(crate) fn delayed_run(
        &self,
        delay: u32,
        offset: usize,
        frames: usize,
        rate: (usize, usize),
    ) -> DelayedRun {
        let end = self.block_end(delay, offset, frames);
        let first = self.recorded(delay, offset);
        let Some(first) = first.filter(|first| first & STILL == 0) else {
            return DelayedRun { end, played: None };
        };
        let start = first & !MARKS;
        let length = end - offset;
        let next = self
            .recorded(delay, end)
            .filter(|next| next & (BREAK | STILL) == 0)
            .map(|next| (next & !MARKS).saturating_sub(start) as usize);
        let positions =
            next.unwrap_or_else(
                || match self.recorded(delay, end - 1).filter(|_| length > 1) {
                    Some(last) => {
                        let span = (last & !MARKS).saturating_sub(start) as usize;
                        (span * length + (length - 1) / 2) / (length - 1)
                    }
                    None => rate.0 / rate.1.max(1),
                },
            );
        DelayedRun {
            end,
            played: Some((start, positions.max(1))),
        }
    }

    pub fn position(&self, delay: u32, offset: usize) -> u64 {
        // Empty command-drain callbacks have no current audio coordinate.
        if delay == 0 && offset == 0 && self.positions.written() == self.block_start {
            return 0;
        }
        let source = self.block_start.saturating_add(offset as u64);
        if source < delay as u64 {
            // Later blocks and loop wraps cannot rebase the origin used before
            // the first delayed source sample becomes resident.
            let (positions, frames) = self.history_rate;
            let before = (delay as u64 - source) * positions / frames;
            return self.history_start.saturating_sub(before);
        }
        let index = source - delay as u64;
        let position = self.positions.get(index);
        debug_assert!(
            position.is_some(),
            "Channel clock exceeded its prepared retained history"
        );
        position.map_or(self.history_start, |position| position & !MARKS)
    }
}

#[derive(Debug)]
pub struct PreparedAutomationControl {
    pub track: TrackId,
    pub target: AutomationTarget,
    pub node: usize,
    delay: CompensationDelay,
    pub values: Vec<f32>,
}

impl PreparedAutomationControl {
    pub fn prepare(
        track: TrackId,
        target: AutomationTarget,
        node: usize,
        delay: u32,
        frames: usize,
        budget: usize,
    ) -> Result<Self, String> {
        if Self::required_samples(delay, frames)? > budget {
            return Err("Automation history exceeds the preparation storage budget".into());
        }
        let mut line = CompensationDelay::prepare(delay, 1, budget)
            .map_err(|error| format!("Automation history preparation failed: {error:?}"))?;
        line.fill_history(f32::NAN);
        Ok(Self {
            track,
            target,
            node,
            delay: line,
            values: vec![f32::NAN; frames],
        })
    }
    pub fn required_samples(delay: u32, frames: usize) -> Result<usize, String> {
        let samples = CompensationDelay::required_samples(delay, 1)
            .map_err(|error| format!("Automation storage size failed: {error:?}"))?;
        samples
            .checked_add(frames)
            .ok_or_else(|| "Automation storage size overflow".into())
    }

    pub fn storage_samples(&self) -> usize {
        self.delay.storage_samples() + self.values.len()
    }
    pub fn clear(&mut self) {
        self.delay.fill_history(f32::NAN);
    }
    pub fn retain_from(&mut self, previous: &mut Self) {
        if self.delay.storage_samples() == previous.delay.storage_samples() {
            self.delay.retain_from(&mut previous.delay);
        } else {
            // Missing control history means no lane value, never numeric zero.
            self.clear();
        }
    }
    pub fn render(
        &mut self,
        lanes: &[AutomationLane],
        position: u64,
        frames: usize,
        samples_per_beat: f64,
        advancing: bool,
    ) {
        let positions = if advancing { frames } else { 0 };
        self.render_span(lanes, position, frames, samples_per_beat, positions);
    }
    /// The lane's values over a block covering `positions` of the timeline.
    pub fn render_span(
        &mut self,
        lanes: &[AutomationLane],
        position: u64,
        frames: usize,
        samples_per_beat: f64,
        positions: usize,
    ) {
        let lane = lanes.iter().find(|lane| lane.target == self.target);
        for (frame, value) in self.values[..frames].iter_mut().enumerate() {
            let musical = position_in_block(position, frame, positions, frames);
            *value = lane
                .and_then(|lane| lane.value_at(musical as f64 / samples_per_beat))
                .unwrap_or(f32::NAN);
        }
        self.delay.process(&mut self.values[..frames]);
    }
}

#[cfg(test)]
#[path = "compensation_controls_tests.rs"]
mod tests;

pub fn automation_stage(target: AutomationTarget) -> foniq_core::routing::NodeStage {
    use foniq_core::routing::NodeStage;
    match target {
        AutomationTarget::EffectParam { effect_id, .. }
        | AutomationTarget::PluginParam {
            effect_id: Some(effect_id),
            ..
        } => NodeStage::Effect(effect_id),
        AutomationTarget::InstrumentParam { .. }
        | AutomationTarget::PluginParam {
            effect_id: None, ..
        }
        | AutomationTarget::TrackSwingOffset => NodeStage::Source,
        AutomationTarget::TrackGain
        | AutomationTarget::TrackPan
        | AutomationTarget::TrackMute
        | AutomationTarget::Send { .. }
        | AutomationTarget::Tempo => NodeStage::AfterFader,
    }
}
