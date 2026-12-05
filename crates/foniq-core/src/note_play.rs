//! How one MIDI note plays on each pass: its chance and its repeats.

use serde::{Deserialize, Serialize};

pub const MAX_CHANCE: u8 = 100;
pub const MAX_REPEATS: u8 = 8;

/// A note's chance of sounding, in percent, and how many equal hits divide
/// its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedNotePlay", into = "SavedNotePlay")]
pub struct NotePlay {
    chance: u8,
    repeats: u8,
}

#[derive(Serialize, Deserialize)]
struct SavedNotePlay {
    #[serde(default = "full_chance")]
    chance: u8,
    #[serde(default = "single_hit")]
    repeats: u8,
}

const fn full_chance() -> u8 {
    MAX_CHANCE
}

const fn single_hit() -> u8 {
    1
}

impl From<SavedNotePlay> for NotePlay {
    fn from(saved: SavedNotePlay) -> Self {
        Self::new(saved.chance, saved.repeats)
    }
}

impl From<NotePlay> for SavedNotePlay {
    fn from(play: NotePlay) -> Self {
        Self {
            chance: play.chance,
            repeats: play.repeats,
        }
    }
}

impl Default for NotePlay {
    /// Sounds every time, once.
    fn default() -> Self {
        Self {
            chance: MAX_CHANCE,
            repeats: 1,
        }
    }
}

impl NotePlay {
    pub fn new(chance: u8, repeats: u8) -> Self {
        Self {
            chance: chance.min(MAX_CHANCE),
            repeats: repeats.clamp(1, MAX_REPEATS),
        }
    }

    pub const fn chance(self) -> u8 {
        self.chance
    }

    pub const fn repeats(self) -> u8 {
        self.repeats
    }

    pub fn with_chance(self, chance: u8) -> Self {
        Self::new(chance, self.repeats)
    }

    pub fn with_repeats(self, repeats: u8) -> Self {
        Self::new(self.chance, repeats)
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// How far apart in beats two passes of the Arrangement loop count, for
/// [`sounds`]: past any Clip's own passes, so they never meet.
pub const LOOP_PASS_BEATS: f64 = 1_048_576.0;

/// Whether one pass of a note sounds. The draw depends only on the Clip, the
/// note and the pass, so a render, an export and the playback they came from
/// agree; each pass of a loop, and each copy of a Clip, draws its own.
/// `pass_offset` is how far this pass lies from the note's own place in the
/// Clip, in beats: zero shifts and loop passes tell passes apart.
pub fn sounds(clip_id: u64, pitch: u8, start_beat: f64, pass_offset: f64, chance: u8) -> bool {
    if chance >= MAX_CHANCE {
        return true;
    }
    // Rounded to a 960th of a beat, so positions worked out two ways agree.
    let tick = |beats: f64| (beats * 960.0).round() as i64 as u64;
    let mut draw = clip_id;
    for part in [u64::from(pitch), tick(start_beat), tick(pass_offset)] {
        // SplitMix64: no allocation and no shared state.
        draw = (draw ^ part).wrapping_add(0x9E37_79B9_7F4A_7C15);
        draw = (draw ^ (draw >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        draw = (draw ^ (draw >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        draw ^= draw >> 31;
    }
    draw % 100 < u64::from(chance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::MidiNote;

    #[test]
    fn a_pass_draws_the_same_every_time_and_passes_differ() {
        let pass = |pass: u32| sounds(7, 60, 1.0, f64::from(pass) * 4.0, 50);
        let first: Vec<bool> = (0..400).map(pass).collect();
        assert_eq!(first, (0..400).map(pass).collect::<Vec<_>>());
        let heard = first.iter().filter(|&&sounds| sounds).count();
        assert!((140..260).contains(&heard), "{heard} of 400");
        // A rounding error does not change the draw; another Clip does.
        assert_eq!(sounds(7, 60, 1.0, 4.000_000_1, 50), pass(1));
        assert!((0..40).any(|n| sounds(8, 60, 1.0, f64::from(n) * 4.0, 50) != pass(n)));
        assert!(sounds(7, 60, 1.0, 0.0, 100) && !sounds(7, 60, 1.0, 0.0, 0));
    }

    #[test]
    fn values_stay_in_range() {
        let play = NotePlay::new(250, 0);
        assert_eq!((play.chance(), play.repeats()), (100, 1));
        assert_eq!(play.with_repeats(99).repeats(), MAX_REPEATS);
    }

    #[test]
    fn older_notes_play_every_time_once_and_save_unchanged() {
        let saved = r#"{"pitch":60,"velocity":100,"start_beat":0.0,"duration_beats":1.0}"#;
        let note: MidiNote = serde_json::from_str(saved).unwrap();
        assert!(note.play.is_default());
        assert_eq!(serde_json::to_string(&note).unwrap(), saved);

        let varied = MidiNote {
            play: NotePlay::new(50, 4),
            ..note
        };
        let text = serde_json::to_string(&varied).unwrap();
        assert_eq!(serde_json::from_str::<MidiNote>(&text).unwrap(), varied);
    }
}
