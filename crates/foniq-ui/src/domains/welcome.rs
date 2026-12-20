//! The welcome screen: new projects from templates, and the recent ones.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use foniq_core::effect::{EffectInfo, EffectType};
use foniq_core::id::EffectId;
use foniq_core::midi::{InstrumentKind, TrackKind};
use foniq_core::track::TrackInfo;
use foniq_project::{LauncherSceneInfo, PerformLayout, Project};

use crate::state::Workspace;

#[derive(Debug, Clone)]
pub enum WelcomeMsg {
    Open,
    /// A press on the card itself, which stays open.
    Ignore,
    SetShowAtStartup(bool),
    /// A new project from a template the application brings.
    New(ProjectTemplate),
    /// A new project from one of the user's templates.
    NewFromFile(PathBuf),
    OpenRecent(PathBuf),
    /// The file dialog of File, Open.
    Browse,
    /// The first press on a template's bin; the second deletes its file.
    AskDelete(PathBuf),
    Delete(PathBuf),
    /// Asks for the name to keep the open project under as a template.
    NameTemplate,
    /// Opens the name of one of the user's templates for another.
    StartRename(PathBuf),
    EditName(String),
    /// Saves or renames under the name typed.
    CommitName,
    CancelName,
    /// The template the application starts with, or none.
    SetDefault(Option<TemplateRef>),
    /// The pointer is on this template or project.
    Preview(TemplateRef),
    Previewed(TemplateRef, Result<ProjectSummary, String>),
    /// Hear the start of a template's or project's Arrange.
    Listen(TemplateRef),
    Listened(
        TemplateRef,
        Result<crate::app::project_preview::PreviewAudio, String>,
    ),
    StopListening,
}

/// Where hearing a preview stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Listening {
    Rendering,
    /// Playing, with what the preview left out.
    Playing(Vec<String>),
    Failed(String),
}

/// One track's row in the picture of a project: its color and where its
/// Arrange clips lie, in beats.
#[derive(Debug, Clone, PartialEq)]
pub struct OverviewLane {
    pub color_index: u8,
    pub clips: Vec<(f64, f64)>,
}

/// A template the application brings, or a project file: one of the user's
/// templates, or a recent project to preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateRef {
    BuiltIn(ProjectTemplate),
    File(PathBuf),
}

/// What a template file holds, enough to find it again once renamed or
/// moved outside the application: its length and a hash of its first
/// 64 KiB (FNV-1a, stable from one version to the next).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplatePrint {
    pub len: u64,
    pub head: u64,
}

impl TemplatePrint {
    const HEAD_BYTES: u64 = 64 * 1024;

    pub fn of(path: &Path) -> Option<Self> {
        use std::io::Read;
        let file = std::fs::File::open(path).ok()?;
        let len = file.metadata().ok()?.len();
        let mut head = Vec::new();
        file.take(Self::HEAD_BYTES).read_to_end(&mut head).ok()?;
        let hash = head.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Some(Self { len, head: hash })
    }
}

/// The one template in `folders` whose file is `print`: where a default
/// template renamed or moved outside the application went. `None` when no
/// file, or more than one, matches.
pub fn find_by_print(print: TemplatePrint, folders: &[&Path]) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = folders
        .iter()
        .flat_map(|folder| list_templates(folder))
        .map(|template| template.path)
        .filter(|path| std::fs::metadata(path).is_ok_and(|meta| meta.len() == print.len))
        .filter(|path| TemplatePrint::of(path) == Some(print))
        .collect();
    found.sort();
    found.dedup();
    if found.len() == 1 {
        found.pop()
    } else {
        None
    }
}

/// A name being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming {
    /// The template taking another name; none saves the open project.
    pub renaming: Option<PathBuf>,
    pub text: String,
    /// A first press found a template of that name: the next replaces it.
    pub replace: bool,
    /// Why the name was not taken.
    pub problem: Option<String>,
}

impl Naming {
    pub fn new(renaming: Option<PathBuf>, text: String) -> Self {
        Self {
            renaming,
            text,
            replace: false,
            problem: None,
        }
    }
}

impl WelcomeState {
    /// Puts the screen away, with a name half typed on it.
    pub fn close(&mut self) {
        self.open = false;
        self.deleting = None;
        self.naming = None;
    }
}

/// What a project holds, to show before it is opened.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectSummary {
    pub bpm: f64,
    pub tracks: Vec<String>,
    pub returns: Vec<String>,
    pub groups: usize,
    pub scenes: usize,
    pub sections: usize,
    /// Clips laid out in Arrange, and in Perform's slots.
    pub arrange_clips: usize,
    pub launcher_clips: usize,
    /// The picture: a row per track with its Arrange clips, and where the
    /// last one ends.
    pub lanes: Vec<OverviewLane>,
    pub length_beats: f64,
}

/// Each track's Arrange clips, in beats, kept takes left out.
fn overview_lanes(project: &Project) -> Vec<OverviewLane> {
    let samples_per_beat = f64::from(project.sample_rate.max(1)) * 60.0 / project.bpm.max(1.0);
    project
        .tracks
        .iter()
        .map(|track| {
            let audio = project
                .arrange
                .clips
                .iter()
                .filter(|clip| clip.track_id == track.id && clip.take_lane.is_none())
                .map(|clip| {
                    (
                        clip.position as f64 / samples_per_beat,
                        clip.duration as f64 / samples_per_beat,
                    )
                });
            let notes = project
                .arrange
                .note_clips
                .iter()
                .filter(|clip| clip.track_id == track.id)
                .map(|clip| (clip.position_beats, clip.duration_beats));
            OverviewLane {
                color_index: track.color_index,
                clips: audio
                    .chain(notes)
                    .filter(|(start, length)| start.is_finite() && length.is_finite())
                    .collect(),
            }
        })
        .collect()
}

impl ProjectSummary {
    pub fn of(project: &Project) -> Self {
        Self {
            bpm: project.bpm,
            tracks: project.tracks.iter().map(|t| t.name.clone()).collect(),
            returns: project
                .buses
                .iter()
                .filter(|bus| !bus.is_group)
                .map(|bus| bus.name.clone())
                .collect(),
            groups: project.buses.iter().filter(|bus| bus.is_group).count(),
            // A scene is a row named, or one a clip sits on.
            scenes: project
                .launcher_scenes
                .iter()
                .map(|scene| scene.row)
                .chain(project.launcher_clips.iter().map(|clip| clip.row))
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            sections: project.sections.len(),
            arrange_clips: project.arrange.clips.len() + project.arrange.note_clips.len(),
            launcher_clips: project.launcher_clips.len(),
            lanes: overview_lanes(project),
            length_beats: overview_lanes(project)
                .iter()
                .flat_map(|lane| lane.clips.iter().map(|(start, length)| start + length))
                .fold(0.0, f64::max),
        }
    }

    /// The summary in two lines.
    pub fn lines(&self) -> [String; 2] {
        use crate::i18n::tr_args;
        let count = |key: &str, number: usize| tr_args(key, |args| args.set("count", number));
        let named = |names: &[String]| {
            if names.is_empty() {
                String::new()
            } else {
                format!(": {}", names.join(", "))
            }
        };
        let mut totals = vec![
            tr_args("summary-bpm", |args| args.set("bpm", format!("{:.0}", self.bpm))),
            count("summary-arrange-clips", self.arrange_clips),
            count("summary-perform-clips", self.launcher_clips),
            count("summary-scenes", self.scenes),
        ];
        if self.sections > 0 {
            totals.push(count("summary-sections", self.sections));
        }
        if self.groups > 0 {
            totals.push(count("summary-groups", self.groups));
        }
        [
            totals.join(" · "),
            format!(
                "{}{} · {}{}",
                count("summary-tracks", self.tracks.len()),
                named(&self.tracks),
                count("summary-returns", self.returns.len()),
                named(&self.returns),
            ),
        ]
    }
}

/// The file a template called `name` is kept in, or why no file can be.
pub fn template_file(name: &str) -> Result<PathBuf, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Type a name");
    }
    // What Windows, the strictest of the systems, refuses in a file name.
    let refused = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    if name.contains(refused) || name.starts_with('.') || name.ends_with('.') {
        return Err("A name cannot hold < > : \" / \\ | ? * or start or end with a dot");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if device || name.len() > 120 {
        return Err("The system keeps that name for itself, or it is too long");
    }
    Ok(templates_dir().join(format!("{name}.{}", foniq_project::PROJECT_EXTENSION)))
}

/// A template saved by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserTemplate {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug)]
pub struct WelcomeState {
    pub open: bool,
    pub show_at_startup: bool,
    /// The user's templates, as found when the screen last opened.
    pub templates: Vec<UserTemplate>,
    /// The template whose bin was pressed once.
    pub deleting: Option<PathBuf>,
    pub naming: Option<Naming>,
    /// What the application starts with when no project is asked for.
    pub default_template: Option<TemplateRef>,
    /// What the default template's file holds, to find it once renamed.
    pub default_print: Option<TemplatePrint>,
    /// The template or project last pointed at, and what it holds once read.
    pub preview: Option<(TemplateRef, Option<Result<ProjectSummary, String>>)>,
    /// The template or project being heard, and how far that got.
    pub listening: Option<(TemplateRef, Listening)>,
}

impl Default for WelcomeState {
    fn default() -> Self {
        Self {
            open: false,
            show_at_startup: true,
            templates: Vec::new(),
            deleting: None,
            naming: None,
            default_template: None,
            default_print: None,
            preview: None,
            listening: None,
        }
    }
}

/// Where the user's templates are kept, beside the preferences.
pub fn templates_dir() -> PathBuf {
    crate::ui_settings::settings_folder().join("templates")
}

/// Whether `path` is one of the user's templates.
pub fn is_template(path: &Path) -> bool {
    path.parent() == Some(templates_dir().as_path())
}

/// The templates in `folder`, by name. A folder not there yet holds none.
pub fn list_templates(folder: &Path) -> Vec<UserTemplate> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut templates: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path.extension().is_some_and(|extension| {
                    extension.eq_ignore_ascii_case(foniq_project::PROJECT_EXTENSION)
                })
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(UserTemplate { name, path })
        })
        .collect();
    templates.sort_by_key(|template| template.name.to_lowercase());
    templates
}

/// The projects the application can start from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectTemplate {
    Empty,
    Beat,
    DrumAndBass,
    Recording,
    LiveSet,
}

impl ProjectTemplate {
    pub const ALL: [Self; 5] = [
        Self::Empty,
        Self::Beat,
        Self::DrumAndBass,
        Self::Recording,
        Self::LiveSet,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Beat => "Beat",
            Self::DrumAndBass => "Drum and Bass",
            Self::Recording => "Recording",
            Self::LiveSet => "Live set",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Empty => "No track: Perform, ready for Clips",
            Self::Beat => "Drums, bass and keys at 120 BPM, one reverb",
            Self::DrumAndBass => "Drums, sub, bass and lead at 174 BPM",
            Self::Recording => "Two audio tracks and a reverb",
            Self::LiveSet => "Four instruments and named scenes in Perform",
        }
    }

    /// The key of the name in `locales/`: the name on screen, where `name` is
    /// what the project is called.
    pub const fn name_key(self) -> &'static str {
        match self {
            Self::Empty => "template-empty",
            Self::Beat => "template-beat",
            Self::DrumAndBass => "template-drum-and-bass",
            Self::Recording => "template-recording",
            Self::LiveSet => "template-live-set",
        }
    }

    /// The key of the description in `locales/`.
    pub const fn description_key(self) -> &'static str {
        match self {
            Self::Empty => "template-empty-description",
            Self::Beat => "template-beat-description",
            Self::DrumAndBass => "template-drum-and-bass-description",
            Self::Recording => "template-recording-description",
            Self::LiveSet => "template-live-set-description",
        }
    }

    /// The view the new project opens on.
    pub const fn workspace(self) -> Workspace {
        match self {
            Self::Empty | Self::LiveSet => Workspace::Perform,
            Self::Beat | Self::DrumAndBass | Self::Recording => Workspace::Arrange,
        }
    }

    /// The new project, at `sample_rate`.
    pub fn project(self, sample_rate: u32) -> Project {
        use InstrumentKind::{AnalogDrums, FmSynth, SubtractiveSynth, WavetableSynth};
        let (bpm, instruments, audio, echo): (f64, &[(&str, InstrumentKind)], &[&str], bool) =
            match self {
                Self::Empty => (foniq_core::constants::DEFAULT_BPM, &[], &[], false),
                Self::Beat => (
                    120.0,
                    &[
                        ("Drums", AnalogDrums),
                        ("Bass", SubtractiveSynth),
                        ("Keys", WavetableSynth),
                    ],
                    &[],
                    false,
                ),
                Self::DrumAndBass => (
                    174.0,
                    &[
                        ("Drums", AnalogDrums),
                        ("Sub", SubtractiveSynth),
                        ("Bass", FmSynth),
                        ("Lead", WavetableSynth),
                    ],
                    &[],
                    true,
                ),
                Self::Recording => (
                    foniq_core::constants::DEFAULT_BPM,
                    &[],
                    &["Audio 1", "Audio 2"],
                    false,
                ),
                Self::LiveSet => (
                    128.0,
                    &[
                        ("Drums", AnalogDrums),
                        ("Bass", SubtractiveSynth),
                        ("Chords", WavetableSynth),
                        ("Lead", FmSynth),
                    ],
                    &[],
                    true,
                ),
            };

        let mut tracks = Vec::new();
        for &(name, kind) in instruments {
            let mut track = TrackInfo::new(name);
            track.kind = TrackKind::Midi;
            track.instrument = Some(kind);
            tracks.push(track);
        }
        tracks.extend(audio.iter().map(|&name| TrackInfo::new(name)));
        for (index, track) in tracks.iter_mut().enumerate() {
            track.color_index = (index % 8) as u8;
        }

        let mut buses = Vec::new();
        if !tracks.is_empty() {
            buses.push(return_track("Reverb", 5, EffectType::Reverb, sample_rate));
        }
        if echo {
            buses.push(return_track("Echo", 6, EffectType::Echo, sample_rate));
        }

        let scenes = if self == Self::LiveSet {
            (0..)
                .zip(["Intro", "Verse", "Chorus", "Break", "Outro"])
                .map(|(row, name)| LauncherSceneInfo {
                    row,
                    name: name.to_string(),
                    color_index: Some((row % 8) as u8),
                    tempo: None,
                    signature: None,
                })
                .collect()
        } else {
            Vec::new()
        };

        Project {
            // Opens untitled, as a demonstration does: Save asks for a name.
            demonstration: true,
            name: self.name().to_string(),
            bpm,
            sample_rate,
            tracks,
            buses,
            perform_layout: PerformLayout::Clips,
            view: None,
            launcher_scenes: scenes,
            ..Project::default()
        }
    }
}

/// A return holding one effect, wholly wet.
fn return_track(name: &str, color: u8, effect: EffectType, sample_rate: u32) -> TrackInfo {
    let device = foniq_dsp::factory::create_effect(effect, sample_rate as f32);
    let params = device
        .param_descriptors()
        .iter()
        .map(|descriptor| {
            // The sends set how much is heard.
            if descriptor.name == "Mix" {
                descriptor.max
            } else {
                descriptor.default
            }
        })
        .collect();
    let mut track = TrackInfo::new(name);
    track.color_index = color;
    track.effects.push(EffectInfo {
        grid: None,
        id: EffectId::new(),
        effect_type: effect,
        bypass: false,
        params,
        plugin: None,
        sidechains: Vec::new(),
        inactive_sidechains: Vec::new(),
        rack: None,
    });
    track
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_the_project_files_of_their_folder_by_name() {
        let folder = tempfile::tempdir().unwrap();
        for file in ["b set.foniq", "A beat.FONIQ", "notes.txt"] {
            std::fs::write(folder.path().join(file), b"x").unwrap();
        }
        std::fs::create_dir(folder.path().join("sub.foniq")).unwrap();

        let names: Vec<_> = list_templates(folder.path())
            .into_iter()
            .map(|template| template.name)
            .collect();

        assert_eq!(names, ["A beat", "b set"]);
        assert!(list_templates(&folder.path().join("absent")).is_empty());
    }

    #[test]
    fn a_template_name_must_make_a_file() {
        for name in [
            "", "  ", "a/b", "a\\b", "what?", ".hidden", "end.", "CON", "com3",
        ] {
            assert!(template_file(name).is_err(), "{name:?}");
        }
        let file = template_file("  Mon studio v1.2 ").unwrap();
        assert!(is_template(&file));
        assert_eq!(file.file_name().unwrap(), "Mon studio v1.2.foniq");
    }

    #[test]
    fn a_summary_says_what_a_template_holds() {
        let summary = ProjectSummary::of(&ProjectTemplate::LiveSet.project(48_000));

        let [totals, parts] = summary.lines();

        assert_eq!(
            totals,
            "128 BPM · 0 Arrange clips · 0 Perform clips · 5 scenes"
        );
        assert_eq!(
            parts,
            "4 tracks: Drums, Bass, Chords, Lead · 2 returns: Reverb, Echo"
        );
    }

    #[test]
    fn a_summary_counts_the_scenes_clips_sit_on_unnamed() {
        let mut project = Project::default();
        for row in [0, 3, 3] {
            project
                .launcher_clips
                .push(foniq_project::LauncherClipInfo {
                    id: foniq_core::id::ClipId::new(),
                    track_id: foniq_core::id::TrackId::new(),
                    row,
                    timeline: Default::default(),
                    launch: Default::default(),
                });
        }

        let summary = ProjectSummary::of(&project);

        assert_eq!((summary.launcher_clips, summary.scenes), (3, 2));
    }

    #[test]
    fn every_template_opens_untitled_with_its_returns_wholly_wet() {
        for template in ProjectTemplate::ALL {
            let project = template.project(48_000);
            assert!(project.demonstration, "{}", template.name());
            assert_eq!(project.perform_layout, PerformLayout::Clips);
            for bus in &project.buses {
                let device = foniq_dsp::factory::create_effect(bus.effects[0].effect_type, 48e3);
                let mix = device
                    .param_descriptors()
                    .iter()
                    .position(|descriptor| descriptor.name == "Mix")
                    .expect("a return effect has a Mix");
                assert_eq!(
                    bus.effects[0].params[mix],
                    device.param_descriptors()[mix].max
                );
            }
        }
    }
}
