//! Bounded selected-insert sample delivery, independent of whole-channel spectra.

use foniq_core::id::{EffectId, TrackId};
use rtrb::{Consumer, Producer, RingBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectSpectrumPosition {
    Input,
    Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectSpectrumTarget {
    pub track_id: TrackId,
    pub effect_id: EffectId,
    pub position: EffectSpectrumPosition,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectSpectrumSample {
    pub generation: u64,
    pub value: f32,
}

/// One listener of a tap: what it watches and the ring it delivers to.
struct Listener {
    target: Option<EffectSpectrumTarget>,
    producer: Producer<EffectSpectrumSample>,
}

/// The number of listeners a tap serves at once: one per kind of analyser
/// card (an EQ and a Parametric EQ on the same track each see their own).
pub(crate) const LISTENERS: usize = 2;

pub(crate) struct EffectSpectrumTap {
    listeners: [Listener; LISTENERS],
    /// Deliver (L - R) / 2 instead of the mono sum: what a stereo widener
    /// changes, and what the sum cancels.
    side: bool,
}

impl EffectSpectrumTap {
    pub(crate) fn new(
        capacity: usize,
    ) -> (Self, [Consumer<EffectSpectrumSample>; LISTENERS]) {
        Self::with_side(capacity, false)
    }

    /// A tap that delivers the side signal, (L - R) / 2.
    pub(crate) fn new_side(
        capacity: usize,
    ) -> (Self, [Consumer<EffectSpectrumSample>; LISTENERS]) {
        Self::with_side(capacity, true)
    }

    fn with_side(
        capacity: usize,
        side: bool,
    ) -> (Self, [Consumer<EffectSpectrumSample>; LISTENERS]) {
        let (first, first_rx) = RingBuffer::new(capacity);
        let (second, second_rx) = RingBuffer::new(capacity);
        let listener = |producer| Listener {
            target: None,
            producer,
        };
        (
            Self {
                listeners: [listener(first), listener(second)],
                side,
            },
            [first_rx, second_rx],
        )
    }

    /// Whether the interface watches a device of `track`.
    pub(crate) fn watches(&self, track: TrackId) -> bool {
        self.listeners
            .iter()
            .any(|l| l.target.is_some_and(|target| target.track_id == track))
    }

    /// Point the first listener at `target`.
    pub(crate) fn select(&mut self, target: Option<EffectSpectrumTarget>) {
        self.select_listener(0, target);
    }

    /// Point listener `index` at `target`; an index past the last is ignored.
    pub(crate) fn select_listener(&mut self, index: usize, target: Option<EffectSpectrumTarget>) {
        if let Some(listener) = self.listeners.get_mut(index) {
            listener.target = target;
        }
    }

    pub(crate) fn observe(
        &mut self,
        track_id: TrackId,
        effect_id: EffectId,
        position: EffectSpectrumPosition,
        samples: &[f32],
        channels: usize,
    ) {
        if channels == 0 {
            return;
        }
        let side = self.side;
        for listener in &mut self.listeners {
            let Some(target) = listener.target.filter(|target| {
                target.track_id == track_id
                    && target.effect_id == effect_id
                    && target.position == position
            }) else {
                continue;
            };
            for frame in samples.chunks_exact(channels) {
                let value = if channels > 1 {
                    if side {
                        (frame[0] - frame[1]) * 0.5
                    } else {
                        (frame[0] + frame[1]) * 0.5
                    }
                } else if side {
                    0.0
                } else {
                    frame[0]
                };
                if listener
                    .producer
                    .push(EffectSpectrumSample {
                        generation: target.generation,
                        value,
                    })
                    .is_err()
                {
                    // A blocked analyser must never back-pressure the audible path.
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod listener_tests {
    use super::*;

    fn target(effect_id: EffectId, track_id: TrackId, generation: u64) -> EffectSpectrumTarget {
        EffectSpectrumTarget {
            track_id,
            effect_id,
            position: EffectSpectrumPosition::Output,
            generation,
        }
    }

    #[test]
    fn two_listeners_on_one_track_each_get_their_own_effect() {
        let (mut tap, [mut first, mut second]) = EffectSpectrumTap::new(64);
        let track = TrackId::new();
        let (a, b) = (EffectId::new(), EffectId::new());
        tap.select_listener(0, Some(target(a, track, 1)));
        tap.select_listener(1, Some(target(b, track, 2)));
        assert!(tap.watches(track));
        tap.observe(track, a, EffectSpectrumPosition::Output, &[0.5, 0.5], 2);
        tap.observe(track, b, EffectSpectrumPosition::Output, &[0.25, 0.25], 2);
        let one = first.pop().unwrap();
        let two = second.pop().unwrap();
        assert_eq!((one.generation, one.value), (1, 0.5));
        assert_eq!((two.generation, two.value), (2, 0.25));
        assert!(first.pop().is_err() && second.pop().is_err());
    }
}
