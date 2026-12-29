//! Audio file decoding and resampling.
//!
//! Uses [symphonia] for the exact format matrix documented in
//! `docs/AUDIO_FORMAT_SUPPORT.md` and [rubato] for high-quality sinc
//! resampling.

use std::fmt;
use std::fs::File;
use std::path::Path;

use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub use foniq_core::audio_buffer::DecodedAudio;

pub use crate::export_encode::{write_audio_file_as, write_audio_file_dithered};
pub use crate::wav_encode::{encode_wav, encode_wav_as, write_wav_file, write_wav_file_as};

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors that can occur during file I/O (decoding / resampling).
#[derive(Debug)]
pub enum FileIoError {
    /// Standard I/O error (file not found, permission denied, etc.).
    Io(std::io::Error),
    /// Symphonia could not detect the format of the source.
    UnsupportedFormat(String),
    /// Symphonia could not find any audio tracks in the container.
    NoAudioTrack,
    /// Symphonia decoding error.
    Decode(symphonia::core::errors::Error),
    /// The audio file contained no decodable frames.
    EmptyAudio,
    /// The decoder produced audio without required channel/rate metadata.
    InvalidAudioMetadata(String),
    /// Rubato resampler construction error.
    ResamplerConstruction(rubato::ResamplerConstructionError),
    /// Rubato resampling error.
    Resample(rubato::ResampleError),
}

impl fmt::Display for FileIoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::UnsupportedFormat(msg) => write!(f, "unsupported audio format: {msg}"),
            Self::NoAudioTrack => write!(f, "no audio track found in file"),
            Self::Decode(e) => write!(f, "decode error: {e}"),
            Self::EmptyAudio => write!(f, "audio file contained no decodable frames"),
            Self::InvalidAudioMetadata(message) => {
                write!(f, "invalid audio metadata: {message}")
            }
            Self::ResamplerConstruction(e) => write!(f, "resampler construction error: {e}"),
            Self::Resample(e) => write!(f, "resampling error: {e}"),
        }
    }
}

impl std::error::Error for FileIoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Decode(e) => Some(e),
            Self::ResamplerConstruction(e) => Some(e),
            Self::Resample(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for FileIoError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<symphonia::core::errors::Error> for FileIoError {
    fn from(e: symphonia::core::errors::Error) -> Self {
        Self::Decode(e)
    }
}

impl From<rubato::ResamplerConstructionError> for FileIoError {
    fn from(e: rubato::ResamplerConstructionError) -> Self {
        Self::ResamplerConstruction(e)
    }
}

impl From<rubato::ResampleError> for FileIoError {
    fn from(e: rubato::ResampleError) -> Self {
        Self::Resample(e)
    }
}

// ---------------------------------------------------------------------------
// Decoding
// ---------------------------------------------------------------------------

/// Decode an audio file at `path` into per-channel f32 sample data.
///
/// Supported formats are defined by
/// [`foniq_core::audio_format::SUPPORTED_AUDIO_FORMATS`].
///
/// Returns a [`DecodedAudio`] with per-channel planar sample data.
pub fn decode_audio_file(path: &Path) -> Result<DecodedAudio, FileIoError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    decode_media_source(mss, extension_hint(path), &path.display().to_string())
}

/// The first `seconds` of the audio file at `path` (a little more, to the end
/// of the packet it falls in), or all of it when it is shorter.
pub fn decode_audio_file_head(path: &Path, seconds: f64) -> Result<DecodedAudio, FileIoError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    decode_media_source_for(
        mss,
        extension_hint(path),
        &path.display().to_string(),
        Some(seconds.max(0.0)),
    )
}

/// How long the audio file at `path` lasts, in seconds, from its header
/// alone; `None` when it cannot be read or does not say.
pub fn probe_seconds(path: &Path) -> Option<f64> {
    contained(|| Ok(probe_unguarded(path))).ok().flatten()
}

fn probe_unguarded(path: &Path) -> Option<f64> {
    let file = File::open(path).ok()?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let probed = symphonia::default::get_probe()
        .format(
            &extension_hint(path),
            mss,
            &gapless(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let track = probed
        .format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?;
    let frames = track.codec_params.n_frames?;
    let rate = track.codec_params.sample_rate.filter(|rate| *rate > 0)?;
    Some(frames as f64 / f64::from(rate))
}

/// Decode from an in-memory cursor (useful for testing).
pub fn decode_audio_cursor(
    data: std::io::Cursor<Vec<u8>>,
    extension: Option<&str>,
) -> Result<DecodedAudio, FileIoError> {
    let mss = MediaSourceStream::new(Box::new(data), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = extension {
        hint.with_extension(ext);
    }
    decode_media_source(mss, hint, "memory")
}

/// The longest silence put in for one frame that could not be decoded, in
/// frames of audio: a frame of any codec is far shorter, so a hostile file
/// cannot ask for more.
const LONGEST_REPLACED_FRAME: u64 = 65_536;

/// The most a file is stretched to reach the project's rate (a file of 750 Hz
/// to 48 kHz), and the most frames a channel has after it (an hour at 96 kHz).
/// The loudest sample kept from a file: 80 dB over full scale.
const LOUDEST_SAMPLE: f32 = 1.0e4;
const MOST_RATE_STRETCH: f64 = 64.0;
const MOST_RESAMPLED_FRAMES: f64 = 345_600_000.0;

/// What was said of the frames that could not be decoded.
#[derive(Default)]
struct SkippedFrames {
    count: usize,
    /// Where the first was, in seconds, and what the decoder said of it.
    first: Option<(f64, String)>,
}

impl SkippedFrames {
    fn note(&mut self, seconds: f64, message: String) {
        self.count += 1;
        self.first.get_or_insert((seconds, message));
    }

    /// One line for the whole file, instead of one per frame.
    fn report(&self, label: &str) {
        if let Some((seconds, message)) = &self.first {
            eprintln!(
                "foniq: {label}: {} undecodable audio frame{} skipped, the first at {seconds:.2} s ({message})",
                self.count,
                if self.count == 1 { "" } else { "s" },
            );
        }
    }
}

/// Core decode logic shared between file and cursor paths. `label` names the
/// source in what is said of frames that could not be decoded.
fn decode_media_source(
    mss: MediaSourceStream,
    hint: Hint,
    label: &str,
) -> Result<DecodedAudio, FileIoError> {
    decode_media_source_for(mss, hint, label, None)
}

/// Runs a read of a foreign file. The format library panics on some damaged
/// headers (a WAV naming a sample rate of 0): that file is refused, and the
/// application goes on.
fn contained<T>(read: impl FnOnce() -> Result<T, FileIoError>) -> Result<T, FileIoError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| {
        Err(FileIoError::InvalidAudioMetadata(
            "the file is damaged and cannot be read".into(),
        ))
    })
}

/// The same, stopping once `seconds` of audio are decoded when it is given:
/// the first part of a file is there in a fraction of the time the whole of
/// it takes. What is said of frames that could not be decoded is left to the
/// whole decode.
fn decode_media_source_for(
    mss: MediaSourceStream,
    hint: Hint,
    label: &str,
    seconds: Option<f64>,
) -> Result<DecodedAudio, FileIoError> {
    contained(|| decode_unguarded(mss, hint, label, seconds))
}

fn decode_unguarded(
    mss: MediaSourceStream,
    hint: Hint,
    label: &str,
    seconds: Option<f64>,
) -> Result<DecodedAudio, FileIoError> {
    // Probe the format.
    let probe = symphonia::default::get_probe();
    let format_opts = gapless();
    let metadata_opts = MetadataOptions::default();

    let probed = probe
        .format(&hint, mss, &format_opts, &metadata_opts)
        .map_err(|e| FileIoError::UnsupportedFormat(e.to_string()))?;

    let mut format_reader = probed.format;

    // Select the first audio track.
    let track = format_reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or(FileIoError::NoAudioTrack)?;

    let track_id = track.id;
    let codec_params = track.codec_params.clone();

    // Create the decoder.
    let codecs = symphonia::default::get_codecs();
    let decoder_opts = DecoderOptions::default();
    let mut decoder = codecs.make(&codec_params, &decoder_opts)?;

    // Decode all packets into per-channel vectors.
    let mut channel_data: Vec<Vec<f32>> = codec_params
        .channels
        .map(|channels| vec![Vec::new(); channels.count()])
        .unwrap_or_default();
    let mut decoded_sample_rate = None;
    let mut skipped = SkippedFrames::default();

    loop {
        if let (Some(seconds), Some(rate)) =
            (seconds, codec_params.sample_rate.or(decoded_sample_rate))
        {
            let heard = channel_data.first().map_or(0, Vec::len);
            if heard as f64 >= seconds * f64::from(rate) {
                break;
            }
        }
        let packet = match format_reader.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                // End of stream.
                break;
            }
            Err(e) => return Err(FileIoError::Decode(e)),
        };

        // Only decode packets for our selected track.
        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(symphonia::core::errors::Error::DecodeError(msg)) => {
                // Non-fatal decode error (corrupt frame): the frame is lost,
                // but what follows must stay where it was. Once the audio
                // has begun, silence of the frame's length takes its place;
                // before, the frame was junk ahead of the audio (a tag, a
                // damaged start) and there is nothing to keep in time.
                let heard = channel_data.first().map_or(0, Vec::len);
                let rate = codec_params.sample_rate.or(decoded_sample_rate);
                skipped.note(
                    rate.map_or(0.0, |rate| heard as f64 / f64::from(rate.max(1))),
                    msg.to_string(),
                );
                if heard > 0 {
                    let lost = packet.dur.min(LONGEST_REPLACED_FRAME) as usize;
                    for channel in &mut channel_data {
                        channel.resize(channel.len() + lost, 0.0);
                    }
                }
                continue;
            }
            Err(e) => return Err(FileIoError::Decode(e)),
        };

        let spec = *decoded.spec();
        if let Some(previous_rate) = decoded_sample_rate {
            if previous_rate != spec.rate {
                return Err(FileIoError::InvalidAudioMetadata(format!(
                    "sample rate changed from {previous_rate} Hz to {} Hz",
                    spec.rate
                )));
            }
        } else {
            decoded_sample_rate = Some(spec.rate);
        }
        let frames = decoded.frames();
        if frames == 0 {
            continue;
        }

        let ch_count = spec.channels.count();

        // Use a SampleBuffer to convert any sample format to interleaved f32.
        let mut sample_buf = SampleBuffer::<f32>::new(frames as u64, spec);
        sample_buf.copy_interleaved_ref(decoded);
        let samples = sample_buf.samples();

        // De-interleave into per-channel vectors.
        // Ensure we have enough channel vectors (the spec may have changed
        // between packets in very unusual cases).
        while channel_data.len() < ch_count {
            channel_data.push(Vec::new());
        }

        for frame in 0..frames {
            for ch in 0..ch_count {
                if ch < channel_data.len() {
                    // A float file may hold a NaN, an infinity or a value
                    // that overflows the first filter it meets: any of them
                    // would turn the whole mix to noise.
                    let sample = samples[frame * ch_count + ch];
                    channel_data[ch].push(if sample.is_finite() {
                        sample.clamp(-LOUDEST_SAMPLE, LOUDEST_SAMPLE)
                    } else {
                        0.0
                    });
                }
            }
        }
    }

    if seconds.is_none() {
        skipped.report(label);
    }
    if channel_data.iter().all(|ch| ch.is_empty()) {
        return Err(FileIoError::EmptyAudio);
    }
    let sample_rate = decoded_sample_rate.ok_or_else(|| {
        FileIoError::InvalidAudioMetadata("decoded frames had no sample rate".into())
    })?;

    Ok(DecodedAudio {
        channels: channel_data,
        sample_rate,
    })
}

/// Leaves out the samples a lossy encoder added at both ends, where the file
/// says how many: a loop stays as long as it was made, and starts on time.
fn gapless() -> FormatOptions {
    FormatOptions {
        enable_gapless: true,
        ..FormatOptions::default()
    }
}

/// Build a symphonia [`Hint`] from the file extension.
fn extension_hint(path: &Path) -> Hint {
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    hint
}

// ---------------------------------------------------------------------------
// Resampling
// ---------------------------------------------------------------------------

/// `audio` at `sample_rate`, moved through untouched when it is already there.
pub fn into_sample_rate(
    audio: DecodedAudio,
    sample_rate: u32,
) -> Result<DecodedAudio, FileIoError> {
    if audio.sample_rate == sample_rate || sample_rate == 0 {
        return Ok(audio);
    }
    resample_audio(&audio, sample_rate)
}

/// Resample `audio` to `target_sample_rate` using a high-quality sinc
/// interpolation (rubato `SincFixedIn`).
///
/// If `audio.sample_rate` already matches `target_sample_rate`, the input is
/// returned unchanged (no copy).
pub fn resample_audio(
    audio: &DecodedAudio,
    target_sample_rate: u32,
) -> Result<DecodedAudio, FileIoError> {
    if audio.sample_rate == target_sample_rate {
        return Ok(audio.clone());
    }

    let num_channels = audio.num_channels();
    if num_channels == 0 {
        return Ok(audio.clone());
    }

    let ratio = target_sample_rate as f64 / audio.sample_rate as f64;
    // A file that says it is a few hertz fast would be stretched by tens of
    // thousands: gigabytes and minutes of work for noise.
    if ratio > MOST_RATE_STRETCH || audio.num_frames() as f64 * ratio > MOST_RESAMPLED_FRAMES {
        return Err(FileIoError::InvalidAudioMetadata(format!(
            "a sample rate of {} Hz cannot be brought to {target_sample_rate} Hz",
            audio.sample_rate
        )));
    }

    let params = SincInterpolationParameters {
        sinc_len: 256,
        f_cutoff: 0.95,
        oversampling_factor: 128,
        interpolation: SincInterpolationType::Cubic,
        window: WindowFunction::Blackman,
    };

    // The chunk size for the resampler.  We process the audio in blocks.
    let chunk_size = 1024;

    let mut resampler = SincFixedIn::<f32>::new(ratio, 1.1, params, chunk_size, num_channels)?;

    // Channels of unequal length (a damaged or hand-built buffer) are
    // resampled over the frames they all have, not sliced past their end.
    let total_input_frames = audio.channels.iter().map(Vec::len).min().unwrap_or(0);
    let wanted = foniq_core::time::frames_at_rate(
        total_input_frames as u64,
        audio.sample_rate,
        target_sample_rate,
    ) as usize;
    let mut output_channels: Vec<Vec<f32>> =
        vec![Vec::with_capacity(wanted + chunk_size * 2); num_channels];
    let mut pos = 0;

    while output_channels[0].len() < wanted {
        let resampled = if pos < total_input_frames {
            let frames_needed = resampler.input_frames_next();
            let end = (pos + frames_needed).min(total_input_frames);
            let input_chunk: Vec<&[f32]> = audio
                .channels
                .iter()
                .map(|channel| &channel[pos..end])
                .collect();
            let full = end - pos == frames_needed;
            pos = end;
            if full {
                resampler.process(&input_chunk, None)?
            } else {
                resampler.process_partial(Some(&input_chunk), None)?
            }
        } else {
            resampler.process_partial::<&[f32]>(None, None)?
        };
        for (ch, resampled_ch) in resampled.iter().enumerate() {
            output_channels[ch].extend_from_slice(resampled_ch);
        }
    }
    for channel in &mut output_channels {
        channel.truncate(wanted);
    }

    Ok(DecodedAudio {
        channels: output_channels,
        sample_rate: target_sample_rate,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "file_io_tests.rs"]
mod tests;
