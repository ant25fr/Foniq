//! Exports read back by the application's own decoder.

use super::*;
use crate::file_io::decode_audio_file;

/// A second of two different sines.
fn tones(rate: u32) -> DecodedAudio {
    let channel = |hz: f32, level: f32| -> Vec<f32> {
        (0..rate)
            .map(|frame| level * (frame as f32 * hz * std::f32::consts::TAU / rate as f32).sin())
            .collect()
    };
    DecodedAudio {
        channels: vec![channel(440.0, 0.5), channel(1_000.0, 0.25)],
        sample_rate: rate,
    }
}

fn written(format: ExportFormat, depth: WavBitDepth, audio: &DecodedAudio) -> DecodedAudio {
    let folder = tempfile::tempdir().unwrap();
    let path = folder
        .path()
        .join("stems")
        .join(format!("mix.{}", format.extension()));
    write_audio_file_as(&path, audio, format, depth, "Mix").unwrap();
    decode_audio_file(&path).unwrap()
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn flac_gives_the_samples_back_within_two_steps() {
    let audio = tones(48_000);
    for (depth, step) in [
        (WavBitDepth::Int16, 1.0 / 32_000.0),
        (WavBitDepth::Int24, 1.0 / 8_000_000.0),
        (WavBitDepth::Float32, 1.0 / 8_000_000.0),
    ] {
        let read = written(ExportFormat::Flac, depth, &audio);
        assert_eq!((read.sample_rate, read.num_channels()), (48_000, 2));
        assert_eq!(read.num_frames(), audio.num_frames());
        for (read, source) in read.channels.iter().zip(&audio.channels) {
            let worst = read
                .iter()
                .zip(source)
                .fold(0.0f32, |worst, (a, b)| worst.max((a - b).abs()));
            assert!(worst <= step * 2.0, "{depth:?}: {worst}");
        }
    }
}

#[test]
fn mp3_keeps_each_channel_s_level_and_length() {
    let audio = tones(44_100);
    let read = written(ExportFormat::Mp3, WavBitDepth::Int16, &audio);
    assert_eq!((read.sample_rate, read.num_channels()), (44_100, 2));
    // The codec pads its start and end by a few thousand frames at most.
    assert!(read.num_frames() >= audio.num_frames());
    assert!(read.num_frames() < audio.num_frames() + 5_000);
    for (read, source) in read.channels.iter().zip(&audio.channels) {
        let middle = &read[8_000..36_000];
        assert!((rms(middle) / rms(source) - 1.0).abs() < 0.05);
    }
}

#[test]
fn mp3_converts_a_rate_it_cannot_carry() {
    let read = written(ExportFormat::Mp3, WavBitDepth::Int16, &tones(96_000));
    assert!(read.sample_rate <= 48_000, "{}", read.sample_rate);
    let seconds = read.num_frames() as f32 / read.sample_rate as f32;
    assert!((1.0..1.2).contains(&seconds), "{seconds}");
}

#[test]
fn what_is_not_a_number_is_written_as_silence() {
    let audio = DecodedAudio {
        channels: vec![vec![f32::NAN; 4_096], vec![2.0; 4_096]],
        sample_rate: 48_000,
    };
    let read = written(ExportFormat::Flac, WavBitDepth::Int16, &audio);
    assert!(read.channels[0].iter().all(|s| *s == 0.0));
    assert!(read.channels[1].iter().all(|s| (0.99..=1.0).contains(s)));
}

#[test]
fn integer_exports_are_dithered_but_silence_stays_silent() {
    // A tone a third of a 16-bit step high: plain rounding would erase it.
    let step = 1.0 / f32::from(i16::MAX);
    let quiet = DecodedAudio {
        channels: vec![(0..48_000)
            .map(|i| {
                if i < 4_800 {
                    0.0
                } else {
                    0.33 * step * (i as f32 * 0.13).sin()
                }
            })
            .collect()],
        sample_rate: 48_000,
    };
    for format in [ExportFormat::Wav, ExportFormat::Flac] {
        let read = written(format, WavBitDepth::Int16, &quiet);
        let samples = &read.channels[0];
        assert!(samples[..4_800].iter().all(|s| *s == 0.0));
        let (mut with, mut power) = (0.0f64, 0.0f64);
        for (read, source) in samples[4_800..].iter().zip(&quiet.channels[0][4_800..]) {
            with += f64::from(*read) * f64::from(*source);
            power += f64::from(*source) * f64::from(*source);
        }
        // What comes back still follows the tone, at its level.
        assert!(
            (with / power - 1.0).abs() < 0.2,
            "{format:?}: {}",
            with / power
        );
    }
    // The same audio draws the same noise.
    let once = written(ExportFormat::Wav, WavBitDepth::Int16, &quiet);
    let again = written(ExportFormat::Wav, WavBitDepth::Int16, &quiet);
    assert_eq!(once.channels, again.channels);
}

#[test]
fn an_mp3_carries_its_title() {
    let bytes = encode_mp3(&tones(44_100), "Night Drive").unwrap();
    assert_eq!(&bytes[..3], b"ID3");
    assert!(bytes.windows(11).any(|window| window == b"Night Drive"));
    assert_ne!(&encode_mp3(&tones(44_100), "").unwrap()[..3], b"ID3");
}

#[test]
fn a_file_name_names_its_format() {
    let of = |name: &str| ExportFormat::from_path(std::path::Path::new(name));
    assert_eq!(of("a/b.FLAC"), Some(ExportFormat::Flac));
    assert_eq!(of("mix.mp3"), Some(ExportFormat::Mp3));
    assert_eq!(of("mix.wav"), Some(ExportFormat::Wav));
    assert_eq!(of("mix"), None);
    assert_eq!(of("v1.2 mix.final"), None);
}

#[test]
fn dithering_can_be_turned_off_or_shaped() {
    use vibez_core::wav_depth::Dither;

    // A level a third of a 16-bit step: rounding alone loses it.
    let quiet = DecodedAudio {
        channels: vec![vec![0.33 / f32::from(i16::MAX); 96_000]],
        sample_rate: 48_000,
    };
    let folder = tempfile::tempdir().unwrap();
    let written = |dither| {
        let path = folder.path().join(format!("{dither:?}.wav"));
        let settings = (WavBitDepth::Int16, dither);
        write_audio_file_dithered(&path, &quiet, ExportFormat::Wav, settings, "").unwrap();
        let bytes = std::fs::read(&path).unwrap();
        bytes[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| f64::from(i16::from_le_bytes([pair[0], pair[1]])))
            .collect::<Vec<_>>()
    };
    assert!(written(Dither::Off).iter().all(|&step| step == 0.0));
    let mean = |steps: &[f64]| steps.iter().sum::<f64>() / steps.len() as f64;
    // The error left after dropping the level, heard through a crude low-pass:
    // shaping leaves less of it low down.
    let low = |steps: &[f64]| {
        let error: Vec<f64> = steps.iter().map(|step| step - 0.33).collect();
        error
            .as_chunks::<64>()
            .0
            .iter()
            .map(|run| run.iter().sum::<f64>().powi(2))
            .sum::<f64>()
    };
    let (flat, shaped) = (written(Dither::Triangular), written(Dither::Shaped));
    assert!((mean(&flat) - 0.33).abs() < 0.02, "{}", mean(&flat));
    assert!((mean(&shaped) - 0.33).abs() < 0.02, "{}", mean(&shaped));
    assert!(
        low(&shaped) < low(&flat) / 5.0,
        "{} {}",
        low(&shaped),
        low(&flat)
    );
}
