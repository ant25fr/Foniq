//! A melody or a bass line made up in a key, for a note Clip.
//!
//! The same settings and seed always give the same notes; a new seed gives
//! another take. Every note is in the scale, and every clip ends on the
//! key's root, so what is drawn can be played over the project as it is.
//!
//! The melody walks the scale by step, with the odd leap that is answered by
//! a step back, and lands on a note of the bar's chord on the strong beats.
//! The bass plays the chord's root in a low register on a rhythm that grows
//! busier with `density`, with now and then the octave, the fifth or a step
//! leading into the next chord.

use crate::midi::MidiNote;
use crate::scale::{Scale, ScaleKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeneratorKind {
    Melody,
    Bass,
}

impl GeneratorKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Melody => "melody",
            Self::Bass => "bass line",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeneratorSettings {
    pub kind: GeneratorKind,
    pub scale: Scale,
    /// How long the part is, in quarter notes. At most [`MAX_BEATS`].
    pub length_beats: f64,
    /// How long a bar is, in quarter notes: 4 in 4/4, 3 in 3/4 or 6/8.
    pub bar_beats: f64,
    /// 0 (a few notes) to 1 (every sixteenth that fits).
    pub density: f32,
    pub seed: u64,
}

/// The longest part made: sixty-four bars.
pub const MAX_BEATS: f64 = 256.0;

const STEP: f64 = 0.25;

/// The scale a part is made in when the project and the Clip name none.
pub const FALLBACK_SCALE: Scale = Scale {
    root: 0,
    kind: ScaleKind::Minor,
};

/// The scale to use: the Clip's own, else the project's key, else
/// [`FALLBACK_SCALE`]. A chromatic Clip follows no scale, so it takes the key.
pub fn scale_for(clip: Option<Scale>, project_key: Option<Scale>) -> Scale {
    clip.filter(|scale| scale.kind != ScaleKind::Chromatic)
        .or(project_key.filter(|scale| scale.kind != ScaleKind::Chromatic))
        .unwrap_or(FALLBACK_SCALE)
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // splitmix64, so seeds 1, 2, 3 do not start alike.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Self((z ^ (z >> 31)) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn chance(&mut self, probability: f32) -> bool {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 <= f64::from(probability)
    }
}

/// Chord roots by bar, as scale degrees from the tonic.
const PROGRESSIONS: [[i32; 4]; 5] = [
    [0, 5, 2, 6],
    [0, 3, 4, 0],
    [0, 4, 5, 3],
    [0, 2, 5, 4],
    [0, 5, 3, 4],
];

/// The part: notes sorted by start. Empty when the length leaves no room.
pub fn generate(settings: &GeneratorSettings) -> Vec<MidiNote> {
    let length = if settings.length_beats.is_finite() {
        settings.length_beats.clamp(0.0, MAX_BEATS)
    } else {
        0.0
    };
    let steps = (length / STEP).floor() as usize;
    if steps == 0 {
        return Vec::new();
    }
    let density = if settings.density.is_finite() {
        settings.density.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let bar = if settings.bar_beats.is_finite() && settings.bar_beats > 0.0 {
        ((settings.bar_beats / STEP).round() as usize).clamp(1, 512)
    } else {
        16
    };
    let mut rng = Rng::new(settings.seed);
    let progression = PROGRESSIONS[rng.below(PROGRESSIONS.len())];
    let mut notes = match settings.kind {
        GeneratorKind::Melody => melody(
            settings.scale,
            (steps, bar),
            density,
            &progression,
            &mut rng,
        ),
        GeneratorKind::Bass => bass(
            settings.scale,
            (steps, bar),
            density,
            &progression,
            &mut rng,
        ),
    };
    MidiNote::sort(&mut notes);
    notes
}

/// The tonic at or just above `floor`.
fn tonic_at(scale: Scale, floor: u8) -> u8 {
    (floor..=127)
        .find(|&pitch| scale.is_root(pitch))
        .unwrap_or(floor)
}

/// A pitch class of the chord on `degree`, in the octave of `tonic`.
fn chord_root(scale: Scale, tonic: u8, degree: i32) -> u8 {
    scale.shift(tonic, degree)
}

fn note(pitch: u8, velocity: u8, step: usize, steps: usize) -> MidiNote {
    MidiNote {
        pitch,
        velocity: velocity.clamp(1, 127),
        start_beat: step as f64 * STEP,
        duration_beats: STEP.min(steps.saturating_sub(step) as f64 * STEP),
        play: Default::default(),
    }
}

/// Gives each note the room up to the next one, a little shorter when it has
/// time to breathe, and at most `longest` beats.
fn set_lengths(notes: &mut [MidiNote], steps: usize, longest: f64) {
    let end = steps as f64 * STEP;
    for index in 0..notes.len() {
        let next = notes.get(index + 1).map_or(end, |next| next.start_beat);
        let room = (next - notes[index].start_beat).max(STEP);
        let length = if room > STEP { room * 0.9 } else { room };
        notes[index].duration_beats = length.min(longest).min(end - notes[index].start_beat);
    }
}

fn melody(
    scale: Scale,
    (steps, steps_per_bar): (usize, usize),
    density: f32,
    progression: &[i32; 4],
    rng: &mut Rng,
) -> Vec<MidiNote> {
    const LOW: u8 = 55;
    const HIGH: u8 = 84;
    let tonic = tonic_at(scale, 60);
    let mut cursor = scale.shift(tonic, [0, 2, 4][rng.below(3)]);
    let mut previous_move = 0_i32;
    let mut out: Vec<MidiNote> = Vec::new();
    for step in 0..steps {
        let in_bar = step % steps_per_bar;
        let bar = step / steps_per_bar;
        let strong = in_bar.is_multiple_of(4);
        let probability = if in_bar == 0 {
            0.95
        } else if strong {
            0.45 + 0.5 * density
        } else if in_bar.is_multiple_of(2) {
            0.1 + 0.55 * density
        } else {
            0.5 * density * density
        };
        if !rng.chance(probability) {
            continue;
        }
        let chord = progression[bar % progression.len()];
        let mut degrees = if previous_move.abs() >= 3 {
            // A leap is answered by a step back.
            -previous_move.signum()
        } else {
            match rng.below(100) {
                0..=37 => 1,
                38..=75 => -1,
                76..=83 => 0,
                84..=91 => 2 * if rng.chance(0.5) { 1 } else { -1 },
                _ => (3 + rng.below(2) as i32) * if rng.chance(0.5) { 1 } else { -1 },
            }
        };
        let mut pitch = scale.shift(cursor, degrees);
        if strong && rng.chance(0.65) {
            // On a strong beat, the chord tone nearest to where the line is.
            let root = chord_root(scale, tonic, chord);
            pitch = [-7, 0, 2, 4, 7]
                .iter()
                .map(|offset| scale.shift(root, *offset))
                .min_by_key(|candidate| i32::from(*candidate).abs_diff(i32::from(cursor)))
                .unwrap_or(pitch);
            degrees = 0;
        }
        // Bounce back off the ends of the register.
        if pitch > HIGH {
            pitch = scale.shift(cursor, -degrees.abs().max(1));
        } else if pitch < LOW {
            pitch = scale.shift(cursor, degrees.abs().max(1));
        }
        pitch = pitch.clamp(LOW, HIGH);
        previous_move = i32::from(pitch) - i32::from(cursor);
        previous_move = if previous_move.abs() >= 5 {
            previous_move.signum() * 3
        } else {
            0
        };
        cursor = pitch;
        let velocity = match in_bar {
            0 => 104,
            _ if strong => 92,
            _ if in_bar.is_multiple_of(2) => 80,
            _ => 70,
        } + rng.below(9) as i32
            - 4;
        out.push(note(pitch, velocity.clamp(1, 127) as u8, step, steps));
    }
    set_lengths(&mut out, steps, 2.0);
    // The part ends where it began: on the key's root.
    if let Some(last) = out.last_mut() {
        let home = (LOW..=HIGH)
            .filter(|&pitch| scale.is_root(pitch))
            .min_by_key(|&pitch| i32::from(pitch).abs_diff(i32::from(last.pitch)))
            .unwrap_or(last.pitch);
        last.pitch = home;
    }
    out
}

/// Sixteenth positions in a bar, from sparse to busy.
const BASS_RHYTHMS: [&[usize]; 6] = [
    &[0, 8],
    &[0, 6, 10],
    &[0, 4, 8, 12],
    &[0, 3, 6, 8, 11, 14],
    &[0, 2, 4, 6, 8, 10, 12, 14],
    &[0, 2, 3, 4, 6, 8, 10, 11, 12, 14],
];

fn bass(
    scale: Scale,
    (steps, steps_per_bar): (usize, usize),
    density: f32,
    progression: &[i32; 4],
    rng: &mut Rng,
) -> Vec<MidiNote> {
    const LOW: u8 = 28;
    const HIGH: u8 = 55;
    let tonic = tonic_at(scale, 36);
    let wanted = (density * (BASS_RHYTHMS.len() - 1) as f32).round() as usize;
    let pick = |rng: &mut Rng| {
        let jitter = rng.below(3) as isize - 1;
        (wanted as isize + jitter).clamp(0, BASS_RHYTHMS.len() as isize - 1) as usize
    };
    let rhythm = BASS_RHYTHMS[pick(rng)];
    let bars = steps.div_ceil(steps_per_bar);
    let mut out: Vec<MidiNote> = Vec::new();
    for bar in 0..bars {
        let root = chord_root(scale, tonic, progression[bar % progression.len()]).clamp(LOW, HIGH);
        let next_root =
            chord_root(scale, tonic, progression[(bar + 1) % progression.len()]).clamp(LOW, HIGH);
        let hits: Vec<usize> = (0..steps_per_bar)
            .step_by(16)
            .flat_map(|from| rhythm.iter().map(move |position| from + position))
            .filter(|&position| position < steps_per_bar)
            .collect();
        for (index, &position) in hits.iter().enumerate() {
            let step = bar * steps_per_bar + position;
            if step >= steps {
                continue;
            }
            let last_hit = index + 1 == hits.len();
            let pitch = if position == 0 {
                root
            } else if last_hit && bar % 4 == 3 && rng.chance(0.6) {
                // A step into the next chord.
                scale.shift(next_root, if next_root > root { -1 } else { 1 })
            } else {
                match rng.below(100) {
                    0..=59 => root,
                    60..=77 => root.saturating_add(12),
                    78..=93 => scale.shift(root, 4),
                    _ => scale.shift(root, 6),
                }
            }
            .clamp(LOW, HIGH + 12);
            let velocity = if position == 0 {
                106
            } else {
                88 + rng.below(13) as i32 - 6
            };
            out.push(note(pitch, velocity.clamp(1, 127) as u8, step, steps));
        }
    }
    set_lengths(&mut out, steps, 1.0);
    if let Some(last) = out.last_mut() {
        let home = (LOW..=HIGH)
            .filter(|&pitch| scale.is_root(pitch))
            .min_by_key(|&pitch| i32::from(pitch).abs_diff(i32::from(last.pitch)))
            .unwrap_or(last.pitch);
        last.pitch = home;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(kind: GeneratorKind, seed: u64) -> GeneratorSettings {
        GeneratorSettings {
            kind,
            scale: Scale {
                root: 2,
                kind: ScaleKind::Dorian,
            },
            length_beats: 16.0,
            bar_beats: 4.0,
            density: 0.6,
            seed,
        }
    }

    #[test]
    fn the_same_seed_makes_the_same_part_and_another_seed_another() {
        for kind in [GeneratorKind::Melody, GeneratorKind::Bass] {
            let a = generate(&settings(kind, 7));
            assert!(!a.is_empty());
            assert_eq!(a, generate(&settings(kind, 7)));
            assert!((1..20).any(|seed| generate(&settings(kind, seed)) != a));
        }
    }

    #[test]
    fn every_note_is_in_the_scale_inside_the_clip_and_the_part_ends_on_the_root() {
        for kind in [GeneratorKind::Melody, GeneratorKind::Bass] {
            for seed in 0..200 {
                let s = settings(kind, seed);
                let notes = generate(&s);
                assert!(!notes.is_empty(), "{kind:?} {seed}");
                for note in &notes {
                    assert!(
                        s.scale.contains(note.pitch),
                        "{kind:?} {seed} {}",
                        note.pitch
                    );
                    assert!(note.start_beat >= 0.0);
                    assert!(note.duration_beats > 0.0);
                    assert!(note.start_beat + note.duration_beats <= s.length_beats + 1e-9);
                    assert!((1..=127).contains(&note.velocity));
                }
                let last = notes.last().unwrap();
                assert!(s.scale.is_root(last.pitch), "{kind:?} {seed}");
                // Notes are sorted and none starts twice at one time.
                assert!(notes.windows(2).all(|w| w[0].start_beat < w[1].start_beat));
            }
        }
    }

    #[test]
    fn a_line_plays_one_note_at_a_time() {
        for kind in [GeneratorKind::Melody, GeneratorKind::Bass] {
            for seed in 0..100 {
                let notes = generate(&settings(kind, seed));
                assert!(
                    notes
                        .windows(2)
                        .all(|w| w[0].start_beat + w[0].duration_beats <= w[1].start_beat + 1e-9),
                    "{kind:?} {seed}"
                );
            }
        }
    }

    #[test]
    fn the_registers_are_a_melody_s_and_a_bass_s() {
        for seed in 0..100 {
            let melody = generate(&settings(GeneratorKind::Melody, seed));
            assert!(melody.iter().all(|n| (55..=84).contains(&n.pitch)));
            let bass = generate(&settings(GeneratorKind::Bass, seed));
            assert!(bass.iter().all(|n| (28..=67).contains(&n.pitch)), "{seed}");
        }
    }

    #[test]
    fn density_makes_a_busier_part() {
        for kind in [GeneratorKind::Melody, GeneratorKind::Bass] {
            let count = |density: f32| {
                (0..60)
                    .map(|seed| {
                        generate(&GeneratorSettings {
                            density,
                            length_beats: 32.0,
                            ..settings(kind, seed)
                        })
                        .len()
                    })
                    .sum::<usize>()
            };
            assert!(count(0.9) > count(0.1), "{kind:?}");
        }
    }

    #[test]
    fn absurd_settings_give_a_part_or_nothing_never_a_panic() {
        for length in [
            -5.0,
            0.0,
            0.1,
            f64::NAN,
            f64::INFINITY,
            1.0e300,
            3.0,
            1000.0,
        ] {
            for density in [-1.0, f32::NAN, 2.0, 0.0] {
                for kind in [GeneratorKind::Melody, GeneratorKind::Bass] {
                    let notes = generate(&GeneratorSettings {
                        length_beats: length,
                        density,
                        ..settings(kind, u64::MAX)
                    });
                    assert!(notes.len() <= 16 * 64 * 4);
                    assert!(notes.iter().all(|n| n.start_beat.is_finite()
                        && n.duration_beats.is_finite()
                        && n.start_beat + n.duration_beats <= MAX_BEATS + 1e-9));
                }
            }
        }
        for kind in ScaleKind::ALL {
            for root in 0..12 {
                let notes = generate(&GeneratorSettings {
                    scale: Scale { root, kind },
                    ..settings(GeneratorKind::Melody, 3)
                });
                assert!(!notes.is_empty(), "{kind:?} {root}");
            }
        }
    }

    #[test]
    fn the_clip_s_scale_wins_then_the_key_then_a_fallback() {
        let a = Scale {
            root: 5,
            kind: ScaleKind::Major,
        };
        let b = Scale {
            root: 9,
            kind: ScaleKind::Minor,
        };
        let chromatic = Scale {
            root: 0,
            kind: ScaleKind::Chromatic,
        };
        assert_eq!(scale_for(Some(a), Some(b)), a);
        assert_eq!(scale_for(None, Some(b)), b);
        assert_eq!(scale_for(Some(chromatic), Some(b)), b);
        assert_eq!(scale_for(None, None), FALLBACK_SCALE);
    }

    #[test]
    fn each_bar_starts_where_the_signature_puts_it() {
        for seed in 0..20 {
            let notes = generate(&GeneratorSettings {
                bar_beats: 3.0,
                length_beats: 12.0,
                ..settings(GeneratorKind::Bass, seed)
            });
            for bar in 0..4 {
                let start = f64::from(bar) * 3.0;
                assert!(
                    notes.iter().any(|note| note.start_beat == start),
                    "seed {seed}: no downbeat in bar {bar}"
                );
            }
        }
    }
}
