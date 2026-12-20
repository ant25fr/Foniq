//! Laying a folder of samples out as a multisample, from their file names:
//! the root note ("Piano_C#3.wav", "strings-61.wav") and the velocity layer
//! ("v80", "vel2", "_soft") say where each one plays.

use crate::sampler_zones::SampleZoneSpec;

/// The pitch a file name speaks of, with middle C as C4, and the velocity
/// layer number it carries, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameHints {
    pub root: Option<u8>,
    pub velocity: Option<u8>,
}

fn tokens(name: &str) -> Vec<String> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    stem.split(|c: char| !c.is_ascii_alphanumeric() && c != '#')
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// "c4", "c#3", "db2", "a-1" read as a note: letter, optional # or b, octave.
fn note_of(token: &str) -> Option<u8> {
    let mut chars = token.chars();
    let letter = chars.next()?;
    let base: i32 = match letter {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let (shift, octave) = if let Some(octave) = rest.strip_prefix('#') {
        (1, octave)
    } else if let Some(octave) = rest.strip_prefix('b') {
        (-1, octave)
    } else {
        (0, rest.as_str())
    };
    let octave: i32 = octave.parse().ok().filter(|o| (-1..=9).contains(o))?;
    u8::try_from((octave + 1) * 12 + base + shift)
        .ok()
        .filter(|n| *n <= 127)
}

pub fn hints(name: &str) -> NameHints {
    let mut root = None;
    let mut velocity = None;
    for token in tokens(name) {
        if velocity.is_none() {
            let digits = token
                .strip_prefix("vel")
                .or_else(|| token.strip_prefix('v'))
                .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
            if let Some(number) = digits.and_then(|digits| digits.parse::<u16>().ok()) {
                velocity = Some(number.min(127) as u8);
                continue;
            }
            let named = match token.as_str() {
                "pp" | "soft" => Some(32),
                "mp" | "medium" | "mid" => Some(64),
                "mf" => Some(80),
                "ff" | "hard" | "loud" => Some(127),
                _ => None,
            };
            if named.is_some() {
                velocity = named;
                continue;
            }
        }
        if root.is_none() {
            root = note_of(&token);
        }
    }
    // Only without a note name is a bare number a MIDI note.
    if root.is_none() {
        root = tokens(name)
            .iter()
            .find_map(|token| token.parse::<u8>().ok().filter(|n| *n <= 127));
    }
    NameHints { root, velocity }
}

/// Where each of `names` plays, in the order given, or `None` for a name
/// that tells no root note. Roots share the keyboard by halves between
/// neighbours; the first reaches down to 0 and the last up to 127. Layers
/// of one root share 1..=127 by their velocity numbers, each reaching up
/// to its own number (the loudest to 127).
pub fn layout(names: &[&str]) -> Vec<Option<SampleZoneSpec>> {
    let found: Vec<NameHints> = names.iter().map(|name| hints(name)).collect();
    let mut roots: Vec<u8> = found.iter().filter_map(|hint| hint.root).collect();
    roots.sort_unstable();
    roots.dedup();
    let key_range = |root: u8| {
        let at = roots.iter().position(|&r| r == root).unwrap_or(0);
        let low = if at == 0 {
            0
        } else {
            let below = roots[at - 1];
            // The upper half of the gap belongs to the root above.
            below + (root - below) / 2 + 1
        };
        let high = match roots.get(at + 1) {
            Some(&above) => root + (above - root) / 2,
            None => 127,
        };
        (low, high)
    };
    found
        .iter()
        .map(|hint| {
            let root = hint.root?;
            let (key_low, key_high) = key_range(root);
            // Layers of this root, by velocity number (unnumbered ones last).
            let mut layers: Vec<u8> = found
                .iter()
                .filter(|other| other.root == Some(root))
                .map(|other| other.velocity.unwrap_or(127))
                .collect();
            layers.sort_unstable();
            layers.dedup();
            let mine = hint.velocity.unwrap_or(127);
            let at = layers.iter().position(|&v| v == mine).unwrap_or(0);
            let velocity_low = if at == 0 { 1 } else { layers[at - 1] + 1 };
            let velocity_high = if at + 1 == layers.len() { 127 } else { mine };
            Some(
                SampleZoneSpec {
                    root,
                    key_low,
                    key_high,
                    velocity_low,
                    velocity_high,
                }
                .clamped(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_read_from_names_with_middle_c_as_c4() {
        assert_eq!(hints("Piano_C4.wav").root, Some(60));
        assert_eq!(hints("piano-c#3.WAV").root, Some(49));
        assert_eq!(hints("Strings Db2.flac").root, Some(37));
        assert_eq!(hints("Piano 2 C4.wav").root, Some(60));
        assert_eq!(hints("harp_61.wav").root, Some(61));
        assert_eq!(hints("kick.wav").root, None);
        assert_eq!(hints("Bass_B1.wav").root, Some(35));
    }

    #[test]
    fn velocity_layers_are_read_from_numbers_and_words() {
        assert_eq!(hints("p_C4_v80.wav").velocity, Some(80));
        assert_eq!(hints("p_C4_vel3.wav").velocity, Some(3));
        assert_eq!(hints("p_C4_soft.wav").velocity, Some(32));
        assert_eq!(hints("p_C4_ff.wav").velocity, Some(127));
        assert_eq!(hints("p_C4.wav").velocity, None);
        // The velocity number is not taken for the root.
        assert_eq!(hints("p_v80_C4.wav").root, Some(60));
    }

    #[test]
    fn neighbours_share_the_keyboard_by_halves() {
        let specs = layout(&["x_C3.wav", "x_C4.wav", "x_C5.wav"]);
        let keys: Vec<_> = specs
            .iter()
            .map(|spec| spec.map(|s| (s.root, s.key_low, s.key_high)))
            .collect();
        assert_eq!(
            keys,
            [Some((48, 0, 54)), Some((60, 55, 66)), Some((72, 67, 127))]
        );
        // No gap and no overlap.
        assert_eq!(54 + 1, 55);
        assert_eq!(66 + 1, 67);
    }

    #[test]
    fn layers_of_a_root_share_the_velocities() {
        let specs = layout(&["x_C4_v40.wav", "x_C4_v90.wav", "x_C4_v127.wav", "x_E4.wav"]);
        let v: Vec<_> = specs
            .iter()
            .map(|spec| spec.map(|s| (s.velocity_low, s.velocity_high)))
            .collect();
        assert_eq!(v[0], Some((1, 40)));
        assert_eq!(v[1], Some((41, 90)));
        assert_eq!(v[2], Some((91, 127)));
        assert_eq!(v[3], Some((1, 127)));
    }

    #[test]
    fn a_name_without_a_note_has_no_place_and_the_rest_still_have() {
        let specs = layout(&["kick.wav", "x_C4.wav"]);
        assert_eq!(specs[0], None);
        assert_eq!(specs[1].map(|s| (s.key_low, s.key_high)), Some((0, 127)));
        assert!(layout(&[]).is_empty());
    }

    #[test]
    fn every_zone_is_well_formed_for_any_names() {
        let names: Vec<String> = (0..300)
            .map(|i| {
                format!(
                    "s_{}{}_v{}.wav",
                    ["c", "d#", "gb", "a"][i % 4],
                    i % 9,
                    i * 7 % 200
                )
            })
            .collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        for spec in layout(&refs).into_iter().flatten() {
            assert!(spec.key_low <= spec.key_high && spec.key_high <= 127);
            assert!(spec.velocity_low >= 1 && spec.velocity_low <= spec.velocity_high);
            assert!(spec.velocity_high <= 127);
        }
    }
}
