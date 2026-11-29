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

/// The file types an export can be written as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    #[default]
    Wav,
    /// Lossless, in 16 or 24 bits.
    Flac,
    /// Lossy, at 320 kbit/s.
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
