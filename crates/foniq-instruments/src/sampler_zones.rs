//! The zones of a multisample: each a sample of its own, played on the keys
//! and velocities it covers, tuned from its own root note.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;

use crate::sampler_voice::Region;

/// The most zones a sampler holds beside its main sample. Room for them is
/// reserved when the sampler is made, so adding one never allocates.
pub const MAX_ZONES: usize = 96;

/// Where a zone plays and what pitch its sample is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SampleZoneSpec {
    /// The key at which the sample sounds as recorded.
    pub root: u8,
    pub key_low: u8,
    pub key_high: u8,
    pub velocity_low: u8,
    pub velocity_high: u8,
}

impl SampleZoneSpec {
    /// The spec with its ends in order and in MIDI range.
    pub fn clamped(self) -> Self {
        let (key_low, key_high) = ordered(self.key_low, self.key_high, 0);
        let (velocity_low, velocity_high) = ordered(self.velocity_low, self.velocity_high, 1);
        Self {
            root: self.root.min(127),
            key_low,
            key_high,
            velocity_low,
            velocity_high,
        }
    }

    pub fn contains(&self, pitch: u8, velocity: u8) -> bool {
        (self.key_low..=self.key_high).contains(&pitch)
            && (self.velocity_low..=self.velocity_high).contains(&velocity)
    }
}

fn ordered(a: u8, b: u8, least: u8) -> (u8, u8) {
    let (a, b) = (a.clamp(least, 127), b.clamp(least, 127));
    (a.min(b), a.max(b))
}

pub(crate) struct Zone {
    pub audio: Arc<DecodedAudio>,
    pub name: String,
    pub spec: SampleZoneSpec,
    /// Worked out on each edit of the trim and loop controls.
    pub region: Option<Region>,
}
