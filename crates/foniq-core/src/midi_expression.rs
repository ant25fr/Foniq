//! The performance gestures a keyboard sends besides its keys, as hosted
//! plugins take them: the pitch wheel, the modulation wheel and channel
//! aftertouch. Built-in instruments read the same gestures as a bend in
//! semitones and a vibrato amount instead.

/// The modulation wheel's controller number.
pub const MODULATION_WHEEL_CC: u8 = 1;

/// One gesture, with MIDI's own resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[cfg(test)]
mod tests {
    use super::*;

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
