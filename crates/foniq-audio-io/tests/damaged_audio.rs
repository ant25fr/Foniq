//! Audio files damaged on purpose: bytes cut, flipped, repeated, sizes and
//! rates set to extremes, headers written by hand to be wrong, a file given
//! the extension of another format. A file is decoded into samples that make
//! sense, or refused: never a panic that gets out, never a sample that is no
//! number, never memory by the gigabyte, never a decode that does not end.
//!
//! The format library panics on some damaged headers; `decode_audio_cursor`
//! contains those and refuses the file. What this test holds is what comes
//! out of it, and what the app does with the result next (the rate change to
//! the project's). Panics the library raised and the app contained are
//! counted and printed, so a format that begins to raise many is seen.
//!
//! `FONIQ_FUZZ_SEEDS=5000 cargo test -p foniq-audio-io --test damaged_audio --release`
//! runs a longer pass; `FONIQ_FUZZ_FIRST` is the first seed (default 1).
#![allow(clippy::unwrap_used)]

use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use foniq_audio_io::file_io::{
    decode_audio_cursor, decode_audio_file, decode_audio_file_head, into_sample_rate, probe_seconds,
};
use foniq_core::audio_buffer::DecodedAudio;

const SEEDS: u64 = 400;
/// What a decode, or the rate change after it, may take.
const BUDGET: Duration = Duration::from_secs(20);
/// Frames a file of this size may not exceed after decoding: 8 MiB of
/// samples a channel, and more than any fixture here holds many times over.
const MOST_FRAMES: usize = 50_000_000;

static CONTAINED_PANICS: AtomicUsize = AtomicUsize::new(0);

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn seed_range() -> std::ops::RangeInclusive<u64> {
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

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

/// Valid files of every format read, with the extension that names them.
fn seeds() -> Vec<(String, &'static str, Vec<u8>)> {
    [
        ("mono-44100-s16.wav", "wav"),
        ("stereo-48000-s24.aiff", "aiff"),
        ("mono-32000-s24.flac", "flac"),
        ("stereo-44100.mp3", "mp3"),
        ("mono-48000.ogg", "ogg"),
        ("stereo-44100.m4a", "m4a"),
    ]
    .into_iter()
    .map(|(file, extension)| (file.to_string(), extension, fixture(file)))
    .collect()
}

/// A WAV written by hand: `format` tag, channels, rate, bits, block align and
/// the data a `declared` size says it has (`declared` of `None` is the true size).
fn wav(
    format: u16,
    channels: u16,
    rate: u32,
    bits: u16,
    align: u16,
    data: &[u8],
    declared: Option<u32>,
) -> Vec<u8> {
    let mut fmt = Vec::new();
    fmt.extend(format.to_le_bytes());
    fmt.extend(channels.to_le_bytes());
    fmt.extend(rate.to_le_bytes());
    fmt.extend(rate.wrapping_mul(u32::from(align)).to_le_bytes());
    fmt.extend(align.to_le_bytes());
    fmt.extend(bits.to_le_bytes());
    let mut out = b"RIFF".to_vec();
    out.extend((4 + 8 + fmt.len() as u32 + 8 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend((fmt.len() as u32).to_le_bytes());
    out.extend(fmt);
    out.extend(b"data");
    out.extend(declared.unwrap_or(data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

/// Files wrong in the ways files are.
fn hostile() -> Vec<(String, &'static str, Vec<u8>)> {
    let tone: Vec<u8> = (0..4000_i16)
        .flat_map(|i| (i.wrapping_mul(37)).to_le_bytes())
        .collect();
    let mut files = vec![
        ("empty", "wav", Vec::new()),
        ("a header tag", "wav", b"RIFF".to_vec()),
        ("rate 0", "wav", wav(1, 1, 0, 16, 2, &tone, None)),
        ("rate 1", "wav", wav(1, 1, 1, 16, 2, &tone, None)),
        ("rate 8", "wav", wav(1, 1, 8, 16, 2, &tone, None)),
        ("rate max", "wav", wav(1, 1, u32::MAX, 16, 2, &tone, None)),
        ("channels 0", "wav", wav(1, 0, 44_100, 16, 2, &tone, None)),
        (
            "channels 2000",
            "wav",
            wav(1, 2000, 44_100, 16, 4000, &tone, None),
        ),
        (
            "channels max",
            "wav",
            wav(1, u16::MAX, 44_100, 16, 2, &tone, None),
        ),
        ("bits 0", "wav", wav(1, 1, 44_100, 0, 2, &tone, None)),
        ("bits 3", "wav", wav(1, 1, 44_100, 3, 1, &tone, None)),
        ("bits 64", "wav", wav(1, 1, 44_100, 64, 8, &tone, None)),
        (
            "bits max",
            "wav",
            wav(1, 1, 44_100, u16::MAX, 2, &tone, None),
        ),
        ("align 0", "wav", wav(1, 1, 44_100, 16, 0, &tone, None)),
        (
            "align max",
            "wav",
            wav(1, 1, 44_100, 16, u16::MAX, &tone, None),
        ),
        ("float 32", "wav", wav(3, 1, 44_100, 32, 4, &tone, None)),
        ("float 64", "wav", wav(3, 1, 44_100, 64, 8, &tone, None)),
        (
            "float of nan",
            "wav",
            wav(
                3,
                1,
                44_100,
                32,
                4,
                &[0, 0, 0xC0, 0x7F, 0, 0, 0x80, 0x7F],
                None,
            ),
        ),
        (
            "format 0xFFFE",
            "wav",
            wav(0xFFFE, 1, 44_100, 16, 2, &tone, None),
        ),
        (
            "format 0xFFFF",
            "wav",
            wav(0xFFFF, 1, 44_100, 16, 2, &tone, None),
        ),
        ("a-law", "wav", wav(6, 1, 8_000, 8, 1, &tone, None)),
        (
            "data declared 4 GB",
            "wav",
            wav(1, 1, 44_100, 16, 2, &tone, Some(0xFFFF_FFF0)),
        ),
        (
            "data declared 0",
            "wav",
            wav(1, 1, 44_100, 16, 2, &tone, Some(0)),
        ),
        ("no data", "wav", wav(1, 1, 44_100, 16, 2, &[], None)),
        (
            "one byte of data",
            "wav",
            wav(1, 1, 44_100, 16, 2, &[1], None),
        ),
        (
            "rate 1 and 4 GB",
            "wav",
            wav(1, 1, 1, 16, 2, &tone, Some(0xFFFF_FFF0)),
        ),
    ];
    // Each format under the extension of another: the probe goes by content.
    for (file, _, bytes) in seeds() {
        for extension in ["wav", "mp3", "flac", "ogg", "m4a", "aiff"] {
            files.push((
                Box::leak(format!("{file} as .{extension}").into_boxed_str()),
                extension,
                bytes.clone(),
            ));
        }
    }
    files
        .into_iter()
        .map(|(name, extension, bytes)| (name.to_string(), extension, bytes))
        .collect()
}

/// `bytes` with a few wounds, as a bad disk, a cut-off download or a hex
/// editor leaves them.
fn wound(bytes: &[u8], rng: &mut Rng) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for _ in 0..1 + rng.below(5) {
        if out.is_empty() {
            break;
        }
        // Half the wounds fall in the first bytes, where the headers are.
        let reach = if rng.below(2) == 0 { 256 } else { usize::MAX };
        let at = rng.below(out.len().min(reach));
        match rng.below(8) {
            0 => out.truncate(at),
            1 => out[at] ^= 1 << rng.below(8),
            2 => out[at] = rng.next() as u8,
            3 => {
                let end = (at + 1 + rng.below(32)).min(out.len());
                let piece = out[at..end].to_vec();
                out.splice(at..at, piece);
            }
            4 => {
                let end = (at + 1 + rng.below(32)).min(out.len());
                out.drain(at..end);
            }
            5 => {
                // A size, a rate or a count set to an extreme.
                let value: u32 =
                    [0, 1, 2, 0xFF, 0x7FFF, 0xFFFF, 0x7FFF_FFFF, 0xFFFF_FFFF][rng.below(8)];
                let bytes = if rng.below(2) == 0 {
                    value.to_le_bytes()
                } else {
                    value.to_be_bytes()
                };
                for (i, byte) in bytes.iter().enumerate() {
                    if let Some(slot) = out.get_mut(at + i) {
                        *slot = *byte;
                    }
                }
            }
            6 => {
                let end = (at + 1 + rng.below(64)).min(out.len());
                out[at..end].fill([0, 0xFF][rng.below(2)]);
            }
            _ => {
                let len = rng.below(48);
                let junk: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
                out.splice(at..at, junk);
            }
        }
    }
    out
}

/// What audio that was decoded must hold, and what the app does next with it.
fn sound(audio: DecodedAudio, size: usize) -> Result<(), String> {
    if audio.sample_rate == 0 {
        return Err("a sample rate of 0".into());
    }
    if audio.channels.is_empty() {
        return Err("no channel".into());
    }
    let frames = audio.num_frames();
    if audio.channels.iter().any(|channel| channel.len() != frames) {
        return Err("channels of different lengths".into());
    }
    if frames > MOST_FRAMES {
        return Err(format!("{frames} frames out of {size} bytes"));
    }
    if audio
        .channels
        .iter()
        .flatten()
        .any(|sample| !sample.is_finite())
    {
        return Err("a sample that is no number".into());
    }
    // The rate change a project makes to what it imports.
    let clock = Instant::now();
    let rate = audio.sample_rate;
    let changed = into_sample_rate(audio, 48_000);
    if clock.elapsed() > BUDGET {
        return Err(format!(
            "the rate change from {rate} took {:?}",
            clock.elapsed()
        ));
    }
    if let Ok(changed) = changed {
        if changed.num_frames() > MOST_FRAMES {
            return Err(format!(
                "{} frames after the rate change from {rate} of {frames} frames",
                changed.num_frames()
            ));
        }
        if changed
            .channels
            .iter()
            .flatten()
            .any(|sample| !sample.is_finite())
        {
            return Err(format!(
                "a sample that is no number after the rate change from {rate}"
            ));
        }
    }
    Ok(())
}

fn check(name: &str, extension: &str, bytes: &[u8]) -> Result<bool, String> {
    let clock = Instant::now();
    DECODING.set(true);
    let outcome = std::panic::catch_unwind(|| {
        decode_audio_cursor(Cursor::new(bytes.to_vec()), Some(extension))
    });
    DECODING.set(false);
    let took = clock.elapsed();
    match outcome {
        Err(_) => Err(format!("{name}: a panic got out of the decoder")),
        Ok(_) if took > BUDGET => Err(format!("{name}: the decode took {took:?}")),
        Ok(Err(_)) => Ok(false),
        Ok(Ok(audio)) => {
            let result = std::panic::catch_unwind(|| sound(audio, bytes.len()));
            match result {
                Err(_) => Err(format!("{name}: a panic after the decode")),
                Ok(Err(why)) => Err(format!("{name}: {why}")),
                Ok(Ok(())) => Ok(true),
            }
        }
    }
}

thread_local! {
    /// While set, a panic on this thread is the format library's, contained by the decoder.
    static DECODING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn count_panics() {
    // The decoder contains the format library's panics: count them here, and
    // keep them off the output. Any other panic is printed as usual.
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if DECODING.get() {
                CONTAINED_PANICS.fetch_add(1, Ordering::Relaxed);
            } else {
                default(info);
            }
        }));
    });
}

#[test]
fn the_undamaged_originals_decode() {
    for (name, extension, bytes) in seeds() {
        let audio = decode_audio_cursor(Cursor::new(bytes.clone()), Some(extension))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        sound(audio, bytes.len()).unwrap();
    }
}

#[test]
fn files_written_to_be_wrong_never_get_a_panic_out_or_swell() {
    count_panics();
    let failures: Vec<String> = hostile()
        .iter()
        .filter_map(|(name, extension, bytes)| check(name, extension, bytes).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn damaged_audio_files_are_decoded_or_refused_never_a_panic() {
    count_panics();
    let originals: Vec<_> = seeds().into_iter().chain(hostile()).collect();
    let (mut decoded, mut refused, mut failures) = (0_usize, 0_usize, Vec::new());
    for seed in seed_range() {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (name, extension, original) = &originals[rng.below(originals.len())];
        let damaged = wound(original, &mut rng);
        match check(name, extension, &damaged) {
            Ok(true) => decoded += 1,
            Ok(false) => refused += 1,
            Err(why) => failures.push(format!("seed {seed} ({} bytes): {why}", damaged.len())),
        }
    }
    eprintln!(
        "{decoded} decoded, {refused} refused, {} panics contained",
        CONTAINED_PANICS.load(Ordering::Relaxed)
    );
    // Refusing everything, or accepting everything, would pass for the wrong reason.
    assert!(
        decoded > 0 && refused > 0,
        "{decoded} decoded, {refused} refused"
    );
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

/// The paths the app takes on a file it was given: the whole decode, the head
/// of it for a preview, and the length from the header.
#[test]
fn damaged_files_on_disk_are_read_by_every_entry_point_without_a_panic() {
    count_panics();
    let directory = tempfile::tempdir().unwrap();
    let originals = seeds();
    let mut failures = Vec::new();
    for seed in seed_range().take((number("FONIQ_FUZZ_SEEDS", SEEDS) / 4).max(20) as usize) {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (name, extension, original) = &originals[rng.below(originals.len())];
        let damaged = wound(original, &mut rng);
        let path = directory.path().join(format!("{seed}.{extension}"));
        std::fs::write(&path, &damaged).unwrap();
        let clock = Instant::now();
        DECODING.set(true);
        let outcome = std::panic::catch_unwind(|| {
            let whole = decode_audio_file(&path);
            let head = decode_audio_file_head(&path, 1.0);
            let length = probe_seconds(&path);
            (whole.is_ok(), head.map(|a| a.num_frames()).ok(), length)
        });
        match outcome {
            Err(_) => failures.push(format!("seed {seed} ({name}): a panic got out")),
            Ok((_, _, length)) => {
                if length.is_some_and(|seconds| seconds.is_nan() || seconds < 0.0) {
                    failures.push(format!("seed {seed} ({name}): a length of {length:?}"));
                }
            }
        }
        DECODING.set(false);
        if clock.elapsed() > BUDGET {
            failures.push(format!("seed {seed} ({name}): took {:?}", clock.elapsed()));
        }
        let _ = std::fs::remove_file(path);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
