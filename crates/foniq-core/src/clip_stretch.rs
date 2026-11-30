//! How much longer or shorter than its natural length an Audio Clip plays,
//! and the way its audio is rendered to that length.

use serde::{Deserialize, Serialize};

/// The way a Clip's audio is brought to another length.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StretchMode {
    /// Mixed material, keeping the pitch.
    #[default]
    Complex,
    /// Complex with a finer analysis, keeping the voice's colour when the
    /// Clip is also transposed.
    ComplexPro,
    /// Drums: each hit keeps its length, only the room between hits changes.
    Beats,
    /// One note at a time: bass, lead, solo voice.
    Tones,
    /// Pads and noises, played back in overlapping grains.
    Texture,
    /// Played faster or slower, the pitch following, as on tape.
    RePitch,
}

impl StretchMode {
    pub const ALL: [Self; 6] = [
        Self::Complex,
        Self::ComplexPro,
        Self::Beats,
        Self::Tones,
        Self::Texture,
        Self::RePitch,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Complex => "Complex",
            Self::ComplexPro => "Complex Pro",
            Self::Beats => "Beats",
            Self::Tones => "Tones",
            Self::Texture => "Texture",
            Self::RePitch => "Re-Pitch",
        }
    }
}

impl std::fmt::Display for StretchMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// The length as a share of the natural one: 2.0 plays twice as long. The
/// natural length is the source's, or the tempo-matched one of a warped Clip.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct ClipStretch {
    ratio: f32,
    mode: StretchMode,
}

/// A project holds the bare ratio, and the mode only when it is not the
/// default one.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Saved {
    Ratio(f32),
    Full { ratio: f32, mode: StretchMode },
}

impl ClipStretch {
    pub const MIN: f32 = 0.25;
    pub const MAX: f32 = 4.0;

    /// `ratio` within the limits, rendered the default way; anything that is
    /// not a number is natural.
    pub fn new(ratio: f32) -> Self {
        Self::default().with_ratio(ratio)
    }

    /// This stretch at another length.
    pub fn with_ratio(self, ratio: f32) -> Self {
        Self {
            ratio: if ratio.is_finite() {
                ratio.clamp(Self::MIN, Self::MAX)
            } else {
                1.0
            },
            ..self
        }
    }

    /// This stretch rendered another way.
    pub fn with_mode(self, mode: StretchMode) -> Self {
        Self { mode, ..self }
    }

    pub const fn ratio(self) -> f32 {
        self.ratio
    }

    pub const fn mode(self) -> StretchMode {
        self.mode
    }

    pub fn percent(self) -> f32 {
        self.ratio * 100.0
    }

    /// Whether the Clip keeps its natural length, whatever the mode.
    pub fn is_neutral(&self) -> bool {
        (self.ratio - 1.0).abs() < 1e-6
    }

    /// Whether there is nothing to save.
    pub fn is_default(&self) -> bool {
        self.is_neutral() && self.mode == StretchMode::default()
    }

    /// The frames a Clip of `natural` frames lasts once stretched.
    pub fn frames(self, natural: usize) -> usize {
        if natural == 0 || self.is_neutral() {
            return natural;
        }
        ((natural as f64 * f64::from(self.ratio)).round() as usize).max(1)
    }
}

impl Default for ClipStretch {
    fn default() -> Self {
        Self {
            ratio: 1.0,
            mode: StretchMode::default(),
        }
    }
}

impl From<Saved> for ClipStretch {
    fn from(saved: Saved) -> Self {
        match saved {
            Saved::Ratio(ratio) => Self::new(ratio),
            Saved::Full { ratio, mode } => Self::new(ratio).with_mode(mode),
        }
    }
}

impl From<ClipStretch> for Saved {
    fn from(stretch: ClipStretch) -> Self {
        if stretch.mode == StretchMode::default() {
            Self::Ratio(stretch.ratio)
        } else {
            Self::Full {
                ratio: stretch.ratio,
                mode: stretch.mode,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_stays_within_its_limits_and_scales_frames() {
        assert_eq!(ClipStretch::new(10.0).ratio(), ClipStretch::MAX);
        assert_eq!(ClipStretch::new(0.0).ratio(), ClipStretch::MIN);
        assert!(ClipStretch::new(f32::NAN).is_neutral());
        assert_eq!(ClipStretch::default().frames(1001), 1001);
        assert_eq!(ClipStretch::new(1.5).frames(1000), 1500);
        assert_eq!(ClipStretch::new(0.25).frames(1), 1);
    }

    #[test]
    fn a_stretch_is_saved_as_a_number_and_read_back_within_limits() {
        let json = serde_json::to_string(&ClipStretch::new(1.5)).unwrap();
        assert_eq!(json, "1.5");
        let read: ClipStretch = serde_json::from_str("99.0").unwrap();
        assert_eq!(read.ratio(), ClipStretch::MAX);
    }

    #[test]
    fn another_mode_is_saved_with_the_ratio_and_survives_a_new_length() {
        let beats = ClipStretch::default().with_mode(StretchMode::Beats);
        assert!(beats.is_neutral() && !beats.is_default());
        let longer = beats.with_ratio(2.0);
        assert_eq!(longer.mode(), StretchMode::Beats);

        let json = serde_json::to_string(&longer).unwrap();

        assert_eq!(json, r#"{"ratio":2.0,"mode":"beats"}"#);
        assert_eq!(serde_json::from_str::<ClipStretch>(&json).unwrap(), longer);
    }
}
