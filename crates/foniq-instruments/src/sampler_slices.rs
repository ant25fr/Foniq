//! Slicing a sample: where its attacks are, and which part of it each note
//! plays. The analysis allocates and runs off the audio thread; what it finds
//! is a fixed-size map the sampler copies.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::onset::{detect_onsets, TransientSensitivity};

/// The most slices a sample is cut into.
pub const MAX_SLICES: usize = 64;

/// What `param::SLICE_MODE` chooses.
pub mod slice_mode {
    pub const OFF: usize = 0;
    /// Cut at the sample's attacks.
    pub const TRANSIENT: usize = 1;
    /// Cut into equal parts.
    pub const REGION: usize = 2;
}

/// The analysis keeps quiet attacks too; the sensitivity control picks
/// among them without analysing again.
const ANALYSIS_SENSITIVITY: u8 = 75;
/// An attack is as strong as the peak this long after it.
const STRENGTH_SECONDS: f64 = 0.035;

/// The attacks of one sample, in order.
#[derive(Clone, Copy, Debug)]
pub struct SliceMap {
    /// The length of the sample analysed, so a map never cuts another one.
    frames: u64,
    len: u8,
    starts: [u32; MAX_SLICES],
    /// Each attack's peak against the sample's, in 255ths.
    strengths: [u8; MAX_SLICES],
}

impl Default for SliceMap {
    fn default() -> Self {
        Self {
            frames: 0,
            len: 0,
            starts: [0; MAX_SLICES],
            strengths: [0; MAX_SLICES],
        }
    }
}

impl SliceMap {
    /// Finds the attacks of `audio`. Allocates: not for the audio thread.
    pub fn analyse(audio: &DecodedAudio) -> Self {
        let sensitivity = TransientSensitivity::new(ANALYSIS_SENSITIVITY);
        let onsets = detect_onsets(audio, sensitivity);
        let window = (f64::from(audio.sample_rate) * STRENGTH_SECONDS) as usize;
        let peak = |from: usize, to: usize| {
            audio
                .channels
                .iter()
                .filter_map(|channel| channel.get(from..to.min(channel.len())))
                .flatten()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
        };
        let loudest = peak(0, audio.num_frames()).max(f32::MIN_POSITIVE);
        let attacks = onsets.iter().filter_map(|&onset| {
            let start = u32::try_from(onset).ok()?;
            let from = start as usize;
            let strength = peak(from, from.saturating_add(window)) / loudest;
            Some((start, (strength * 255.0) as u8))
        });
        Self::from_attacks(audio.num_frames() as u64, attacks.collect())
    }

    /// The strongest `MAX_SLICES` of `attacks`, in the order they play.
    fn from_attacks(frames: u64, mut attacks: Vec<(u32, u8)>) -> Self {
        attacks.sort_by_key(|&(start, strength)| (std::cmp::Reverse(strength), start));
        attacks.truncate(MAX_SLICES);
        attacks.sort_by_key(|&(start, _)| start);
        let mut map = Self {
            frames,
            ..Self::default()
        };
        for (slot, (start, strength)) in attacks.into_iter().enumerate() {
            map.starts[slot] = start;
            map.strengths[slot] = strength;
            map.len += 1;
        }
        map
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The attacks a sensitivity of 0 to 1 keeps: only the loudest at 0, all
    /// of them at 1.
    fn kept(&self, sensitivity: f32) -> impl Iterator<Item = u32> + '_ {
        let quiet = 1.0 - sensitivity.clamp(0.0, 1.0);
        let floor = (quiet * quiet * 255.0) as u8;
        (0..usize::from(self.len).min(MAX_SLICES))
            .filter(move |&slot| self.strengths[slot] >= floor)
            .map(move |slot| self.starts[slot])
    }
}

/// Cuts placed by hand, as shares of the sample, in order.
#[derive(Clone, Copy, Debug)]
pub struct ManualCuts {
    len: u8,
    at: [f32; MAX_SLICES - 1],
}

impl ManualCuts {
    /// The cuts of `points` that lie inside the sample, sorted. The ones
    /// past `MAX_SLICES` are left out.
    pub fn new(points: &[f32]) -> Self {
        let mut cuts = Self {
            len: 0,
            at: [0.0; MAX_SLICES - 1],
        };
        for &point in points {
            if usize::from(cuts.len) < cuts.at.len() && point > 0.0 && point < 1.0 {
                cuts.at[usize::from(cuts.len)] = point;
                cuts.len += 1;
            }
        }
        cuts.at[..usize::from(cuts.len)].sort_unstable_by(f32::total_cmp);
        cuts
    }

    pub fn points(&self) -> &[f32] {
        &self.at[..usize::from(self.len)]
    }
}

/// The most read heads shown at once.
pub const MAX_PLAYHEADS: usize = 32;

/// Where a sampler is reading its main sample, for the display: each place
/// as a share of the sample, with how much it is heard from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playheads {
    len: u8,
    heads: [(f32, f32); MAX_PLAYHEADS],
}

impl Playheads {
    /// Adds a head; the ones past `MAX_PLAYHEADS` are left out.
    pub fn push(&mut self, at: f32, level: f32) {
        if usize::from(self.len) < MAX_PLAYHEADS && (0.0..=1.0).contains(&at) {
            self.heads[usize::from(self.len)] = (at, level.clamp(0.0, 1.0));
            self.len += 1;
        }
    }

    pub fn get(&self) -> &[(f32, f32)] {
        &self.heads[..usize::from(self.len)]
    }
}

/// Where each slice of `start..end`, in source frames, begins and ends.
#[derive(Clone, Copy, Debug)]
pub struct Cuts {
    /// Slice `n` runs from `edges[n]` to `edges[n + 1]`.
    edges: [f64; MAX_SLICES + 1],
    len: usize,
}

impl Cuts {
    pub const NONE: Self = Self {
        edges: [0.0; MAX_SLICES + 1],
        len: 0,
    };

    /// `count` equal parts.
    pub fn equal(start: f64, end: f64, count: usize) -> Self {
        let count = count.clamp(1, MAX_SLICES);
        let mut cuts = Self::NONE;
        if end - start < 1.0 {
            return cuts;
        }
        let part = (end - start) / count as f64;
        for (n, edge) in cuts.edges.iter_mut().enumerate().take(count) {
            *edge = start + part * n as f64;
        }
        cuts.edges[count] = end;
        cuts.len = count;
        cuts
    }

    /// From the start, and from every attack kept inside `start..end`.
    pub fn at_attacks(start: f64, end: f64, map: &SliceMap, sensitivity: f32) -> Self {
        Self::at_points(start, end, map.kept(sensitivity).map(f64::from))
    }

    /// From the start, and from every cut placed by hand inside `start..end`
    /// of a sample `frames` long.
    pub fn manual(start: f64, end: f64, frames: f64, placed: &ManualCuts) -> Self {
        let points = placed.points().iter();
        Self::at_points(start, end, points.map(|&at| f64::from(at) * frames))
    }

    /// Cuts at the start and at each of `points`, which come in order.
    fn at_points(start: f64, end: f64, points: impl Iterator<Item = f64>) -> Self {
        let mut cuts = Self::NONE;
        if end - start < 1.0 {
            return cuts;
        }
        cuts.edges[0] = start;
        cuts.len = 1;
        for attack in points {
            // A cut a frame from another would make a slice of nothing.
            if cuts.len < MAX_SLICES
                && attack - cuts.edges[cuts.len - 1] >= 2.0
                && end - attack >= 2.0
            {
                cuts.edges[cuts.len] = attack;
                cuts.len += 1;
            }
        }
        cuts.edges[cuts.len] = end;
        cuts
    }

    /// The same slices with each cut on a zero crossing of `audio`.
    pub fn snapped(mut self, audio: &DecodedAudio) -> Self {
        for n in 0..=self.len {
            let at = crate::sampler_zero::snap(audio, self.edges[n]);
            // Cuts that would meet or pass each other stay a frame apart.
            let floor = if n == 0 { at } else { self.edges[n - 1] + 1.0 };
            self.edges[n] = at.max(floor).min(self.edges[self.len].max(floor));
        }
        self
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, slice: usize) -> Option<(f64, f64)> {
        (slice < self.len).then(|| (self.edges[slice], self.edges[slice + 1]))
    }
}

#[cfg(test)]
#[path = "sampler_slices_tests.rs"]
mod tests;
