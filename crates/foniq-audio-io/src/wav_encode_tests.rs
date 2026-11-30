//! Tests of the WAV writer in each sample format.

use super::*;
use crate::file_io::decode_audio_file;

fn mono(samples: &[f32]) -> DecodedAudio {
    DecodedAudio {
        channels: vec![samples.to_vec()],
        sample_rate: 48_000,
    }
}

fn read_back(audio: &DecodedAudio, depth: WavBitDepth) -> Vec<f32> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("export.wav");
    write_wav_file_as(&path, audio, depth).unwrap();
    let decoded = decode_audio_file(&path).unwrap();
    assert_eq!(decoded.sample_rate, audio.sample_rate);
    decoded.channels[0].clone()
}

#[test]
fn every_depth_reads_back_within_its_precision() {
    // An odd number of frames, so 24-bit mono needs its padding byte.
    let audio = mono(&[0.0, 0.5, -0.5, 0.123_456_7, -1.0]);
    for (depth, tolerance) in [
        (WavBitDepth::Int16, 1.0 / 16_000.0),
        (WavBitDepth::Int24, 1.0 / 4_000_000.0),
        (WavBitDepth::Float32, 0.0),
    ] {
        let read = read_back(&audio, depth);
        assert_eq!(read.len(), 5, "{depth:?}");
        for (got, wanted) in read.iter().zip(&audio.channels[0]) {
            assert!(
                (got - wanted).abs() <= tolerance,
                "{depth:?} {got} {wanted}"
            );
        }
    }
}

#[test]
fn only_float_keeps_levels_above_full_scale() {
    let audio = mono(&[1.5, -2.0]);
    assert_eq!(read_back(&audio, WavBitDepth::Float32), vec![1.5, -2.0]);
    let clipped = read_back(&audio, WavBitDepth::Int24);
    assert!((clipped[0] - 1.0).abs() < 1e-5 && (clipped[1] + 1.0).abs() < 1e-5);
}

#[test]
fn headers_state_the_format_and_the_padded_size() {
    let audio = mono(&[0.25]);
    let pcm = encode_wav_as(&audio, WavBitDepth::Int24);
    assert_eq!(&pcm[20..22], &1u16.to_le_bytes());
    assert_eq!(&pcm[34..36], &24u16.to_le_bytes());
    assert_eq!(pcm.len() % 2, 0);
    let float = encode_wav_as(&audio, WavBitDepth::Float32);
    assert_eq!(&float[20..22], &3u16.to_le_bytes());
    assert_eq!(&float[38..42], b"fact");
    for bytes in [pcm, float] {
        let stated = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        assert_eq!(stated as usize, bytes.len() - 8);
    }
}

#[test]
fn samples_that_are_not_numbers_become_silence() {
    let audio = mono(&[f32::NAN, f32::INFINITY]);
    assert_eq!(read_back(&audio, WavBitDepth::Float32), vec![0.0, 0.0]);
}
