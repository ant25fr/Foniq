//! Standard MIDI Files damaged on purpose: bytes cut, flipped, repeated, sizes
//! and delta times set to extremes, headers written by hand to be wrong. A
//! file is read into notes that make sense, or refused with a message: never
//! a panic, never a note at no beat, never memory by the gigabyte.
//!
//! `FONIQ_FUZZ_SEEDS=20000 cargo test -p foniq-core --test damaged_midi --release`
//! runs a longer pass; `FONIQ_FUZZ_FIRST` is the first seed (default 1). Each
//! failure prints its seed and the damaged bytes' length.
#![allow(clippy::unwrap_used)]

use foniq_core::midi::MidiNote;
use foniq_core::midi_expression::{ControllerEvent, MidiExpression};
use foniq_core::midi_file::{write_marked, MidiExportTrack, MidiFile};

const SEEDS: u64 = 4_000;

fn seed_range() -> std::ops::RangeInclusive<u64> {
    let number = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let first = number("FONIQ_FUZZ_FIRST", 1);
    first..=first.saturating_add(number("FONIQ_FUZZ_SEEDS", SEEDS).saturating_sub(1))
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn note(pitch: u8, start_beat: f64, duration_beats: f64) -> MidiNote {
    MidiNote {
        pitch,
        velocity: 100,
        start_beat,
        duration_beats,
        play: Default::default(),
    }
}

/// Valid files of several shapes: the damage starts from these.
fn seeds() -> Vec<(&'static str, Vec<u8>)> {
    let track = |name: &str, drums: bool, controllers: bool| MidiExportTrack {
        name: name.into(),
        notes: (0..24)
            .map(|i| note(36 + (i * 5 % 40) as u8, f64::from(i) * 0.5, 0.4))
            .collect(),
        controllers: if controllers {
            vec![
                ControllerEvent {
                    beat: 0.5,
                    expression: MidiExpression::PitchBend(4000),
                },
                ControllerEvent {
                    beat: 1.0,
                    expression: MidiExpression::ModWheel(90),
                },
                ControllerEvent {
                    beat: 2.0,
                    expression: MidiExpression::Pressure(60),
                },
            ]
        } else {
            Vec::new()
        },
        drums,
    };
    let write = |tracks: &[MidiExportTrack], tempos: &[(f64, f64)], markers: &[(f64, String)]| {
        write_marked(tracks, tempos, &[(0.0, 3, 4), (8.0, 7, 8)], markers).unwrap()
    };
    vec![
        (
            "one track",
            write(&[track("Lead", false, false)], &[(0.0, 120.0)], &[]),
        ),
        (
            "tracks, tempos, markers",
            write(
                &[
                    track("Lead", false, true),
                    track("Drums", true, false),
                    track("Bass", false, true),
                ],
                &[(0.0, 120.0), (4.0, 90.0), (8.0, 200.0)],
                &[(0.0, "A".into()), (4.0, "B".into())],
            ),
        ),
    ]
}

/// A header written by hand: format, tracks, division, then raw track bytes.
fn file(format: u16, tracks: u16, division: u16, body: &[&[u8]]) -> Vec<u8> {
    let mut bytes = b"MThd".to_vec();
    bytes.extend(6_u32.to_be_bytes());
    for field in [format, tracks, division] {
        bytes.extend(field.to_be_bytes());
    }
    for track in body {
        bytes.extend(b"MTrk");
        bytes.extend((track.len() as u32).to_be_bytes());
        bytes.extend(*track);
    }
    bytes
}

/// Files wrong in the ways files are.
fn hostile() -> Vec<(&'static str, Vec<u8>)> {
    let notes: &[u8] = &[0, 0x90, 60, 100, 0x60, 0x80, 60, 0, 0, 0xFF, 0x2F, 0];
    vec![
        ("empty", Vec::new()),
        ("only a header tag", b"MThd".to_vec()),
        ("division 0", file(1, 1, 0, &[notes])),
        ("division 1", file(1, 1, 1, &[notes])),
        ("division max", file(1, 1, 0x7FFF, &[notes])),
        ("smpte", file(1, 1, 0xE728, &[notes])),
        ("smpte minimum", file(1, 1, 0x8000, &[notes])),
        ("format 2", file(2, 2, 96, &[notes, notes])),
        ("format 9", file(9, 1, 96, &[notes])),
        ("no tracks", file(1, 0, 96, &[])),
        ("tracks 65535", file(1, 0xFFFF, 96, &[notes])),
        (
            "delta of four 0xFF bytes",
            file(
                0,
                1,
                96,
                &[&[0xFF, 0xFF, 0xFF, 0x7F, 0x90, 60, 100, 0, 0xFF, 0x2F, 0]],
            ),
        ),
        (
            "delta of five continuation bytes",
            file(0, 1, 96, &[&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x90, 60, 100]]),
        ),
        (
            "tempo 0",
            file(
                0,
                1,
                96,
                &[&[0, 0xFF, 0x51, 3, 0, 0, 0, 0, 0x90, 60, 100, 96, 0x80, 60, 0]],
            ),
        ),
        (
            "tempo maximum",
            file(
                0,
                1,
                96,
                &[&[
                    0, 0xFF, 0x51, 3, 0xFF, 0xFF, 0xFF, 0, 0x90, 60, 100, 96, 0x80, 60, 0,
                ]],
            ),
        ),
        ("track longer than the file", {
            let mut bytes = file(0, 1, 96, &[notes]);
            bytes[18..22].copy_from_slice(&0xFFFF_FFF0_u32.to_be_bytes());
            bytes
        }),
        (
            "meta text longer than the track",
            file(0, 1, 96, &[&[0, 0xFF, 0x03, 0x7F, b'a', b'b']]),
        ),
        (
            "sysex longer than the track",
            file(0, 1, 96, &[&[0, 0xF0, 0x7F, 1, 2, 3]]),
        ),
        (
            "running status with none before",
            file(0, 1, 96, &[&[0, 60, 100, 0, 60, 0]]),
        ),
        (
            "note on with no note off",
            file(
                0,
                1,
                96,
                &[&[0, 0x90, 60, 100, 0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0x2F, 0]],
            ),
        ),
        (
            "note off with no note on",
            file(
                0,
                1,
                96,
                &[&[0, 0x80, 60, 0, 0, 0x80, 61, 0, 0xFF, 0x2F, 0]],
            ),
        ),
        (
            "bend and pressure only",
            file(
                0,
                1,
                96,
                &[&[0, 0xE0, 0x7F, 0x7F, 0, 0xD0, 127, 0, 0xFF, 0x2F, 0]],
            ),
        ),
        ("two thousand notes at one tick", {
            let mut track = Vec::new();
            for key in 0..2000_u32 {
                track.extend([0, 0x90, (key % 128) as u8, 100]);
            }
            track.extend([0, 0xFF, 0x2F, 0]);
            file(0, 1, 96, &[&track])
        }),
    ]
}

/// `bytes` with a few wounds, as a bad disk, a cut-off download or a hex
/// editor leaves them.
fn wound(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for _ in 0..1 + rng.below(4) {
        if out.is_empty() {
            break;
        }
        let at = rng.below(out.len());
        match rng.below(8) {
            0 => out.truncate(at),
            1 => out[at] ^= 1 << rng.below(8),
            2 => out[at] = rng.next() as u8,
            3 => {
                let end = (at + 1 + rng.below(16)).min(out.len());
                let piece = out[at..end].to_vec();
                out.splice(at..at, piece);
            }
            4 => {
                let end = (at + 1 + rng.below(16)).min(out.len());
                out.drain(at..end);
            }
            5 => {
                // A four-byte size or delta set to an extreme.
                let value: u32 = [0, 1, 0x7F, 0x80, 0xFFFF, 0x7FFF_FFFF, 0xFFFF_FFFF][rng.below(7)];
                for (i, byte) in value.to_be_bytes().iter().enumerate() {
                    if let Some(slot) = out.get_mut(at + i) {
                        *slot = *byte;
                    }
                }
            }
            6 => {
                let end = (at + 1 + rng.below(32)).min(out.len());
                out[at..end].fill([0, 0xFF][rng.below(2)]);
            }
            _ => {
                let len = rng.below(24);
                let junk: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
                out.splice(at..at, junk);
            }
        }
    }
    out
}

/// What a file that was read must hold of what it says.
fn sound(file: &MidiFile, size: usize) -> Result<(), String> {
    if !file.length_beats.is_finite() || file.length_beats < 0.0 {
        return Err(format!("the length is {}", file.length_beats));
    }
    let mut total = 0;
    for track in &file.tracks {
        total += track.notes.len();
        for note in &track.notes {
            if note.pitch > 127 || note.velocity > 127 {
                return Err(format!("note {} at velocity {}", note.pitch, note.velocity));
            }
            if !note.start_beat.is_finite() || note.start_beat < 0.0 {
                return Err(format!("a note starts at {}", note.start_beat));
            }
            if !note.duration_beats.is_finite() || note.duration_beats < 0.0 {
                return Err(format!("a note lasts {}", note.duration_beats));
            }
        }
        for event in &track.controllers {
            if !event.beat.is_finite() || event.beat < 0.0 {
                return Err(format!("a controller moves at {}", event.beat));
            }
        }
    }
    // A note takes two events of at least three bytes: more notes than bytes is invented.
    if total > size {
        return Err(format!("{total} notes out of {size} bytes"));
    }
    let _ = (
        file.merged_notes(),
        file.merged_controllers(),
        file.on_drum_channel(),
    );
    Ok(())
}

fn check(name: &str, bytes: &[u8]) -> Result<(), String> {
    let outcome = std::panic::catch_unwind(|| match MidiFile::read(bytes) {
        Ok(file) => sound(&file, bytes.len()),
        Err(_) => Ok(()),
    });
    match outcome {
        Ok(result) => result.map_err(|why| format!("{name}: {why}")),
        Err(_) => Err(format!("{name}: panic")),
    }
}

#[test]
fn the_undamaged_originals_are_read() {
    for (name, bytes) in seeds() {
        let file = MidiFile::read(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        sound(&file, bytes.len()).unwrap();
        assert!(
            file.tracks.iter().any(|track| !track.notes.is_empty()),
            "{name}"
        );
    }
}

#[test]
fn files_written_to_be_wrong_never_panic() {
    let failures: Vec<String> = hostile()
        .iter()
        .filter_map(|(name, bytes)| check(name, bytes).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn damaged_midi_files_are_read_or_refused_never_a_panic() {
    let originals: Vec<_> = seeds().into_iter().chain(hostile()).collect();
    let (mut read, mut refused, mut failures) = (0_usize, 0_usize, Vec::new());
    for seed in seed_range() {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (name, original) = &originals[rng.below(originals.len())];
        let damaged = wound(original, &mut rng);
        match check(name, &damaged) {
            Ok(()) => {
                if MidiFile::read(&damaged).is_ok() {
                    read += 1;
                } else {
                    refused += 1;
                }
            }
            Err(why) => failures.push(format!("seed {seed} ({} bytes): {why}", damaged.len())),
        }
    }
    // Refusing everything, or accepting everything, would pass for the wrong reason.
    assert!(read > 0 && refused > 0, "{read} read, {refused} refused");
    assert!(
        failures.is_empty(),
        "{} damaged files failed, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
