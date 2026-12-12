//! Writing audio as WAV files, in 16-bit, 24-bit or 32-bit float samples.

use std::path::Path;

use foniq_core::wav_depth::WavBitDepth;

use crate::file_io::{DecodedAudio, FileIoError};

const FORMAT_PCM: u16 = 1;
const FORMAT_IEEE_FLOAT: u16 = 3;
const INT24_MAX: f32 = 8_388_607.0;

/// Write `audio` to `path` as 16-bit PCM, creating the folder if needed.
pub fn write_wav_file(path: &Path, audio: &DecodedAudio) -> Result<(), FileIoError> {
    write_wav_file_as(path, audio, WavBitDepth::Int16)
}

/// Write `audio` to `path` in `depth`, creating the folder if needed.
pub fn write_wav_file_as(
    path: &Path,
    audio: &DecodedAudio,
    depth: WavBitDepth,
) -> Result<(), FileIoError> {
    check_wav_size(audio, depth)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    foniq_core::saved_file::replace_file(path, &encode_wav_as(audio, depth))?;
    Ok(())
}

/// Refuses audio too long for a WAV file, which states its sizes in 32 bits.
pub(crate) fn check_wav_size(audio: &DecodedAudio, depth: WavBitDepth) -> Result<(), FileIoError> {
    let bytes = audio.num_channels().max(1) as u64
        * audio.num_frames() as u64
        * u64::from(depth.bits() / 8);
    if bytes > u64::from(u32::MAX) - 64 {
        return Err(FileIoError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the audio is too long for a WAV file (4 GB limit)",
        )));
    }
    Ok(())
}

/// Encode a [`DecodedAudio`] buffer as 16-bit PCM WAV bytes in memory.
/// Completed recordings use this to stage the exact bytes directly without a
/// temporary file and second filesystem read.
pub fn encode_wav(audio: &DecodedAudio) -> Vec<u8> {
    encode_wav_as(audio, WavBitDepth::Int16)
}

/// Encode `audio` as WAV bytes in `depth`. Integer formats clip at full scale;
/// float keeps the level. Samples that are not numbers become silence.
pub fn encode_wav_as(audio: &DecodedAudio, depth: WavBitDepth) -> Vec<u8> {
    let channels = audio.num_channels().max(1) as u16;
    let frames = audio.num_frames();
    let float = depth == WavBitDepth::Float32;
    let bits = depth.bits();
    let block_align = channels * (bits / 8);
    let byte_rate = audio.sample_rate * u32::from(block_align);
    let data_size = (frames * usize::from(block_align)) as u32;
    // Chunks start on even offsets.
    let padding = data_size % 2;
    // Formats other than PCM carry an extension size and a "fact" chunk.
    let format_size: u32 = if float { 18 } else { 16 };
    let fact_size: u32 = if float { 12 } else { 0 };
    let riff_size = 4 + (8 + format_size) + fact_size + (8 + data_size + padding);

    let mut buf = Vec::with_capacity(8 + riff_size as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");

    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&format_size.to_le_bytes());
    let format = if float { FORMAT_IEEE_FLOAT } else { FORMAT_PCM };
    buf.extend_from_slice(&format.to_le_bytes());
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&audio.sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits.to_le_bytes());
    if float {
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(b"fact");
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&(frames as u32).to_le_bytes());
    }

    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());
    let slices: Vec<&[f32]> = (0..usize::from(channels))
        .map(|channel| audio.channels.get(channel).map_or(&[][..], Vec::as_slice))
        .collect();
    for frame in 0..frames {
        for samples in &slices {
            let sample = samples.get(frame).copied().unwrap_or(0.0);
            let sample = if sample.is_finite() { sample } else { 0.0 };
            let full_scale = sample.clamp(-1.0, 1.0);
            match depth {
                WavBitDepth::Int16 => {
                    let value = (full_scale * f32::from(i16::MAX)).round() as i16;
                    buf.extend_from_slice(&value.to_le_bytes());
                }
                WavBitDepth::Int24 => {
                    let value = (full_scale * INT24_MAX).round() as i32;
                    buf.extend_from_slice(&value.to_le_bytes()[..3]);
                }
                WavBitDepth::Float32 => buf.extend_from_slice(&sample.to_le_bytes()),
            }
        }
    }
    if padding == 1 {
        buf.push(0);
    }
    buf
}

#[cfg(test)]
#[path = "wav_encode_tests.rs"]
mod tests;
