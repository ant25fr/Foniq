use serde::{Deserialize, Serialize};

use crate::clip_timeline::BeatClipTimeline;
use crate::id::{ClipId, TrackId};
use crate::note_play::NotePlay;
use crate::perform::GrooveGrid;

/// A pitch's name and octave, middle C (60) being "C4": "C4", "D#3".
pub fn pitch_name(pitch: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[pitch as usize % 12],
        i32::from(pitch / 12) - 1
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MidiNote {
    pub pitch: u8,
    pub velocity: u8,
    pub start_beat: f64,
    pub duration_beats: f64,
    #[serde(default, skip_serializing_if = "NotePlay::is_default")]
    pub play: NotePlay,
}

impl MidiNote {
    pub fn frequency(&self) -> f64 {
        440.0 * 2.0_f64.powf((self.pitch as f64 - 69.0) / 12.0)
    }

    pub fn end_beat(&self) -> f64 {
        self.start_beat + self.duration_beats
    }

    /// The hits the note plays: its length divided equally by its repeats,
    /// each one a plain note with the same chance.
    pub fn hits(self) -> impl Iterator<Item = MidiNote> {
        let repeats = self.play.repeats();
        let length = self.duration_beats / f64::from(repeats);
        (0..repeats).map(move |hit| MidiNote {
            start_beat: self.start_beat + length * f64::from(hit),
            duration_beats: length,
            play: self.play.with_repeats(1),
            ..self
        })
    }

    /// Orders notes by start, then pitch, as Clips store them.
    pub fn sort(notes: &mut [MidiNote]) {
        notes.sort_by(|a, b| {
            a.start_beat
                .total_cmp(&b.start_beat)
                .then(a.pitch.cmp(&b.pitch))
        });
    }
}

/// The furthest beat a note Clip's content reaches, 4096 bars, so a loop or
/// start marker placed past the clip's end stays finite.
pub const NOTE_CONTENT_END_BEATS: f64 = 16_384.0;

/// A time from a project file, kept within what a note Clip can reach, so a
/// damaged file cannot stall whatever walks the Clip.
fn bounded_beats<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(finite_beats(f64::deserialize(deserializer)?))
}

/// `beats` from outside data, brought within `0..=NOTE_CONTENT_END_BEATS`;
/// a NaN or an infinity reads as 0.
pub fn finite_beats(beats: f64) -> f64 {
    if beats.is_finite() {
        beats.clamp(0.0, NOTE_CONTENT_END_BEATS)
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteClipInfo {
    pub id: ClipId,
    pub track_id: TrackId,
    pub name: String,
    #[serde(deserialize_with = "bounded_beats")]
    pub position_beats: f64,
    /// Bounded as it is read: loop passes are counted out over it.
    #[serde(deserialize_with = "bounded_beats")]
    pub duration_beats: f64,
    pub notes: Vec<MidiNote>,
    /// The wheels and aftertouch played with the notes, in beat order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controllers: Vec<crate::midi_expression::ControllerEvent>,
    /// Initial playback position. Older projects start where their loop starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_marker_beats: Option<f64>,
    #[serde(default)]
    pub loop_enabled: bool,
    #[serde(default, deserialize_with = "bounded_beats")]
    pub loop_start_beats: f64,
    #[serde(default, deserialize_with = "bounded_beats")]
    pub loop_end_beats: f64,
    #[serde(default)]
    pub groove_grid: GrooveGrid,
    /// A color of its own for the clip in the timeline, an index into the
    /// theme's track palette; `None` draws the clip in its track's color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_index: Option<u8>,
    /// Scale mode of this clip: the rows it lights and notes keep to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<crate::scale::Scale>,
    /// Switched off by the user: the clip stays in the project and plays
    /// nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
}

impl NoteClipInfo {
    /// Resolve the persisted Start marker into the playable clip window.
    /// Legacy projects begin at Loop Start, matching pre-marker playback.
    pub fn resolved_start_marker_beats(&self) -> f64 {
        let start = self.start_marker_beats.unwrap_or(self.loop_start_beats);
        BeatClipTimeline::new(
            start,
            self.loop_start_beats,
            self.loop_end_beats,
            self.duration_beats,
            self.loop_enabled,
        )
        .clamp_start(start, 0.0, NOTE_CONTENT_END_BEATS)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstrumentKind {
    SubtractiveSynth,
    Sampler,
    DrumRack,
    WavetableSynth,
    FmSynth,
    PluckedString,
    AnalogDrums,
    Mallets,
    HybridSynth,
    GranularSynth,
    /// A patch of modules wired by the user: see [`crate::grid`].
    Grid,
}

impl InstrumentKind {
    pub fn name(self) -> &'static str {
        match self {
            InstrumentKind::SubtractiveSynth => "Subtractive Synth",
            InstrumentKind::Sampler => "Sampler",
            InstrumentKind::DrumRack => "Drum Rack",
            InstrumentKind::WavetableSynth => "Wavetable Synth",
            InstrumentKind::FmSynth => "FM Synth",
            InstrumentKind::PluckedString => "Plucked String",
            InstrumentKind::AnalogDrums => "Analog Drums",
            InstrumentKind::Mallets => "Mallets",
            InstrumentKind::HybridSynth => "Hybrid Synth",
            InstrumentKind::GranularSynth => "Granular Synth",
            InstrumentKind::Grid => "Grid",
        }
    }

    pub fn all() -> &'static [InstrumentKind] {
        &[
            InstrumentKind::SubtractiveSynth,
            InstrumentKind::WavetableSynth,
            InstrumentKind::FmSynth,
            InstrumentKind::Sampler,
            InstrumentKind::DrumRack,
            InstrumentKind::PluckedString,
            InstrumentKind::AnalogDrums,
            InstrumentKind::Mallets,
            InstrumentKind::HybridSynth,
            InstrumentKind::GranularSynth,
            InstrumentKind::Grid,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrackKind {
    #[default]
    Audio,
    Instrument(InstrumentKind),
    Midi,
}

impl TrackKind {
    /// Returns true for both legacy Instrument and new Midi tracks.
    pub fn is_midi(&self) -> bool {
        matches!(self, TrackKind::Instrument(_) | TrackKind::Midi)
    }

    /// The upper-case kind shown beside a track's name.
    pub fn label(&self) -> &'static str {
        if self.is_midi() {
            "MIDI"
        } else {
            "AUDIO"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perform::GrooveGrid;

    #[test]
    fn instrument_and_midi_tracks_both_read_as_midi() {
        assert_eq!(TrackKind::Audio.label(), "AUDIO");
        assert_eq!(TrackKind::Midi.label(), "MIDI");
        assert_eq!(
            TrackKind::Instrument(InstrumentKind::DrumRack).label(),
            "MIDI"
        );
    }

    #[test]
    fn a_damaged_file_s_clip_times_are_bounded_as_they_are_read() {
        let json = serde_json::json!({
            "id": ClipId::new(), "track_id": TrackId::new(), "name": "x",
            "position_beats": -3.0, "duration_beats": 1e30, "notes": [],
            "loop_enabled": true, "loop_end_beats": 1e-12,
        });
        let clip: NoteClipInfo = serde_json::from_value(json).unwrap();
        assert_eq!(
            (clip.position_beats, clip.duration_beats),
            (0.0, NOTE_CONTENT_END_BEATS)
        );
        let timeline = BeatClipTimeline::new(0.0, 0.0, clip.loop_end_beats, 16.0, true);
        assert!(!timeline.is_looping());
    }

    #[test]
    fn midi_note_frequency() {
        let note = MidiNote {
            pitch: 69,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 1.0,
            play: Default::default(),
        };
        assert!((note.frequency() - 440.0).abs() < 0.01);
    }

    #[test]
    fn midi_note_middle_c() {
        let note = MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 1.0,
            play: Default::default(),
        };
        assert!((note.frequency() - 261.63).abs() < 0.1);
    }

    #[test]
    fn midi_note_end_beat() {
        let note = MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 2.0,
            duration_beats: 1.5,
            play: Default::default(),
        };
        assert!((note.end_beat() - 3.5).abs() < f64::EPSILON);
    }

    #[test]
    fn track_kind_default_is_audio() {
        assert_eq!(TrackKind::default(), TrackKind::Audio);
    }

    #[test]
    fn note_clip_serde_roundtrip() {
        let clip = NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: TrackId::new(),
            name: "Pattern 1".into(),
            position_beats: 0.0,
            duration_beats: 4.0,
            start_marker_beats: Some(1.0),
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: GrooveGrid::Sixteenth,
            scale: None,
            color_index: None,
            notes: vec![
                MidiNote {
                    pitch: 60,
                    velocity: 100,
                    start_beat: 0.0,
                    duration_beats: 1.0,
                    play: Default::default(),
                },
                MidiNote {
                    pitch: 64,
                    velocity: 80,
                    start_beat: 1.0,
                    duration_beats: 0.5,
                    play: Default::default(),
                },
            ],
        };
        let json = serde_json::to_string(&clip).unwrap();
        let loaded: NoteClipInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.name, "Pattern 1");
        assert_eq!(loaded.notes.len(), 2);
        assert_eq!(loaded.notes[0].pitch, 60);
        assert_eq!(loaded.start_marker_beats, Some(1.0));
        assert_eq!(loaded.resolved_start_marker_beats(), 1.0);
        assert_eq!(loaded.groove_grid, GrooveGrid::Sixteenth);
    }

    #[test]
    fn legacy_note_clip_defaults_the_groove_grid_to_off() {
        let clip = NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: TrackId::new(),
            name: "Legacy".into(),
            position_beats: 0.0,
            duration_beats: 4.0,
            notes: Vec::new(),
            start_marker_beats: None,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: GrooveGrid::Off,
            scale: None,
            color_index: None,
        };
        let mut json = serde_json::to_value(clip).unwrap();
        json.as_object_mut().unwrap().remove("groove_grid");
        json.as_object_mut().unwrap().remove("start_marker_beats");
        let loaded: NoteClipInfo = serde_json::from_value(json).unwrap();
        assert_eq!(loaded.groove_grid, GrooveGrid::Off);
        assert_eq!(loaded.start_marker_beats, None);
        assert_eq!(loaded.resolved_start_marker_beats(), 0.0);
    }

    #[test]
    fn resolved_start_marker_may_sit_past_an_unlooped_clips_length() {
        let clip = NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: TrackId::new(),
            name: "Trimmed".into(),
            position_beats: 6.0,
            duration_beats: 2.0,
            notes: Vec::new(),
            start_marker_beats: Some(6.0),
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 8.0,
            groove_grid: GrooveGrid::Off,
            scale: None,
            color_index: None,
        };
        assert_eq!(clip.resolved_start_marker_beats(), 6.0);
    }

    #[test]
    fn resolved_start_marker_is_clamped_before_loop_end() {
        let clip = NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: TrackId::new(),
            name: "Loop".into(),
            position_beats: 0.0,
            duration_beats: 8.0,
            notes: Vec::new(),
            start_marker_beats: Some(7.0),
            loop_enabled: true,
            loop_start_beats: 1.0,
            loop_end_beats: 4.0,
            groove_grid: GrooveGrid::Off,
            scale: None,
            color_index: None,
        };
        assert_eq!(clip.resolved_start_marker_beats(), 3.99);
    }

    #[test]
    fn instrument_kind_name() {
        assert_eq!(InstrumentKind::SubtractiveSynth.name(), "Subtractive Synth");
    }

    #[test]
    fn track_kind_serde_roundtrip() {
        let kind = TrackKind::Instrument(InstrumentKind::SubtractiveSynth);
        let json = serde_json::to_string(&kind).unwrap();
        let loaded: TrackKind = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, kind);
    }

    #[test]
    fn track_kind_midi_serde_roundtrip() {
        let kind = TrackKind::Midi;
        let json = serde_json::to_string(&kind).unwrap();
        let loaded: TrackKind = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded, kind);
    }

    #[test]
    fn track_kind_is_midi() {
        assert!(!TrackKind::Audio.is_midi());
        assert!(TrackKind::Instrument(InstrumentKind::SubtractiveSynth).is_midi());
        assert!(TrackKind::Midi.is_midi());
    }

    #[test]
    fn instrument_kind_all() {
        let all = InstrumentKind::all();
        assert_eq!(all.len(), 11);
        assert_eq!(all[0], InstrumentKind::SubtractiveSynth);
        assert_eq!(all[1], InstrumentKind::WavetableSynth);
        assert_eq!(all[2], InstrumentKind::FmSynth);
        assert_eq!(all[3], InstrumentKind::Sampler);
        assert_eq!(all[4], InstrumentKind::DrumRack);
        assert_eq!(all[5], InstrumentKind::PluckedString);
        assert_eq!(all[6], InstrumentKind::AnalogDrums);
        assert_eq!(all[7], InstrumentKind::Mallets);
        assert_eq!(all[8], InstrumentKind::HybridSynth);
        assert_eq!(all[9], InstrumentKind::GranularSynth);
    }
}

#[cfg(test)]
mod pitch_name_tests {
    use super::*;

    #[test]
    fn every_octave_has_its_own_number() {
        assert_eq!(pitch_name(60), "C4");
        assert_eq!(pitch_name(61), "C#4");
        assert_eq!(pitch_name(12), "C0");
        assert_eq!(pitch_name(0), "C-1");
        assert_eq!(pitch_name(127), "G9");
    }
}
