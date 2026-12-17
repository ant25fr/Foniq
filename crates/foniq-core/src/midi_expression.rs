//! The performance gestures a keyboard sends besides its keys, as hosted
//! plugins take them: the pitch wheel, the modulation wheel and channel
//! aftertouch. Built-in instruments read the same gestures as a bend in
//! semitones and a vibrato amount instead.

use crate::clip_timeline::BeatClipTimeline;

/// The modulation wheel's controller number.
pub const MODULATION_WHEEL_CC: u8 = 1;

/// One gesture, with MIDI's own resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MidiExpression {
    /// The pitch wheel, -8192..=8191 with 0 at rest.
    PitchBend(i16),
    /// The modulation wheel (CC 1), 0..=127.
    ModWheel(u8),
    /// Channel aftertouch, 0..=127.
    Pressure(u8),
}

impl MidiExpression {
    /// Every gesture at rest, as Panic leaves them.
    pub const AT_REST: [MidiExpression; 3] = [
        MidiExpression::PitchBend(0),
        MidiExpression::ModWheel(0),
        MidiExpression::Pressure(0),
    ];

    /// The gesture with its value brought into MIDI's range.
    pub fn clamped(self) -> Self {
        match self {
            Self::PitchBend(value) => Self::PitchBend(value.clamp(-8192, 8191)),
            Self::ModWheel(value) => Self::ModWheel(value.min(127)),
            Self::Pressure(value) => Self::Pressure(value.min(127)),
        }
    }

    /// The channel message on channel 1: status and two data bytes (the
    /// second unused by aftertouch, and zero).
    pub fn bytes(self) -> [u8; 3] {
        match self.clamped() {
            Self::PitchBend(value) => {
                let raw = (i32::from(value) + 8192) as u16;
                [0xE0, (raw & 0x7F) as u8, (raw >> 7) as u8]
            }
            Self::ModWheel(value) => [0xB0, MODULATION_WHEEL_CC, value],
            Self::Pressure(value) => [0xD0, value, 0],
        }
    }

    /// The gesture a channel message carries, if it is one of the three.
    pub fn from_bytes(bytes: [u8; 3]) -> Option<Self> {
        let [status, first, second] = bytes;
        if first & 0x80 != 0 || second & 0x80 != 0 {
            return None;
        }
        match status & 0xF0 {
            0xE0 => Some(Self::PitchBend(
                (i16::from(second) << 7 | i16::from(first)) - 8192,
            )),
            0xB0 if first == MODULATION_WHEEL_CC => Some(Self::ModWheel(second)),
            0xD0 => Some(Self::Pressure(first)),
            _ => None,
        }
    }

    /// The value from 0 to 1, as a VST3 parameter mapped to the gesture
    /// takes it (the wheel's rest is in the middle).
    pub fn normalized(self) -> f64 {
        match self.clamped() {
            Self::PitchBend(value) => (f64::from(value) + 8192.0) / 16383.0,
            Self::ModWheel(value) | Self::Pressure(value) => f64::from(value) / 127.0,
        }
    }

    /// Which of the three gestures, as an index from 0 to 2.
    pub fn slot(self) -> usize {
        match self {
            Self::PitchBend(_) => 0,
            Self::ModWheel(_) => 1,
            Self::Pressure(_) => 2,
        }
    }
}

/// A gesture written in a note clip, on the same beats as its notes.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ControllerEvent {
    pub beat: f64,
    pub expression: MidiExpression,
}

/// Puts gathered gestures in beat order, a gesture let go before the one
/// taken up on the same beat.
pub fn sort_controllers(events: &mut [ControllerEvent]) {
    events.sort_by(|a, b| {
        let taken = |event: &ControllerEvent| {
            event.expression != MidiExpression::AT_REST[event.expression.slot()]
        };
        a.beat.total_cmp(&b.beat).then(taken(a).cmp(&taken(b)))
    });
}

/// Where each gesture stands at `beat`: the last one written at or before
/// it, rest before the first. `events` are in beat order.
pub fn controllers_at(events: &[ControllerEvent], beat: f64) -> [MidiExpression; 3] {
    let mut found = MidiExpression::AT_REST;
    let mut left = [true; 3];
    let past = events.partition_point(|event| event.beat <= beat);
    for event in events[..past].iter().rev() {
        let slot = event.expression.slot();
        if std::mem::take(&mut left[slot]) {
            found[slot] = event.expression.clamped();
            if left == [false; 3] {
                break;
            }
        }
    }
    found
}

/// The gestures a clip plays over `[from, to)` of its own time, loop passes
/// written out and counted from `from`.
pub fn played_controllers(
    events: &[ControllerEvent],
    timeline: BeatClipTimeline,
    loop_start: Option<f64>,
    from: f64,
    to: f64,
) -> Vec<ControllerEvent> {
    if events.is_empty() {
        return Vec::new();
    }
    // Where what is held can change: each written gesture as it plays, and
    // each turn of the loop.
    let mut times: Vec<f64> = std::iter::once(from)
        .chain(
            events
                .iter()
                .map(|event| event.beat)
                .chain(loop_start)
                .flat_map(|beat| timeline.occurrences_of(beat))
                .filter(|at| *at > from && *at < to),
        )
        .collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let mut held = MidiExpression::AT_REST;
    let mut played = Vec::new();
    for at in times {
        // Past the rounding of the loop's arithmetic.
        let now = controllers_at(events, timeline.source_at(at + 1e-9) + 1e-9);
        for (now, held) in now.into_iter().zip(&mut held) {
            if now != *held {
                *held = now;
                played.push(ControllerEvent {
                    beat: at - from,
                    expression: now,
                });
            }
        }
    }
    played
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gesture_holds_until_the_next_and_follows_a_cut() {
        let at = |beat, expression| ControllerEvent { beat, expression };
        let events = [
            at(1.0, MidiExpression::ModWheel(90)),
            at(2.0, MidiExpression::PitchBend(4000)),
            at(3.0, MidiExpression::ModWheel(10)),
        ];
        assert_eq!(controllers_at(&events, 0.5), MidiExpression::AT_REST);
        assert_eq!(
            controllers_at(&events, 2.5),
            [
                MidiExpression::PitchBend(4000),
                MidiExpression::ModWheel(90),
                MidiExpression::Pressure(0)
            ]
        );
    }

    #[test]
    fn every_gesture_survives_its_bytes() {
        for value in [-8192, -1, 0, 1, 4096, 8191] {
            let bend = MidiExpression::PitchBend(value);
            assert_eq!(MidiExpression::from_bytes(bend.bytes()), Some(bend));
        }
        for value in [0, 64, 127] {
            for gesture in [
                MidiExpression::ModWheel(value),
                MidiExpression::Pressure(value),
            ] {
                assert_eq!(MidiExpression::from_bytes(gesture.bytes()), Some(gesture));
            }
        }
    }

    #[test]
    fn values_past_midi_are_brought_into_range() {
        assert_eq!(
            MidiExpression::PitchBend(i16::MAX).bytes(),
            [0xE0, 0x7F, 0x7F]
        );
        assert_eq!(MidiExpression::PitchBend(i16::MIN).bytes(), [0xE0, 0, 0]);
        assert_eq!(MidiExpression::ModWheel(200).bytes(), [0xB0, 1, 127]);
        assert_eq!(MidiExpression::Pressure(255).normalized(), 1.0);
        assert!(MidiExpression::from_bytes([0xE0, 0x80, 0]).is_none());
        assert!(MidiExpression::from_bytes([0x90, 60, 100]).is_none());
    }

    #[test]
    fn the_wheels_rest_is_the_middle() {
        assert_eq!(MidiExpression::PitchBend(0).bytes(), [0xE0, 0, 0x40]);
        assert!((MidiExpression::PitchBend(0).normalized() - 0.5).abs() < 1e-4);
        assert_eq!(MidiExpression::PitchBend(8191).normalized(), 1.0);
        assert_eq!(MidiExpression::PitchBend(-8192).normalized(), 0.0);
    }
}
