//! Writing an export as a WAV, FLAC or MP3 file.

use std::path::Path;

use foniq_core::wav_depth::{Dither, ExportFormat, ExportSettings, Mp3Rate, WavBitDepth};

use crate::export_tags::{tag_flac, tag_mp3, tag_wav, year_of, Tags};

use crate::file_io::{DecodedAudio, FileIoError};

/// The highest sample a 24-bit file holds.
const INT24_MAX: f32 = 8_388_607.0;

fn invalid(reason: impl std::fmt::Display) -> FileIoError {
    FileIoError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        reason.to_string(),
    ))
}

/// [`write_audio_file_dithered`] with the usual triangular dither.
pub fn write_audio_file_as(
    path: &Path,
    audio: &DecodedAudio,
    format: ExportFormat,
    depth: WavBitDepth,
    title: &str,
) -> Result<(), FileIoError> {
    write_audio_file_dithered(path, audio, format, (depth, Dither::default()), title)
}

/// Write `audio` to `path` as `format`, creating the folder if needed. The
/// settings give the sample format of WAV and FLAC, dithered when it holds
/// integers, the bit rate of MP3 and the artist. `title` and the artist are
/// written into the file's tags.
pub fn write_audio_file_dithered(
    path: &Path,
    audio: &DecodedAudio,
    format: ExportFormat,
    settings: impl Into<ExportSettings>,
    title: &str,
) -> Result<(), FileIoError> {
    let ExportSettings {
        depth,
        dither,
        mp3_rate,
        artist,
    } = settings.into();
    let dithering = match (format, depth) {
        (ExportFormat::Mp3, _) | (ExportFormat::Wav, WavBitDepth::Float32) => None,
        (_, WavBitDepth::Int16) => Some(f32::from(i16::MAX)),
        _ => Some(INT24_MAX),
    };
    let dithered = dithering
        .filter(|_| dither != Dither::Off)
        .map(|full_scale| dithered(audio, full_scale, dither == Dither::Shaped));
    let audio = dithered.as_ref().unwrap_or(audio);
    let tags = Tags {
        title,
        artist: artist.trim(),
        year: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|since| year_of(since.as_secs())),
    };
    let bytes = match format {
        ExportFormat::Wav => {
            crate::wav_encode::check_wav_size(audio, depth)?;
            tag_wav(crate::wav_encode::encode_wav_as(audio, depth), tags)
        }
        ExportFormat::Flac => tag_flac(encode_flac(audio, depth)?, tags),
        ExportFormat::Mp3 => tag_mp3(mp3_frames(audio, mp3_rate)?, tags),
    };
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    foniq_core::saved_file::replace_file(path, &bytes)?;
    Ok(())
}

/// `audio` with the noise that frees its rounding from the signal: the sum of
/// two even draws, up to one step of a format whose full scale is
/// `full_scale` steps. Digital silence stays silent, and the same audio always
/// draws the same noise. When `shaped`, the samples are rounded here, each
/// carrying the error of the one before it: that moves the error up the
/// spectrum.
fn dithered(audio: &DecodedAudio, full_scale: f32, shaped: bool) -> DecodedAudio {
    let channels = audio
        .channels
        .iter()
        .enumerate()
        .map(|(channel, samples)| {
            // SplitMix64, started apart on each channel.
            let mut state = 0x5176_7AF1_u64.wrapping_mul(channel as u64 + 1);
            let mut draw = move || {
                state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut mixed = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                ((mixed ^ (mixed >> 31)) >> 40) as f32 / (1u32 << 24) as f32
            };
            // The rounding error of the last sample, in steps.
            let mut error = 0.0_f64;
            samples
                .iter()
                .map(|&sample| {
                    let noise = draw() - draw();
                    if sample == 0.0 {
                        error = 0.0;
                        sample
                    } else if shaped && sample.is_finite() {
                        let scale = f64::from(full_scale);
                        let wanted = f64::from(sample.clamp(-1.0, 1.0)) * scale - error;
                        let step = (wanted + f64::from(noise)).round().clamp(-scale, scale);
                        // A sample held at full scale carries nothing over.
                        error = (step - wanted).clamp(-2.0, 2.0);
                        (step / scale) as f32
                    } else {
                        sample + noise / full_scale
                    }
                })
                .collect()
        })
        .collect();
    DecodedAudio {
        channels,
        sample_rate: audio.sample_rate,
    }
}

/// The first two channels of `audio`, or its one, with what is not a number
/// as silence and the rest within full scale.
fn heard(audio: &DecodedAudio) -> Vec<Vec<f32>> {
    let frames = audio.num_frames();
    (0..audio.num_channels().clamp(1, 2))
        .map(|channel| {
            let samples = audio.channels.get(channel);
            (0..frames)
                .map(|frame| {
                    let sample = samples.and_then(|s| s.get(frame)).copied().unwrap_or(0.0);
                    if sample.is_finite() {
                        sample.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .collect()
        })
        .collect()
}

/// FLAC bytes in 16 bits, or in 24 for the deeper formats: FLAC holds no
/// float samples.
pub fn encode_flac(audio: &DecodedAudio, depth: WavBitDepth) -> Result<Vec<u8>, FileIoError> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;

    let channels = heard(audio);
    let frames = audio.num_frames();
    let (bits, full_scale) = match depth {
        WavBitDepth::Int16 => (16, f32::from(i16::MAX)),
        WavBitDepth::Int24 | WavBitDepth::Float32 => (24, INT24_MAX),
    };
    let mut samples = Vec::with_capacity(frames * channels.len());
    for frame in 0..frames {
        for channel in &channels {
            samples.push((channel[frame] * full_scale).round() as i32);
        }
    }
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|(_, error)| invalid(format!("FLAC settings: {error}")))?;
    let source = flacenc::source::MemSource::from_samples(
        &samples,
        channels.len(),
        bits,
        audio.sample_rate as usize,
    );
    let block = config.block_size;
    let mut stream = flacenc::encode_with_fixed_block_size(&config, source, block)
        .map_err(|error| invalid(format!("FLAC encoding: {error}")))?;
    // The format's smallest block leaves the last, shorter one out. Counting
    // it would announce blocks of varying size, which some readers then
    // refuse to find.
    stream
        .stream_info_mut()
        .set_block_sizes(block, block)
        .map_err(|error| invalid(format!("FLAC block size: {error}")))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|error| invalid(format!("FLAC writing: {error}")))?;
    Ok(sink.into_inner())
}

#[cfg(test)]
/// MP3 bytes at 320 kbit/s, tagged with `title`.
pub fn encode_mp3(audio: &DecodedAudio, title: &str) -> Result<Vec<u8>, FileIoError> {
    let tags = Tags {
        title,
        ..Tags::default()
    };
    Ok(tag_mp3(mp3_frames(audio, Mp3Rate::default())?, tags))
}

/// The frames of an MP3 at `rate`. Rates MP3 cannot carry are converted by
/// the encoder.
fn mp3_frames(audio: &DecodedAudio, rate: Mp3Rate) -> Result<Vec<u8>, FileIoError> {
    use mp3lame_encoder::{
        max_required_buffer_size, Bitrate, Builder, DualPcm, FlushGap, MonoPcm, Quality, VbrMode,
    };

    /// Frames handed to the encoder at a time.
    const BLOCK: usize = 1 << 16;
    /// What the encoder may still hold when flushed.
    const FLUSH_BYTES: usize = 7_200;

    let bitrate = match rate {
        Mp3Rate::Kbps128 => Bitrate::Kbps128,
        Mp3Rate::Kbps192 => Bitrate::Kbps192,
        Mp3Rate::Kbps256 => Bitrate::Kbps256,
        Mp3Rate::Kbps320 | Mp3Rate::V0 | Mp3Rate::V2 | Mp3Rate::V4 | Mp3Rate::V6 => {
            Bitrate::Kbps320
        }
    };
    let channels = heard(audio);
    let failed = |error: &dyn std::fmt::Debug| invalid(format!("MP3 encoding: {error:?}"));
    let mut builder = Builder::new().ok_or_else(|| invalid("MP3 encoder unavailable"))?;
    builder
        .set_num_channels(channels.len() as u8)
        .map_err(|error| failed(&error))?;
    builder
        .set_sample_rate(audio.sample_rate)
        .map_err(|error| failed(&error))?;
    match rate.variable_quality() {
        // A variable rate spends bits where the music needs them.
        Some(quality) => {
            builder
                .set_vbr_mode(VbrMode::Mtrh)
                .map_err(|error| failed(&error))?;
            let quality = match quality {
                0 => Quality::Best,
                2 => Quality::NearBest,
                4 => Quality::Nice,
                _ => Quality::Decent,
            };
            builder
                .set_vbr_quality(quality)
                .map_err(|error| failed(&error))?;
        }
        None => builder.set_brate(bitrate).map_err(|error| failed(&error))?,
    }
    builder
        .set_quality(Quality::Best)
        .map_err(|error| failed(&error))?;
    let mut encoder = builder.build().map_err(|error| failed(&error))?;
    let mut bytes = Vec::new();
    for start in (0..audio.num_frames()).step_by(BLOCK) {
        let end = (start + BLOCK).min(audio.num_frames());
        // A resampled block may hold more samples than it was given.
        bytes.reserve(max_required_buffer_size((end - start) * 2));
        let encoded = match &channels[..] {
            [mono] => encoder.encode_to_vec(MonoPcm(&mono[start..end]), &mut bytes),
            [left, right, ..] => encoder.encode_to_vec(
                DualPcm {
                    left: &left[start..end],
                    right: &right[start..end],
                },
                &mut bytes,
            ),
            [] => break,
        };
        encoded.map_err(|error| failed(&error))?;
    }
    bytes.reserve(FLUSH_BYTES);
    encoder
        .flush_to_vec::<FlushGap>(&mut bytes)
        .map_err(|error| failed(&error))?;
    // The encoder left the first frame empty for the tag that says how many
    // samples it added at both ends: without it, players keep them all.
    let mut tag = Vec::with_capacity(encoder.lame_tag_size());
    if encoder.lame_tag_encode_to_vec(&mut tag).is_some() {
        if let Some(first) = bytes.get_mut(..tag.len()) {
            first.copy_from_slice(&tag);
        }
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "export_encode_tests.rs"]
mod tests;
