use std::path::{Path, PathBuf};

use foniq_audio_io::audio_host::AudioBackend;
use serde::{Deserialize, Serialize};

use crate::domains::audio_settings::AudioBackendPreferences;

/// The count-in lengths offered before an Arrange take, in bars.
pub const RECORD_COUNT_INS: [u8; 4] = [0, 1, 2, 4];

/// `bars` if it is a length offered, no count-in otherwise.
/// The level a new track starts at, in dB, within what its fader reaches.
pub const NEW_TRACK_VOLUME_DB: std::ops::RangeInclusive<f32> = -48.0..=6.0;

/// `db` within [`NEW_TRACK_VOLUME_DB`]; anything not a number is 0 dB.
pub fn new_track_volume_db(db: f32) -> f32 {
    if db.is_finite() {
        db.clamp(*NEW_TRACK_VOLUME_DB.start(), *NEW_TRACK_VOLUME_DB.end())
    } else {
        0.0
    }
}

/// The fader gain of a new track set to `db`.
pub fn new_track_gain(db: f32) -> f32 {
    10f32.powf(new_track_volume_db(db) / 20.0).clamp(0.0, 2.0)
}

pub fn record_count_in(bars: u8) -> u8 {
    if RECORD_COUNT_INS.contains(&bars) {
        bars
    } else {
        0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSettings {
    /// Most recently opened or successfully saved projects, newest first.
    #[serde(default)]
    pub recent_project_paths: Vec<PathBuf>,
    #[serde(default)]
    pub perform_input_mapping: crate::domains::perform::PerformInputMapping,
    #[serde(default = "default_fixed_computer_velocity")]
    pub fixed_computer_velocity: u8,
    #[serde(default = "default_track_mute_quantization")]
    pub track_mute_quantization: foniq_core::perform::TrackMuteQuantization,
    #[serde(default)]
    pub sample_library_roots: Vec<PathBuf>,
    /// Browser pins, as absolute paths, most recently pinned last.
    #[serde(default)]
    pub browser_pins: Vec<String>,
    /// Browser recent items, as absolute paths, newest first (max 50).
    #[serde(default)]
    pub browser_recent: Vec<String>,
    /// Browser colour tags.
    #[serde(default)]
    pub browser_tags: Option<Vec<crate::state::TagDef>>,
    /// Browser tag folder tree (top level) and the top-level tag ids.
    #[serde(default)]
    pub browser_tag_tree: Vec<crate::state::TagFolderNode>,
    #[serde(default)]
    pub browser_top_tag_ids: Vec<u32>,
    /// The highest tag or folder id ever removed.
    #[serde(default)]
    pub browser_retired_tag_id: u32,
    /// Per-item tagging of browser entries.
    #[serde(default)]
    pub browser_item_tags: Vec<crate::state::StoredItemTags>,
    #[serde(default = "default_sample_browser_open")]
    pub sample_browser_open: bool,
    #[serde(default = "default_sample_browser_width")]
    pub sample_browser_width: f32,
    #[serde(default = "default_perform_surface_width")]
    pub perform_surface_width: f32,
    /// None until the detail panel's divider is first dragged.
    #[serde(default)]
    pub detail_panel_height: Option<f32>,
    /// Automation lane strip heights, as (lane id, px), resized by dragging
    /// a lane's bottom edge.
    #[serde(default)]
    pub automation_lane_heights: Vec<(foniq_core::id::LaneId, f32)>,
    /// The height of the lane under the piano roll's notes (velocity, chance,
    /// repeats), set by dragging its top edge; absent means the default.
    #[serde(default)]
    pub note_lane_height: Option<f32>,
    /// Key bindings the user rebound in Settings → Shortcuts, keyed by
    /// action id. Absent means the action uses its defaults.
    #[serde(default, deserialize_with = "crate::shortcuts::known_overrides")]
    pub shortcut_overrides: std::collections::HashMap<
        crate::shortcuts::ShortcutAction,
        Vec<crate::shortcuts::KeyCombo>,
    >,
    /// Whether Perform's launcher hides its mixer.
    #[serde(default)]
    pub session_mixer_hidden: bool,
    /// What Arrange shows under its timeline.
    #[serde(default)]
    pub arrange_lower: crate::state::ArrangeLowerPane,
    /// None until that mixer's top edge is first dragged.
    #[serde(default)]
    pub session_mixer_height: Option<f32>,
    /// Whether the welcome screen opens with the application.
    #[serde(default = "default_show_welcome_screen")]
    pub show_welcome_screen: bool,
    /// The template the application starts with.
    #[serde(default)]
    pub default_template: Option<crate::domains::welcome::TemplateRef>,
    /// What the default template's file holds, to follow it when renamed.
    #[serde(default)]
    pub default_template_print: Option<crate::domains::welcome::TemplatePrint>,
    /// None until Mix's divider is first dragged.
    #[serde(default)]
    pub mix_detail_panel_height: Option<f32>,
    #[serde(default)]
    pub arrange_grid: crate::state::GridConfig,
    #[serde(default)]
    pub clip_grid: crate::state::GridConfig,
    #[serde(default = "default_audition_enabled")]
    pub audition_enabled: bool,
    #[serde(default = "default_audition_gain")]
    pub audition_gain: f32,
    /// Automatically detect each dropped sample's BPM and warp it to
    /// the project tempo on import. Off by default; users opt in from
    /// Settings → Warping.
    #[serde(default)]
    pub auto_warp_on_import: bool,
    /// The ONNX model Separate Stems may use; none uses the built-in
    /// separation.
    #[serde(default)]
    pub stem_model: Option<PathBuf>,
    /// Minimum BPM-detector confidence below which import-time auto-
    /// warp refuses to stretch. 0.0 warps everything (even bad
    /// guesses); 1.0 means only stretch when the detector is very
    /// sure. Default is a moderate gate.
    #[serde(default = "default_warp_confidence_threshold")]
    pub warp_confidence_threshold: f32,
    /// Name of the external MIDI input port to auto-connect on
    /// startup. `None` means auto-pick the first visible port.
    #[serde(default)]
    pub preferred_midi_input: Option<String>,
    /// MIDI inputs the user enabled. `None` until first saved, when the
    /// single `preferred_midi_input` of older settings still applies.
    #[serde(default)]
    pub midi_inputs: Option<Vec<String>>,
    /// `None` follows the platform's System Default Audio Input.
    #[serde(default, skip_serializing)]
    pub preferred_audio_input: Option<String>,
    /// Native audio API used to enumerate and open both input and output.
    #[serde(default)]
    pub audio_backend: AudioBackend,
    /// `None` follows the platform's System Default Audio Output.
    #[serde(default, skip_serializing)]
    pub preferred_audio_output: Option<String>,
    /// Device targets are remembered separately because names from one host
    /// (for example WASAPI) have no meaning to another host (ASIO).
    #[serde(default)]
    pub audio_device_preferences: AudioBackendPreferences,
    /// `None` uses the output device's default until the producer chooses one.
    #[serde(default)]
    pub audio_sample_rate: Option<u32>,
    /// When a jump to a cue marker leaves, during playback.
    #[serde(default)]
    pub marker_jump: crate::domains::cue_markers::MarkerJump,
    #[serde(default = "default_audio_buffer_size")]
    pub audio_buffer_size: u32,
    /// Periods of the buffer size a Linux output holds.
    #[serde(default = "default_audio_output_periods")]
    pub audio_output_periods: u32,
    /// Selected theme name (built-in or user `.vzt`); `None` means
    /// the default Charcoal.
    #[serde(default)]
    pub theme: Option<String>,
    /// Ask before deleting a Project Track and all of its Arrange and
    /// Section content. Off by default because deletion is undoable.
    #[serde(default)]
    pub confirm_project_track_deletion: bool,
    /// Save named projects shortly after editing stops. Untitled projects
    /// still wait for an explicit save so autosave never opens a file picker.
    #[serde(default = "default_auto_save_enabled")]
    pub auto_save_enabled: bool,
    /// Level of the metronome click, 0 to 2 where 1 is normal.
    #[serde(default = "default_metronome_volume")]
    pub metronome_volume: f32,
    /// File type of Export Audio and Export Stems.
    #[serde(default)]
    pub export_format: foniq_core::wav_depth::ExportFormat,
    /// Sample format of exported WAV and FLAC files.
    #[serde(default)]
    pub export_bit_depth: foniq_core::wav_depth::WavBitDepth,
    /// Noise added to exported integer samples.
    #[serde(default)]
    pub export_dither: foniq_core::wav_depth::Dither,
    /// Bit rate of exported MP3 files.
    #[serde(default)]
    pub export_mp3_rate: foniq_core::wav_depth::Mp3Rate,
    /// Artist written into the tags of exported FLAC and MP3 files.
    #[serde(default)]
    pub export_artist: String,
    /// Whether playing from a stop starts the loudness measure again.
    #[serde(default = "default_loudness_restarts")]
    pub loudness_restarts: bool,
    /// Whether independent tracks render on several cores.
    #[serde(default = "default_multicore")]
    pub multicore: bool,
    /// Whether recorded MIDI notes are quantized, and the grid they go to.
    #[serde(default)]
    pub record_quantize: bool,
    #[serde(default)]
    pub record_grid: crate::domains::midi_recording::RecordGrid,
    /// Whether a recorded take joins the clips it lands on, rather than
    /// replacing them.
    #[serde(default)]
    pub record_overdub: bool,
    /// Bars counted before an Arrange take starts: 0, 1, 2 or 4.
    #[serde(default)]
    pub record_count_in: u8,
    /// The fader level of a track the user adds, in dB.
    #[serde(default)]
    pub new_track_volume_db: f32,
    /// How much earlier recorded keys are placed, in milliseconds: the delay
    /// of the keyboard and its driver, which nothing reports.
    #[serde(default)]
    pub midi_timing_offset_ms: i32,
    /// Multiplier applied to the whole logical coordinate space, so
    /// every panel, control and font grows or shrinks together. This is
    /// not timeline zoom: it changes how big the interface is drawn,
    /// never how much musical time a lane shows. Always read through
    /// [`UiSettings::clamped_interface_scale`], since the value comes
    /// off disk and an out-of-range one is unrecoverable from inside
    /// the app.
    #[serde(default = "default_interface_scale")]
    pub interface_scale: f32,
    #[serde(default)]
    pub colour_strength: crate::theme::ColourStrength,
    /// Ask GitHub at startup whether a newer release exists. On by
    /// default: the check is one request a day and the result is a
    /// dismissible chip, never a dialog. Off means no network call.
    #[serde(default = "default_check_for_updates")]
    pub check_for_updates: bool,
    /// Unix seconds of the last release check, so the once-a-day
    /// throttle survives a restart. `None` until the first attempt.
    #[serde(default)]
    pub last_update_check_unix: Option<u64>,
}

/// Smallest supported interface scale. Below this, hit targets in the
/// mixer and timeline shrink past the point where they can be aimed at.
pub const INTERFACE_SCALE_MIN: f32 = 0.75;

/// Largest supported interface scale. Above this, the arrangement and
/// mixer stop fitting inside the 900x600 minimum window, which would
/// hide controls with no way to reach them.
pub const INTERFACE_SCALE_MAX: f32 = 1.5;

/// Unscaled interface: what every existing installation gets, and the
/// fallback for a value that cannot be interpreted.
pub const INTERFACE_SCALE_DEFAULT: f32 = 1.0;

/// Force a scale from disk or from the slider into the supported range.
///
/// NaN is handled separately because `f32::clamp` returns NaN unchanged,
/// and handing iced a NaN scale factor collapses the layout into a
/// window the user cannot click their way out of. Since the settings
/// file is plain JSON that people do hand-edit, an uninterpretable
/// value falls back to unscaled rather than propagating.
pub fn clamp_interface_scale(scale: f32) -> f32 {
    if scale.is_nan() {
        return INTERFACE_SCALE_DEFAULT;
    }
    scale.clamp(INTERFACE_SCALE_MIN, INTERFACE_SCALE_MAX)
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            recent_project_paths: Vec::new(),
            perform_input_mapping: crate::domains::perform::PerformInputMapping::default(),
            fixed_computer_velocity: default_fixed_computer_velocity(),
            track_mute_quantization: default_track_mute_quantization(),
            sample_library_roots: Vec::new(),
            browser_pins: Vec::new(),
            browser_recent: Vec::new(),
            browser_tags: None,
            browser_tag_tree: Vec::new(),
            browser_top_tag_ids: Vec::new(),
            browser_retired_tag_id: 0,
            browser_item_tags: Vec::new(),
            sample_browser_open: default_sample_browser_open(),
            sample_browser_width: default_sample_browser_width(),
            perform_surface_width: default_perform_surface_width(),
            detail_panel_height: None,
            automation_lane_heights: Vec::new(),
            note_lane_height: None,
            shortcut_overrides: Default::default(),
            session_mixer_hidden: false,
            arrange_lower: Default::default(),
            session_mixer_height: None,
            show_welcome_screen: true,
            default_template: None,
            default_template_print: None,
            mix_detail_panel_height: None,
            arrange_grid: crate::state::GridConfig::default(),
            clip_grid: crate::state::GridConfig::default(),
            audition_enabled: default_audition_enabled(),
            audition_gain: default_audition_gain(),
            auto_warp_on_import: false,
            stem_model: None,
            warp_confidence_threshold: default_warp_confidence_threshold(),
            preferred_midi_input: None,
            midi_inputs: None,
            preferred_audio_input: None,
            audio_backend: AudioBackend::default(),
            preferred_audio_output: None,
            audio_device_preferences: AudioBackendPreferences::default(),
            audio_sample_rate: None,
            marker_jump: Default::default(),
            audio_buffer_size: default_audio_buffer_size(),
            audio_output_periods: default_audio_output_periods(),
            theme: None,
            confirm_project_track_deletion: false,
            auto_save_enabled: default_auto_save_enabled(),
            metronome_volume: default_metronome_volume(),
            export_format: Default::default(),
            export_dither: Default::default(),
            export_mp3_rate: Default::default(),
            export_artist: String::new(),
            loudness_restarts: default_loudness_restarts(),
            multicore: default_multicore(),
            record_quantize: false,
            record_grid: Default::default(),
            record_overdub: false,
            record_count_in: 0,
            new_track_volume_db: 0.0,
            midi_timing_offset_ms: 0,
            export_bit_depth: Default::default(),
            interface_scale: default_interface_scale(),
            colour_strength: crate::theme::ColourStrength::default(),
            check_for_updates: default_check_for_updates(),
            last_update_check_unix: None,
        }
    }
}

pub const RECENT_PROJECT_LIMIT: usize = 6;

pub fn normalize_recent_projects(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut normalized = Vec::new();
    for path in paths {
        if !normalized.contains(&path) {
            normalized.push(path);
        }
        if normalized.len() == RECENT_PROJECT_LIMIT {
            break;
        }
    }
    normalized
}

pub fn remember_recent_project(paths: &mut Vec<PathBuf>, path: PathBuf) {
    paths.retain(|existing| existing != &path);
    paths.insert(0, path);
    paths.truncate(RECENT_PROJECT_LIMIT);
}

pub fn forget_recent_project(paths: &mut Vec<PathBuf>, path: &Path) -> bool {
    let previous_len = paths.len();
    paths.retain(|existing| existing != path);
    paths.len() != previous_len
}

impl UiSettings {
    pub fn resolved_audio_device_preferences(&self) -> AudioBackendPreferences {
        let mut preferences = self.audio_device_preferences.clone();
        let selected = preferences.for_backend_mut(self.audio_backend);
        if selected.input_name.is_none() {
            selected.input_name.clone_from(&self.preferred_audio_input);
        }
        if selected.output_name.is_none() {
            selected
                .output_name
                .clone_from(&self.preferred_audio_output);
        }
        preferences
    }

    pub fn settings_path() -> PathBuf {
        settings_folder().join("ui.json")
    }

    /// The saved preferences, and what to tell the user when part of them
    /// could not be read. The unreadable file is set aside first: the next
    /// save writes over it.
    pub fn load_reporting() -> (Self, Option<String>) {
        Self::read(&Self::settings_path())
    }

    fn read(path: &Path) -> (Self, Option<String>) {
        let contents = match std::fs::read(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), None)
            }
            Err(error) => {
                return (
                    Self::default(),
                    Some(format!("Preferences could not be read: {error}")),
                )
            }
        };
        if let Ok(settings) = serde_json::from_slice(&contents) {
            return (settings, None);
        }
        let (settings, kept) = Self::salvage(&contents);
        let outcome = if kept {
            "Some preferences could not be read and are back to their defaults"
        } else {
            "Preferences could not be read and are back to their defaults"
        };
        let report = match foniq_core::saved_file::set_aside(path) {
            Ok(copy) => format!("{outcome}; the earlier file is kept as {}", copy.display()),
            Err(error) => format!("{outcome}; the earlier file could not be kept: {error}"),
        };
        (settings, Some(report))
    }

    /// The defaults, with every saved value that still reads put back, and
    /// whether any did.
    fn salvage(contents: &[u8]) -> (Self, bool) {
        let (Ok(serde_json::Value::Object(saved)), Ok(serde_json::Value::Object(mut merged))) = (
            serde_json::from_slice(contents),
            serde_json::to_value(Self::default()),
        ) else {
            return (Self::default(), false);
        };
        let mut settings = Self::default();
        let mut kept = false;
        for (name, value) in saved {
            let mut candidate = merged.clone();
            candidate.insert(name, value);
            if let Ok(read) = serde_json::from_value(serde_json::Value::Object(candidate.clone())) {
                settings = read;
                merged = candidate;
                kept = true;
            }
        }
        (settings, kept)
    }

    /// The persisted interface scale, made safe to render with.
    pub fn clamped_interface_scale(&self) -> f32 {
        clamp_interface_scale(self.interface_scale)
    }

    /// Hands ui.json to the settings writer: a sync to disk can wait
    /// seconds behind a project save, and the interface must not (see
    /// [`crate::background_save`]). Write errors are told later.
    pub fn save(&self) -> Result<(), std::io::Error> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::background_save::replace_file_later(Self::settings_path(), json.into_bytes());
        Ok(())
    }
}

/// The plugin host's settings, kept beside the preferences.
pub(crate) fn plugin_settings_path() -> PathBuf {
    settings_folder().join("plugins.json")
}

/// Where preferences and themes are kept.
#[cfg(not(test))]
pub(crate) fn settings_folder() -> PathBuf {
    foniq_core::app_folder::app_folder(&dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")))
}

/// Tests save preferences as they go: never over the user's own.
#[cfg(test)]
pub(crate) fn settings_folder() -> PathBuf {
    std::env::temp_dir().join(format!("foniq-test-settings-{}", std::process::id()))
}

fn default_show_welcome_screen() -> bool {
    true
}

fn default_sample_browser_open() -> bool {
    true
}

/// Track Mutes default to Immediate for back-compat with settings written
/// before quantization existed; the shared enum's own Default is the Section
/// launch default (OneBar).
const fn default_track_mute_quantization() -> foniq_core::perform::TrackMuteQuantization {
    foniq_core::perform::TrackMuteQuantization::Immediate
}

const fn default_fixed_computer_velocity() -> u8 {
    100
}

const fn default_audio_buffer_size() -> u32 {
    512
}

const fn default_audio_output_periods() -> u32 {
    foniq_audio_io::DEFAULT_OUTPUT_PERIODS
}

const fn default_metronome_volume() -> f32 {
    1.0
}

const fn default_multicore() -> bool {
    true
}

const fn default_loudness_restarts() -> bool {
    true
}

const fn default_auto_save_enabled() -> bool {
    true
}

fn default_sample_browser_width() -> f32 {
    crate::state::BROWSER_DOCK_DEFAULT_WIDTH
}

fn default_perform_surface_width() -> f32 {
    crate::state::PERFORM_SURFACE_DEFAULT_WIDTH
}

fn default_audition_enabled() -> bool {
    true
}

fn default_audition_gain() -> f32 {
    1.0
}

fn default_warp_confidence_threshold() -> f32 {
    0.6
}

fn default_interface_scale() -> f32 {
    INTERFACE_SCALE_DEFAULT
}

const fn default_check_for_updates() -> bool {
    true
}

#[cfg(test)]
impl UiSettings {
    fn input_mapping_key(
        &self,
        position: crate::domains::perform::PadPosition,
    ) -> crate::domains::perform::ComputerKey {
        self.perform_input_mapping.key_for(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_are_deduplicated_capped_and_promoted() {
        let mut paths = normalize_recent_projects([
            "/projects/a.foniq".into(),
            "/projects/b.foniq".into(),
            "/projects/a.foniq".into(),
            "/projects/c.foniq".into(),
            "/projects/d.foniq".into(),
            "/projects/e.foniq".into(),
            "/projects/f.foniq".into(),
            "/projects/g.foniq".into(),
        ]);
        assert_eq!(paths.len(), RECENT_PROJECT_LIMIT);
        assert_eq!(paths[0], PathBuf::from("/projects/a.foniq"));

        remember_recent_project(&mut paths, "/projects/d.foniq".into());
        assert_eq!(paths[0], PathBuf::from("/projects/d.foniq"));
        assert_eq!(paths.len(), RECENT_PROJECT_LIMIT);
        assert_eq!(
            paths
                .iter()
                .filter(|path| path.as_path() == std::path::Path::new("/projects/d.foniq"))
                .count(),
            1
        );
    }

    #[test]
    fn failed_recent_project_is_pruned_without_touching_other_entries() {
        let mut paths = vec![
            PathBuf::from("/projects/a.foniq"),
            PathBuf::from("/projects/missing.foniq"),
            PathBuf::from("/projects/b.foniq"),
        ];

        assert!(forget_recent_project(
            &mut paths,
            Path::new("/projects/missing.foniq")
        ));
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/projects/a.foniq"),
                PathBuf::from("/projects/b.foniq")
            ]
        );
        assert!(!forget_recent_project(
            &mut paths,
            Path::new("/projects/unknown.foniq")
        ));
    }

    #[test]
    fn old_settings_start_with_no_recent_projects() {
        let loaded: UiSettings = serde_json::from_str("{}").unwrap();
        assert!(loaded.recent_project_paths.is_empty());
        assert_eq!(loaded.audio_buffer_size, 512);
        assert_eq!(loaded.audio_sample_rate, None);
        assert_eq!(loaded.preferred_audio_input, None);
        assert_eq!(loaded.preferred_audio_output, None);
        assert_eq!(loaded.audio_backend, AudioBackend::System);
    }

    #[test]
    fn audio_configuration_roundtrips_outside_project_state() {
        let mut preferences = AudioBackendPreferences::default();
        preferences.asio.input_name = Some("USB In".into());
        preferences.asio.output_name = Some("USB Out".into());
        let settings = UiSettings {
            audio_backend: AudioBackend::Asio,
            audio_device_preferences: preferences,
            audio_sample_rate: Some(48_000),
            audio_buffer_size: 128,
            ..Default::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.audio_backend, AudioBackend::Asio);
        assert_eq!(
            loaded.audio_device_preferences.asio.input_name.as_deref(),
            Some("USB In")
        );
        assert_eq!(
            loaded.audio_device_preferences.asio.output_name.as_deref(),
            Some("USB Out")
        );
        assert_eq!(loaded.audio_sample_rate, Some(48_000));
        assert_eq!(loaded.audio_buffer_size, 128);
    }

    #[test]
    fn legacy_audio_device_names_migrate_into_their_saved_backend() {
        let loaded: UiSettings = serde_json::from_str(
            r#"{
                "audio_backend": "asio",
                "preferred_audio_input": "ASIO4ALL v2",
                "preferred_audio_output": "ASIO4ALL v2"
            }"#,
        )
        .unwrap();
        let preferences = loaded.resolved_audio_device_preferences();

        assert_eq!(preferences.asio.input_name.as_deref(), Some("ASIO4ALL v2"));
        assert_eq!(preferences.asio.output_name.as_deref(), Some("ASIO4ALL v2"));
        assert_eq!(
            preferences.system,
            crate::domains::audio_settings::AudioDevicePreferences::default()
        );
    }

    #[test]
    fn old_settings_receive_the_browser_width_default() {
        let loaded: UiSettings =
            serde_json::from_str(r#"{"sample_library_roots":[],"sample_browser_open":false}"#)
                .unwrap();
        assert!(!loaded.sample_browser_open);
        assert_eq!(
            loaded.sample_browser_width,
            crate::state::BROWSER_DOCK_DEFAULT_WIDTH
        );
    }

    #[test]
    fn browser_width_roundtrips() {
        let settings = UiSettings {
            sample_browser_width: 612.0,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let loaded: UiSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.sample_browser_width, 612.0);
    }

    #[test]
    fn perform_surface_width_defaults_and_roundtrips() {
        let old: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(
            old.perform_surface_width,
            crate::state::PERFORM_SURFACE_DEFAULT_WIDTH
        );

        let settings = UiSettings {
            perform_surface_width: 704.0,
            ..UiSettings::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.perform_surface_width, 704.0);
    }

    #[test]
    fn editor_grids_default_to_zoom_adaptive_and_roundtrip() {
        use crate::state::{GridConfig, SnapGrid};

        let old: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.arrange_grid, GridConfig::default());
        assert_eq!(old.clip_grid, GridConfig::default());

        let settings = UiSettings {
            arrange_grid: GridConfig::new(SnapGrid::BAR, false, false, 0),
            clip_grid: GridConfig::new(SnapGrid::SIXTEENTH.triplet(), true, true, -2),
            ..UiSettings::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.arrange_grid, settings.arrange_grid);
        assert_eq!(loaded.clip_grid, settings.clip_grid);
    }

    #[test]
    fn an_out_of_range_grid_bias_loads_clamped_to_the_adaptive_steps() {
        use crate::state::{GridConfig, SnapGrid};

        let settings = UiSettings {
            arrange_grid: GridConfig::new(SnapGrid::EIGHTH, true, true, 100),
            clip_grid: GridConfig::new(SnapGrid::EIGHTH, true, true, -100),
            ..UiSettings::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();

        assert_eq!(loaded.arrange_grid.adaptive_bias, 7);
        assert_eq!(loaded.clip_grid.adaptive_bias, -7);
    }

    #[test]
    fn the_mix_split_is_unset_in_an_old_file_and_roundtrips() {
        let mix_split = |json: &str| {
            let settings: UiSettings = serde_json::from_str(json).unwrap();
            serde_json::to_value(settings).unwrap()["mix_detail_panel_height"].clone()
        };
        assert_eq!(mix_split("{}"), serde_json::Value::Null);
        assert_eq!(mix_split(r#"{"mix_detail_panel_height": 312.0}"#), 312.0);
    }

    #[test]
    fn detail_panel_height_is_unset_until_dragged_and_roundtrips() {
        // Never dragged: the resting height comes from the view defaults.
        let fresh: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(fresh.detail_panel_height, None);
        assert_eq!(
            serde_json::to_value(&fresh).unwrap()["detail_panel_height"],
            serde_json::Value::Null
        );

        // An old file that stored a plain number reads as that dragged height.
        let legacy: UiSettings = serde_json::from_str(r#"{"detail_panel_height": 280.0}"#).unwrap();
        assert_eq!(legacy.detail_panel_height, Some(280.0));

        let settings = UiSettings {
            detail_panel_height: Some(412.0),
            ..UiSettings::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.detail_panel_height, Some(412.0));
    }

    #[test]
    fn old_settings_enable_audition_at_unity_by_default() {
        let loaded: UiSettings = serde_json::from_str(r#"{"sample_library_roots":[]}"#).unwrap();
        assert!(loaded.audition_enabled);
        assert_eq!(loaded.audition_gain, 1.0);
    }

    #[test]
    fn audition_preferences_roundtrip() {
        let settings = UiSettings {
            audition_enabled: false,
            audition_gain: 0.42,
            ..Default::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(!loaded.audition_enabled);
        assert_eq!(loaded.audition_gain, 0.42);
    }

    #[test]
    fn project_track_deletion_confirmation_defaults_off_and_roundtrips() {
        let old: UiSettings = serde_json::from_str(r#"{"sample_library_roots":[]}"#).unwrap();
        assert!(!old.confirm_project_track_deletion);

        let settings = UiSettings {
            confirm_project_track_deletion: true,
            ..Default::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(loaded.confirm_project_track_deletion);
    }

    #[test]
    fn auto_save_defaults_on_and_roundtrips() {
        let old: UiSettings = serde_json::from_str("{}").unwrap();
        assert!(old.auto_save_enabled);

        let settings = UiSettings {
            auto_save_enabled: false,
            ..UiSettings::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(!loaded.auto_save_enabled);
    }

    #[test]
    fn settings_written_before_interface_scale_render_unscaled() {
        let loaded: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(loaded.interface_scale, INTERFACE_SCALE_DEFAULT);
        assert_eq!(loaded.clamped_interface_scale(), 1.0);
    }

    #[test]
    fn interface_scale_roundtrips() {
        let settings = UiSettings {
            interface_scale: 1.25,
            ..Default::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.interface_scale, 1.25);
        assert_eq!(loaded.clamped_interface_scale(), 1.25);
    }

    #[test]
    fn settings_written_before_colour_strength_show_vivid_colours() {
        let loaded: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(loaded.colour_strength, crate::theme::ColourStrength::Vivid);
    }

    #[test]
    fn colour_strength_roundtrips() {
        let settings = UiSettings {
            colour_strength: crate::theme::ColourStrength::Soft,
            ..Default::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.colour_strength, crate::theme::ColourStrength::Soft);
    }

    #[test]
    fn a_hand_edited_interface_scale_is_pulled_back_into_the_usable_range() {
        let tiny: UiSettings = serde_json::from_str(r#"{"interface_scale":0.05}"#).unwrap();
        assert_eq!(tiny.clamped_interface_scale(), INTERFACE_SCALE_MIN);

        let huge: UiSettings = serde_json::from_str(r#"{"interface_scale":40.0}"#).unwrap();
        assert_eq!(huge.clamped_interface_scale(), INTERFACE_SCALE_MAX);

        let negative: UiSettings = serde_json::from_str(r#"{"interface_scale":-2.0}"#).unwrap();
        assert_eq!(negative.clamped_interface_scale(), INTERFACE_SCALE_MIN);
    }

    #[test]
    fn an_uninterpretable_interface_scale_falls_back_to_unscaled() {
        assert_eq!(clamp_interface_scale(f32::NAN), INTERFACE_SCALE_DEFAULT);
        assert_eq!(clamp_interface_scale(f32::INFINITY), INTERFACE_SCALE_MAX);
        assert_eq!(
            clamp_interface_scale(f32::NEG_INFINITY),
            INTERFACE_SCALE_MIN
        );
    }

    #[test]
    fn settings_predating_the_release_check_opt_into_it_with_no_history() {
        let old: UiSettings = serde_json::from_str("{}").unwrap();
        assert!(old.check_for_updates);
        assert_eq!(old.last_update_check_unix, None);
    }

    #[test]
    fn release_check_preference_and_timestamp_roundtrip() {
        let settings = UiSettings {
            check_for_updates: false,
            last_update_check_unix: Some(1_772_000_000),
            ..Default::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(!loaded.check_for_updates);
        assert_eq!(loaded.last_update_check_unix, Some(1_772_000_000));
    }

    #[test]
    fn multiple_local_roots_roundtrip_in_ui_configuration() {
        let roots = vec![
            PathBuf::from("/samples/drums"),
            PathBuf::from("/samples/field-recordings"),
        ];
        let settings = UiSettings {
            sample_library_roots: roots.clone(),
            ..Default::default()
        };

        let json = serde_json::to_string(&settings).unwrap();
        let loaded: UiSettings = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.sample_library_roots, roots);
    }

    #[test]
    fn old_settings_receive_the_default_perform_input_mapping() {
        use crate::domains::perform::{ComputerKey, PadPosition};

        let loaded: UiSettings = serde_json::from_str(r#"{"sample_library_roots":[]}"#).unwrap();

        assert_eq!(
            loaded.input_mapping_key(PadPosition::ALL[0]),
            ComputerKey::Digit1
        );
        assert_eq!(
            loaded.input_mapping_key(PadPosition::ALL[15]),
            ComputerKey::V
        );
    }

    #[test]
    fn perform_input_mapping_roundtrips_in_global_settings() {
        use crate::domains::perform::{ComputerKey, PadPosition};

        let mut settings = UiSettings::default();
        settings
            .perform_input_mapping
            .rebind(PadPosition::ALL[0], ComputerKey::Y);
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();

        assert_eq!(
            loaded.input_mapping_key(PadPosition::ALL[0]),
            ComputerKey::Y
        );
    }

    #[test]
    fn fixed_computer_velocity_defaults_and_roundtrips_globally() {
        let old: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.fixed_computer_velocity, 100);

        let settings = UiSettings {
            fixed_computer_velocity: 73,
            ..UiSettings::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.fixed_computer_velocity, 73);
    }

    #[test]
    fn track_mute_quantization_defaults_to_immediate_and_roundtrips_globally() {
        use foniq_core::perform::TrackMuteQuantization;

        let old: UiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(
            old.track_mute_quantization,
            TrackMuteQuantization::Immediate
        );

        let settings = UiSettings {
            track_mute_quantization: TrackMuteQuantization::OneBar,
            ..UiSettings::default()
        };
        let loaded: UiSettings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(
            loaded.track_mute_quantization,
            TrackMuteQuantization::OneBar
        );
    }

    #[test]
    fn rebinding_global_input_does_not_change_project_bytes() {
        use crate::domains::perform::{ComputerKey, PadPosition};
        use foniq_core::perform::TrackMuteQuantization;

        let project = foniq_project::Project::default();
        let before = serde_json::to_vec(&project).unwrap();
        let mut settings = UiSettings::default();
        settings
            .perform_input_mapping
            .rebind(PadPosition::ALL[0], ComputerKey::Y);
        settings.track_mute_quantization = TrackMuteQuantization::OneBar;
        let after = serde_json::to_vec(&project).unwrap();

        assert_eq!(before, after);
        assert_ne!(
            settings.perform_input_mapping,
            crate::domains::perform::PerformInputMapping::default()
        );
    }
}

#[cfg(test)]
#[path = "ui_settings_recovery_tests.rs"]
mod recovery_tests;
