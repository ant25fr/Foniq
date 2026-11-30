//! The sample formats a WAV export can be written in.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WavBitDepth {
    #[default]
    Int16,
    Int24,
    /// Keeps levels above full scale instead of clipping them.
    Float32,
}

impl WavBitDepth {
    pub const ALL: [Self; 3] = [Self::Int16, Self::Int24, Self::Float32];

    pub const fn bits(self) -> u16 {
        match self {
            Self::Int16 => 16,
            Self::Int24 => 24,
            Self::Float32 => 32,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Int16 => "16",
            Self::Int24 => "24",
            Self::Float32 => "32 float",
        }
    }
}

/// The noise added before samples are rounded to integers, which frees the
/// rounding error from the signal. Live and Bitwig offer the same choice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dither {
    /// Plain rounding, for audio that will be processed again.
    Off,
    /// Even noise one step either side: the usual choice.
    #[default]
    Triangular,
    /// The same, with the error pushed towards the top of the spectrum,
    /// where it is heard least.
    Shaped,
}

impl Dither {
    pub const ALL: [Self; 3] = [Self::Off, Self::Triangular, Self::Shaped];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Triangular => "Triangular",
            Self::Shaped => "Shaped",
        }
    }
}

/// The constant bit rates an MP3 export can take, in kbit/s.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mp3Rate {
    Kbps128,
    Kbps192,
    Kbps256,
    #[default]
    Kbps320,
}

impl Mp3Rate {
    pub const ALL: [Self; 4] = [Self::Kbps128, Self::Kbps192, Self::Kbps256, Self::Kbps320];

    pub const fn kbps(self) -> u32 {
        match self {
            Self::Kbps128 => 128,
            Self::Kbps192 => 192,
            Self::Kbps256 => 256,
            Self::Kbps320 => 320,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Kbps128 => "128",
            Self::Kbps192 => "192",
            Self::Kbps256 => "256",
            Self::Kbps320 => "320",
        }
    }
}

/// How an export is written, whatever its file type.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportSettings {
    pub depth: WavBitDepth,
    pub dither: Dither,
    pub mp3_rate: Mp3Rate,
    /// Written into the tags of FLAC and MP3 files; empty for none.
    pub artist: String,
}

impl From<(WavBitDepth, Dither)> for ExportSettings {
    fn from((depth, dither): (WavBitDepth, Dither)) -> Self {
        Self {
            depth,
            dither,
            ..Self::default()
        }
    }
}

/// The file types an export can be written as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    #[default]
    Wav,
    /// Lossless, in 16 or 24 bits.
    Flac,
    /// Lossy, at an [`Mp3Rate`].
    Mp3,
}

impl ExportFormat {
    pub const ALL: [Self; 3] = [Self::Wav, Self::Flac, Self::Mp3];

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Wav => "WAV",
            Self::Flac => "FLAC",
            Self::Mp3 => "MP3",
        }
    }

    /// The format a file name asks for, if its extension names one.
    pub fn from_path(path: &std::path::Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        Self::ALL
            .into_iter()
            .find(|format| extension.eq_ignore_ascii_case(format.extension()))
    }
}
