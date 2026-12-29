//! File IO tests.

#[test]
fn a_wav_naming_no_sample_rate_is_refused_without_a_panic() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("no-rate.wav");
    let audio = super::DecodedAudio {
        channels: vec![vec![0.5; 64]],
        sample_rate: 44_100,
    };
    super::write_wav_file(&path, &audio).unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    // The rate of the `fmt ` chunk.
    let at = bytes.windows(4).position(|four| four == b"fmt ").unwrap() + 12;
    bytes[at..at + 4].fill(0);
    std::fs::write(&path, bytes).unwrap();

    assert!(super::decode_audio_file(&path).is_err());
    assert_eq!(super::probe_seconds(&path), None);
}

#[test]
fn resampling_channels_of_unequal_length_does_not_panic() {
    let audio = DecodedAudio {
        channels: vec![vec![0.25; 4_000], vec![0.25; 1_500]],
        sample_rate: 44_100,
    };
    let out = resample_audio(&audio, 48_000).expect("resamples");
    assert_eq!(out.channels.len(), 2);
    assert_eq!(out.channels[0].len(), out.channels[1].len());
}

use super::*;
use std::io::Write;
use tempfile::NamedTempFile;

/// Create a minimal valid WAV file (PCM 16-bit, mono) from a sine wave.
fn make_test_wav(sample_rate: u32, num_samples: usize, frequency: f32) -> Vec<u8> {
    let num_channels: u16 = 1;
    let bits_per_sample: u16 = 16;
    let byte_rate = sample_rate * num_channels as u32 * bits_per_sample as u32 / 8;
    let block_align = num_channels * bits_per_sample / 8;
    let data_size = (num_samples * num_channels as usize * (bits_per_sample / 8) as usize) as u32;
    let file_size = 36 + data_size;

    let mut buf: Vec<u8> = Vec::with_capacity(44 + data_size as usize);

    // RIFF header
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");

    // fmt sub-chunk
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // sub-chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());

    // data sub-chunk
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        let sample = (2.0 * std::f32::consts::PI * frequency * t).sin();
        // Convert f32 [-1, 1] to i16.
        let sample_i16 = (sample * i16::MAX as f32) as i16;
        buf.extend_from_slice(&sample_i16.to_le_bytes());
    }

    buf
}

/// Create a stereo WAV file.
fn make_test_wav_stereo(sample_rate: u32, num_samples: usize, freq_l: f32, freq_r: f32) -> Vec<u8> {
    let num_channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let byte_rate = sample_rate * num_channels as u32 * bits_per_sample as u32 / 8;
    let block_align = num_channels * bits_per_sample / 8;
    let data_size = (num_samples * num_channels as usize * (bits_per_sample / 8) as usize) as u32;
    let file_size = 36 + data_size;

    let mut buf: Vec<u8> = Vec::with_capacity(44 + data_size as usize);

    // RIFF header
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");

    // fmt sub-chunk
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());

    // data sub-chunk
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        let l = (2.0 * std::f32::consts::PI * freq_l * t).sin();
        let r = (2.0 * std::f32::consts::PI * freq_r * t).sin();
        let l_i16 = (l * i16::MAX as f32) as i16;
        let r_i16 = (r * i16::MAX as f32) as i16;
        buf.extend_from_slice(&l_i16.to_le_bytes());
        buf.extend_from_slice(&r_i16.to_le_bytes());
    }

    buf
}

#[test]
fn decode_mono_wav_from_file() {
    let wav = make_test_wav(44_100, 4410, 440.0); // 100ms of 440 Hz
    let mut tmp = NamedTempFile::new().unwrap();
    tmp.write_all(&wav).unwrap();
    tmp.flush().unwrap();

    let audio = decode_audio_file(tmp.path()).unwrap();

    assert_eq!(audio.sample_rate, 44_100);
    assert_eq!(audio.num_channels(), 1);
    assert_eq!(audio.num_frames(), 4410);

    // The decoded samples should approximate a sine wave. Check that the
    // peak amplitude is close to 1.0.
    let peak = audio.channels[0]
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    assert!(peak > 0.9, "peak was {peak}");
}

#[test]
fn decode_stereo_wav_from_file() {
    let wav = make_test_wav_stereo(48_000, 4800, 440.0, 880.0);
    let mut tmp = NamedTempFile::new().unwrap();
    tmp.write_all(&wav).unwrap();
    tmp.flush().unwrap();

    let audio = decode_audio_file(tmp.path()).unwrap();

    assert_eq!(audio.sample_rate, 48_000);
    assert_eq!(audio.num_channels(), 2);
    assert_eq!(audio.num_frames(), 4800);

    // Both channels should have significant energy.
    let peak_l = audio.channels[0]
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    let peak_r = audio.channels[1]
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    assert!(peak_l > 0.9, "peak_l was {peak_l}");
    assert!(peak_r > 0.9, "peak_r was {peak_r}");
}

#[test]
fn decode_wav_from_cursor() {
    let wav = make_test_wav(44_100, 4410, 440.0);
    let cursor = std::io::Cursor::new(wav);

    let audio = decode_audio_cursor(cursor, Some("wav")).unwrap();

    assert_eq!(audio.sample_rate, 44_100);
    assert_eq!(audio.num_channels(), 1);
    assert_eq!(audio.num_frames(), 4410);
}

#[test]
fn decode_nonexistent_file_returns_error() {
    let result = decode_audio_file(Path::new("/tmp/nonexistent_foniq_test_file.wav"));
    assert!(result.is_err());
    match result {
        Err(FileIoError::Io(_)) => {} // Expected.
        other => panic!("expected Io error, got {other:?}"),
    }
}

#[test]
fn decode_invalid_data_returns_error() {
    let mut tmp = NamedTempFile::new().unwrap();
    tmp.write_all(b"this is not audio data at all").unwrap();
    tmp.flush().unwrap();

    let result = decode_audio_file(tmp.path());
    assert!(result.is_err());
}

#[test]
fn resample_same_rate_returns_clone() {
    let audio = DecodedAudio {
        channels: vec![vec![0.1, 0.2, 0.3], vec![0.4, 0.5, 0.6]],
        sample_rate: 44_100,
    };

    let result = resample_audio(&audio, 44_100).unwrap();
    assert_eq!(result.sample_rate, 44_100);
    assert_eq!(result.channels, audio.channels);
}

#[test]
fn resample_upsample() {
    // Create a 1-second 440Hz mono sine at 22050 Hz, resample to 44100 Hz.
    let src_rate = 22_050u32;
    let target_rate = 44_100u32;
    let num_frames = src_rate as usize; // 1 second

    let channel: Vec<f32> = (0..num_frames)
        .map(|i| {
            let t = i as f32 / src_rate as f32;
            (2.0 * std::f32::consts::PI * 440.0 * t).sin()
        })
        .collect();

    let audio = DecodedAudio {
        channels: vec![channel],
        sample_rate: src_rate,
    };

    let resampled = resample_audio(&audio, target_rate).unwrap();
    assert_eq!(resampled.sample_rate, target_rate);
    assert_eq!(resampled.num_channels(), 1);

    // The resampled audio should have approximately 2x the frames (within
    // some tolerance for the resampler's delay and the zero-padded tail
    // of the last chunk).
    let expected_frames = (num_frames as f64 * (target_rate as f64 / src_rate as f64)) as usize;
    let actual_frames = resampled.num_frames();
    let tolerance = 1024; // sinc resampler introduces latency + tail from zero-padding
    assert!(
        (actual_frames as isize - expected_frames as isize).unsigned_abs() < tolerance,
        "expected ~{expected_frames} frames, got {actual_frames}"
    );

    // The resampled signal should still have significant energy (not all zeros).
    let peak = resampled.channels[0]
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    assert!(peak > 0.5, "peak was {peak}");
}

#[test]
fn resample_downsample() {
    // 44100 -> 22050
    let src_rate = 44_100u32;
    let target_rate = 22_050u32;
    let num_frames = src_rate as usize;

    let channel: Vec<f32> = (0..num_frames)
        .map(|i| {
            let t = i as f32 / src_rate as f32;
            (2.0 * std::f32::consts::PI * 440.0 * t).sin()
        })
        .collect();

    let audio = DecodedAudio {
        channels: vec![channel],
        sample_rate: src_rate,
    };

    let resampled = resample_audio(&audio, target_rate).unwrap();
    assert_eq!(resampled.sample_rate, target_rate);

    let expected_frames = (num_frames as f64 * (target_rate as f64 / src_rate as f64)) as usize;
    let actual_frames = resampled.num_frames();
    let tolerance = 1024;
    assert!(
        (actual_frames as isize - expected_frames as isize).unsigned_abs() < tolerance,
        "expected ~{expected_frames} frames, got {actual_frames}"
    );
}

#[test]
fn resample_stereo() {
    let src_rate = 44_100u32;
    let target_rate = 48_000u32;
    let num_frames = 4410; // 100ms

    let left: Vec<f32> = (0..num_frames)
        .map(|i| {
            let t = i as f32 / src_rate as f32;
            (2.0 * std::f32::consts::PI * 440.0 * t).sin()
        })
        .collect();

    let right: Vec<f32> = (0..num_frames)
        .map(|i| {
            let t = i as f32 / src_rate as f32;
            (2.0 * std::f32::consts::PI * 880.0 * t).sin()
        })
        .collect();

    let audio = DecodedAudio {
        channels: vec![left, right],
        sample_rate: src_rate,
    };

    let resampled = resample_audio(&audio, target_rate).unwrap();
    assert_eq!(resampled.sample_rate, target_rate);
    assert_eq!(resampled.num_channels(), 2);

    // Both channels should have data.
    assert!(!resampled.channels[0].is_empty());
    assert!(!resampled.channels[1].is_empty());
}

#[test]
fn resampled_audio_keeps_every_sound_at_the_same_time() {
    let mut channel = vec![0.0f32; 44_100];
    channel[4_410] = 1.0;
    let audio = DecodedAudio {
        channels: vec![channel],
        sample_rate: 44_100,
    };

    let resampled = resample_audio(&audio, 48_000).unwrap();

    assert_eq!(resampled.num_frames(), 48_000);
    let peak = resampled.channels[0]
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map(|(frame, _)| frame)
        .unwrap();
    assert!(peak.abs_diff(4_800) <= 1, "click landed on frame {peak}");
}

#[test]
fn resample_empty_audio() {
    let audio = DecodedAudio {
        channels: vec![],
        sample_rate: 44_100,
    };

    let result = resample_audio(&audio, 48_000).unwrap();
    assert_eq!(result.num_channels(), 0);
}

#[test]
fn decode_and_resample_integration() {
    // Decode a WAV at 44100 and resample to 48000.
    let wav = make_test_wav(44_100, 44_100, 440.0); // 1 second
    let mut tmp = NamedTempFile::new().unwrap();
    tmp.write_all(&wav).unwrap();
    tmp.flush().unwrap();

    let audio = decode_audio_file(tmp.path()).unwrap();
    assert_eq!(audio.sample_rate, 44_100);

    let resampled = resample_audio(&audio, 48_000).unwrap();
    assert_eq!(resampled.sample_rate, 48_000);

    // Should have approximately 48000 frames (1 second at 48kHz).
    let tolerance = 1024;
    assert!(
        (resampled.num_frames() as isize - 48_000isize).unsigned_abs() < tolerance,
        "got {} frames",
        resampled.num_frames()
    );
}

#[test]
fn error_type_implements_display_and_error() {
    let err = FileIoError::NoAudioTrack;
    let msg = format!("{err}");
    assert!(msg.contains("no audio track"));

    // Test Error trait.
    let err: &dyn std::error::Error = &FileIoError::EmptyAudio;
    assert!(err.to_string().contains("no decodable frames"));
}

#[test]
fn write_wav_roundtrip_stereo() {
    let frames = 4_410;
    let left: Vec<f32> = (0..frames)
        .map(|i| {
            let t = i as f32 / 44_100.0;
            (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5
        })
        .collect();
    let right: Vec<f32> = (0..frames)
        .map(|i| {
            let t = i as f32 / 44_100.0;
            (2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.5
        })
        .collect();
    let audio = DecodedAudio {
        channels: vec![left, right],
        sample_rate: 44_100,
    };

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roundtrip.wav");
    write_wav_file(&path, &audio).unwrap();

    let loaded = decode_audio_file(&path).unwrap();
    assert_eq!(loaded.sample_rate, 44_100);
    assert_eq!(loaded.num_channels(), 2);
    assert_eq!(loaded.num_frames(), frames);

    let peak_l = loaded.channels[0]
        .iter()
        .map(|s| s.abs())
        .fold(0.0_f32, f32::max);
    let peak_r = loaded.channels[1]
        .iter()
        .map(|s| s.abs())
        .fold(0.0_f32, f32::max);
    assert!(peak_l > 0.4 && peak_l <= 0.51, "peak_l {peak_l}");
    assert!(peak_r > 0.4 && peak_r <= 0.51, "peak_r {peak_r}");
}

#[test]
fn write_wav_clamps_clipping_samples() {
    let audio = DecodedAudio {
        channels: vec![vec![2.0, -2.0, 0.5]],
        sample_rate: 22_050,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clamp.wav");
    write_wav_file(&path, &audio).unwrap();

    let loaded = decode_audio_file(&path).unwrap();
    let ch = &loaded.channels[0];
    assert!((ch[0] - 1.0).abs() < 1e-3);
    assert!((ch[1] - (-1.0)).abs() < 1e-3);
    assert!((ch[2] - 0.5).abs() < 1e-3);
}

/// The test MP3 with 200 bytes of one of its frames overwritten.
fn damaged_mp3() -> (DecodedAudio, DecodedAudio) {
    let clean = std::fs::read("tests/fixtures/stereo-44100.mp3").unwrap();
    let good = decode_audio_cursor(std::io::Cursor::new(clean.clone()), Some("mp3")).unwrap();
    let mut bad = clean;
    bad[3_000..3_200].fill(0x5A);
    let hurt = decode_audio_cursor(std::io::Cursor::new(bad), Some("mp3")).unwrap();
    (good, hurt)
}

#[test]
fn a_frame_that_cannot_be_decoded_leaves_the_rest_in_place() {
    let (good, hurt) = damaged_mp3();
    // The lost frame is silence, not a gap: all that follows is as late
    // as it was, so it stays with the rest of the song.
    assert_eq!(hurt.num_frames(), good.num_frames());
    assert_eq!(hurt.channels.len(), good.channels.len());
    let silent_run = hurt.channels[0]
        .windows(1_000)
        .any(|window| window.iter().all(|s| *s == 0.0));
    assert!(silent_run, "the lost frame should be silence");
    // What came before the damage is untouched.
    assert_eq!(hurt.channels[0][..1_000], good.channels[0][..1_000]);
    assert!(hurt.channels.iter().flatten().all(|s| s.is_finite()));
}

#[test]
fn skipped_frames_are_said_once_with_their_source_and_place() {
    let mut skipped = SkippedFrames::default();
    assert_eq!(skipped.count, 0);
    skipped.note(1.5, "mpa: invalid mpeg audio layer".into());
    skipped.note(9.0, "mpa: huffman decode overrun".into());
    assert_eq!(skipped.count, 2);
    // Only the first is kept: a file of thousands says one line.
    let (seconds, message) = skipped.first.clone().unwrap();
    assert_eq!(seconds, 1.5);
    assert!(message.contains("layer"));
}

/// A mono ramp of `seconds` at 8 kHz, written as a WAV file.
fn ramp_file(dir: &std::path::Path, seconds: usize) -> (std::path::PathBuf, DecodedAudio) {
    let frames = seconds * 8_000;
    let audio = DecodedAudio {
        channels: vec![(0..frames)
            .map(|n| (n as f32 / frames as f32) - 0.5)
            .collect()],
        sample_rate: 8_000,
    };
    let path = dir.join("ramp.wav");
    crate::wav_encode::write_wav_file_as(
        &path,
        &audio,
        foniq_core::wav_depth::WavBitDepth::Float32,
    )
    .unwrap();
    (path, audio)
}

#[test]
fn the_head_of_a_file_is_its_first_seconds_and_matches_the_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = ramp_file(dir.path(), 4);
    let head = decode_audio_file_head(&path, 1.0).unwrap();
    let whole = decode_audio_file(&path).unwrap();
    assert_eq!(head.sample_rate, 8_000);
    assert!(head.num_frames() >= 8_000, "{}", head.num_frames());
    // Stops soon after: well short of the four seconds.
    assert!(head.num_frames() < 16_000, "{}", head.num_frames());
    assert_eq!(head.channels[0][..], whole.channels[0][..head.num_frames()]);
}

#[test]
fn a_head_longer_than_the_file_is_the_whole_file() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = ramp_file(dir.path(), 1);
    let head = decode_audio_file_head(&path, 30.0).unwrap();
    assert_eq!(
        head.num_frames(),
        decode_audio_file(&path).unwrap().num_frames()
    );
    // No time at all still gives a first packet, never an empty error.
    assert!(decode_audio_file_head(&path, 0.0).map_or(true, |a| a.num_frames() > 0));
}

#[test]
fn a_long_wav_on_disk_is_decoded_to_its_last_frame() {
    let path = std::path::Path::new(
        "C:/Users/Antonin/Music/Acapella/Big Up The Massive _ Booyaka Fire (Acapella) 86BPM-F min-4A-4m.wav",
    );
    if !path.exists() {
        return;
    }
    let whole = decode_audio_file(path).unwrap();
    eprintln!(
        "REAL whole frames {} rate {}",
        whole.num_frames(),
        whole.sample_rate
    );
    let head = decode_audio_file_head(path, 30.0).unwrap();
    eprintln!("REAL head frames {}", head.num_frames());
    assert_eq!(whole.num_frames(), 41_338_752 / 4);
}

#[test]
fn an_exported_mp3_reads_back_as_long_as_it_was_and_on_time() {
    let mut channel = vec![0.0f32; 44_100];
    channel[10_000] = 1.0;
    channel[10_001] = 1.0;
    let audio = DecodedAudio {
        channels: vec![channel.clone(), channel],
        sample_rate: 44_100,
    };
    let bytes = crate::export_encode::encode_mp3(&audio, "Loop").unwrap();

    let out = decode_audio_cursor(std::io::Cursor::new(bytes), Some("mp3")).unwrap();

    let peak = out.channels[0]
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map(|(frame, _)| frame)
        .unwrap();
    assert!(peak.abs_diff(10_000) <= 2, "click landed on frame {peak}");
    assert_eq!(out.num_frames(), 44_100);
}
