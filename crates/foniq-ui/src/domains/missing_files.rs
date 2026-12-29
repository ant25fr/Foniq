//! The audio files a project names and could not find: which they are, what
//! plays each, and where a search found them again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use foniq_core::track::{InstrumentStateInfo, MediaSourceRef};
use foniq_project::Project;

use crate::message::{ProjectLoadResult, UnresolvedTimelineClip};

/// The files of one name a search keeps to choose from.
const CANDIDATES: usize = 64;

#[derive(Debug, Clone)]
pub enum MissingFilesMsg {
    Open,
    Close,
    /// Ask for a folder to search.
    SearchFolder,
    FolderChosen(Option<PathBuf>),
    /// Ask where one file is.
    Locate(usize),
    Located(usize, Option<PathBuf>),
    /// What a search found: the file chosen for each original path.
    Searched(HashMap<PathBuf, PathBuf>),
    /// Stops the searches still walking folders.
    StopSearch,
    /// Relink every file found.
    Apply,
    Applied(Box<Result<ProjectLoadResult, String>>),
}

/// One missing file.
#[derive(Debug, Clone, PartialEq)]
pub struct MissingEntry {
    /// The path the project names.
    pub original: PathBuf,
    pub name: String,
    /// The clips that play it.
    pub clips: usize,
    /// The instrument samples, pads, tables and Grid modules that play it.
    pub devices: usize,
    /// How long the file must last for every clip of it, in seconds, when
    /// the clips tell (not warped nor stretched).
    pub needed_seconds: Option<f64>,
    /// Where it was found, or chosen by hand.
    pub found: Option<PathBuf>,
}

/// What a search looks for: one missing file.
#[derive(Debug, Clone)]
pub struct Wanted {
    pub original: PathBuf,
    /// Its name in lower case.
    pub name: String,
    pub needed_seconds: Option<f64>,
}

/// The searches in flight: how many files they have looked at, and whether
/// they were asked to stop. Shared with the threads that walk.
#[derive(Debug, Default)]
pub struct SearchControl {
    stop: AtomicBool,
    looked: AtomicUsize,
}

impl SearchControl {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn looked(&self) -> usize {
        self.looked.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Default)]
pub struct MissingFilesState {
    pub open: bool,
    pub entries: Vec<MissingEntry>,
    /// Searches still walking folders.
    pub searching: usize,
    /// The project and its revision the reload with the files relinked was
    /// asked for.
    pub relinking: Option<(u64, u64)>,
    /// Theirs, renewed when a search starts with none in flight.
    pub control: Arc<SearchControl>,
}

impl MissingFilesState {
    /// The files still to find.
    pub fn unfound(&self) -> Vec<Wanted> {
        self.entries
            .iter()
            .filter(|entry| entry.found.is_none())
            .map(|entry| Wanted {
                original: entry.original.clone(),
                name: entry.name.to_lowercase(),
                needed_seconds: entry.needed_seconds,
            })
            .collect()
    }

    /// The control for a search about to start.
    pub fn begin_search(&mut self) -> Arc<SearchControl> {
        if self.searching == 0 {
            self.control = Arc::new(SearchControl::default());
        }
        self.searching += 1;
        Arc::clone(&self.control)
    }

    /// Takes what a search found for the files not found yet: a file chosen
    /// by hand keeps its choice.
    pub fn take_found(&mut self, found: &HashMap<PathBuf, PathBuf>) {
        self.searching = self.searching.saturating_sub(1);
        for entry in &mut self.entries {
            if entry.found.is_none() {
                entry.found = found.get(&entry.original).cloned();
            }
        }
    }

    pub fn found_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.found.is_some())
            .count()
    }
}

/// The local files `unresolved` clips name that are not on disk, each once.
/// `sample_rate` is the project's, which clip lengths count in.
pub fn missing_of(unresolved: &[UnresolvedTimelineClip], sample_rate: u32) -> Vec<MissingEntry> {
    let mut entries: Vec<MissingEntry> = Vec::new();
    for clip in unresolved {
        let Some(MediaSourceRef::LocalFile { path }) = clip.info.resolved_source() else {
            continue;
        };
        if path.is_file() {
            continue;
        }
        let needed = needed_seconds(&clip.info, sample_rate);
        match entries.iter_mut().find(|entry| entry.original == *path) {
            Some(entry) => {
                entry.clips += 1;
                entry.needed_seconds = match (entry.needed_seconds, needed) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (a, b) => a.or(b),
                };
            }
            None => entries.push(MissingEntry {
                original: path.clone(),
                name: path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                clips: 1,
                devices: 0,
                needed_seconds: needed,
                found: None,
            }),
        }
    }
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

/// Runs `visit` on every file the instruments and Grid modules of `project`
/// name.
fn for_each_device_source(project: &mut Project, mut visit: impl FnMut(&mut MediaSourceRef)) {
    let channels = project
        .tracks
        .iter_mut()
        .chain(project.buses.iter_mut())
        .chain(project.master.iter_mut());
    for track in channels {
        match &mut track.native_instrument {
            Some(InstrumentStateInfo::Sampler { source, zones, .. }) => {
                source.iter_mut().for_each(&mut visit);
                zones.iter_mut().for_each(|zone| visit(&mut zone.source));
            }
            Some(InstrumentStateInfo::HybridSynth { table, .. }) => {
                table.iter_mut().for_each(&mut visit);
            }
            Some(InstrumentStateInfo::DrumRack { pads }) => pads
                .iter_mut()
                .filter_map(|pad| pad.source.as_mut())
                .for_each(&mut visit),
            _ => {}
        }
        for sample in track.grid_samples_mut() {
            visit(&mut sample.source);
        }
    }
}

/// Adds to `entries` the local files the devices of `project` name that are
/// not on disk.
pub fn add_missing_devices(entries: &mut Vec<MissingEntry>, project: &mut Project) {
    for_each_device_source(project, |source| {
        let MediaSourceRef::LocalFile { path } = source else {
            return;
        };
        if path.is_file() {
            return;
        }
        match entries.iter_mut().find(|entry| entry.original == *path) {
            Some(entry) => entry.devices += 1,
            None => entries.push(MissingEntry {
                original: path.clone(),
                name: path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                clips: 0,
                devices: 1,
                needed_seconds: None,
                found: None,
            }),
        }
    });
    entries.sort_by_key(|entry| entry.name.to_lowercase());
}

/// Points every device of `project` whose file was found at it; how many.
pub fn relink_devices(project: &mut Project, entries: &[MissingEntry]) -> usize {
    let mut moved = 0;
    for_each_device_source(project, |source| {
        let MediaSourceRef::LocalFile { path } = source else {
            return;
        };
        if let Some(found) = entries
            .iter()
            .find(|entry| entry.original == *path)
            .and_then(|entry| entry.found.clone())
        {
            *path = found;
            moved += 1;
        }
    });
    moved
}

/// How much of its file a clip plays, in seconds: the end of its loop or of
/// its region. `None` for a warped or stretched clip, whose frames are not
/// the file's.
fn needed_seconds(info: &foniq_core::track::ClipInfo, sample_rate: u32) -> Option<f64> {
    if info.warped || !info.stretch.is_default() || sample_rate == 0 {
        return None;
    }
    let end = if info.loop_enabled {
        info.loop_end
    } else {
        info.source_offset.saturating_add(info.duration)
    };
    Some(end as f64 / f64::from(sample_rate))
}

/// Walks `folders` for files named as in `names` (lower case), keeping up to
/// [`CANDIDATES`] of each name, until every folder is walked or `control`
/// is stopped. Links are followed, to folders as to files; each folder is
/// walked once, by its real path, so a link back up the tree cannot loop.
pub fn search(
    folders: &[PathBuf],
    names: &[String],
    control: &SearchControl,
) -> HashMap<String, Vec<PathBuf>> {
    let mut found: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut walked: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    let mut stack: Vec<PathBuf> = folders.to_vec();
    while let Some(folder) = stack.pop() {
        if control.stopped() {
            break;
        }
        let real = std::fs::canonicalize(&folder).unwrap_or_else(|_| folder.clone());
        if !walked.insert(real) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            control.looked.fetch_add(1, Ordering::Relaxed);
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            // A link is taken for what it points at; a broken one is skipped.
            let (is_dir, is_file) = if kind.is_symlink() {
                match std::fs::metadata(&path) {
                    Ok(target) => (target.is_dir(), target.is_file()),
                    Err(_) => continue,
                }
            } else {
                (kind.is_dir(), kind.is_file())
            };
            if is_dir {
                stack.push(path);
            } else if is_file {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if names.contains(&name) {
                    let same = found.entry(name).or_default();
                    if same.len() < CANDIDATES {
                        same.push(path);
                    }
                }
            }
        }
    }
    found
}

/// For each of `wanted`, the best of the files found under its name: one
/// long enough for its clips (by `seconds`, a file's length), then the one
/// whose folders end as the original's did (`Drums/Kicks/kick.wav` before
/// `Old/kick.wav`), then the first found.
pub fn choose(
    wanted: &[Wanted],
    found: &HashMap<String, Vec<PathBuf>>,
    seconds: impl Fn(&Path) -> Option<f64>,
) -> HashMap<PathBuf, PathBuf> {
    let mut chosen = HashMap::new();
    for want in wanted {
        let Some(candidates) = found.get(&want.name) else {
            continue;
        };
        let best = candidates
            .iter()
            .filter(|candidate| long_enough(want.needed_seconds, seconds(candidate)))
            .enumerate()
            .max_by_key(|(order, candidate)| {
                (
                    shared_folders(&want.original, candidate),
                    std::cmp::Reverse(*order),
                )
            })
            .map(|(_, candidate)| candidate.clone());
        if let Some(best) = best {
            chosen.insert(want.original.clone(), best);
        }
    }
    chosen
}

/// Whether a file of `length` seconds holds what its clips play; a length
/// the file does not tell is taken on trust.
fn long_enough(needed: Option<f64>, length: Option<f64>) -> bool {
    match (needed, length) {
        (Some(needed), Some(length)) => length >= needed * 0.99 - 0.01,
        _ => true,
    }
}

/// How many folder names `a` and `b` share, counting up from their files.
fn shared_folders(a: &Path, b: &Path) -> usize {
    let names = |path: &Path| -> Vec<String> {
        path.parent()
            .map(|parent| {
                parent
                    .components()
                    .rev()
                    .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
                    .collect()
            })
            .unwrap_or_default()
    };
    names(a)
        .iter()
        .zip(names(b).iter())
        .take_while(|(x, y)| x == y)
        .count()
}

/// The folder a missing file's project lives in, to search first.
pub fn project_folder(project: Option<&Path>) -> Option<PathBuf> {
    project.and_then(Path::parent).map(Path::to_path_buf)
}

/// `unresolved` with every clip whose file was found pointed at it.
pub fn relinked(unresolved: &mut [UnresolvedTimelineClip], entries: &[MissingEntry]) -> usize {
    let mut moved = 0;
    for clip in unresolved {
        let Some(MediaSourceRef::LocalFile { path }) = clip.info.resolved_source().cloned() else {
            continue;
        };
        let Some(found) = entries
            .iter()
            .find(|entry| entry.original == path)
            .and_then(|entry| entry.found.clone())
        else {
            continue;
        };
        clip.info.source = Some(MediaSourceRef::LocalFile {
            path: found.clone(),
        });
        clip.info.file_path = Some(found);
        moved += 1;
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::id::{ClipId, TrackId};
    use foniq_core::track::ClipInfo;
    use foniq_project::TimelineLocation;

    fn clip(path: &Path) -> UnresolvedTimelineClip {
        UnresolvedTimelineClip {
            location: TimelineLocation::Arrange,
            info: ClipInfo {
                gain_envelope: Default::default(),
                muted: false,
                stretch: Default::default(),
                take_lane: None,
                color_index: None,
                id: ClipId::new(),
                track_id: TrackId::new(),
                name: "clip".into(),
                position: 0,
                source_offset: 0,
                start_marker: Some(0),
                duration: 100,
                file_path: Some(path.to_path_buf()),
                source: Some(MediaSourceRef::LocalFile {
                    path: path.to_path_buf(),
                }),
                loop_enabled: false,
                loop_start: 0,
                loop_end: 100,
                gain_db: Default::default(),
                fades: Default::default(),
                playback_direction: Default::default(),
                transient_markers: Default::default(),
                warp_markers: Default::default(),
                transpose: Default::default(),
                original_bpm: None,
                warped: false,
                warped_to_bpm: None,
            },
        }
    }

    #[test]
    fn missing_files_are_listed_once_with_their_clips_and_found_by_name() {
        let folder = tempfile::tempdir().unwrap();
        let moved = folder.path().join("deep").join("more");
        std::fs::create_dir_all(&moved).unwrap();
        std::fs::write(moved.join("Kick.WAV"), b"x").unwrap();
        let gone = folder.path().join("old").join("kick.wav");
        let other = folder.path().join("old").join("snare.wav");
        let mut clips = vec![clip(&gone), clip(&gone), clip(&other)];

        let mut state = MissingFilesState {
            entries: missing_of(&clips, 48_000),
            ..Default::default()
        };
        assert_eq!(state.entries.len(), 2);
        assert_eq!(state.entries[0].clips, 2);

        let wanted = state.unfound();
        let names: Vec<String> = wanted.iter().map(|want| want.name.clone()).collect();
        let control = state.begin_search();
        let found = search(&[folder.path().to_path_buf()], &names, &control);
        state.take_found(&choose(&wanted, &found, |_| None));
        assert_eq!(state.searching, 0);
        assert_eq!(state.found_count(), 1);
        assert_eq!(state.entries[0].found, Some(moved.join("Kick.WAV")));

        assert_eq!(relinked(&mut clips, &state.entries), 2);
        assert_eq!(
            clips[0].info.resolved_source(),
            Some(&MediaSourceRef::LocalFile {
                path: moved.join("Kick.WAV")
            })
        );
        assert_eq!(clips[2].info.file_path, Some(other));
    }

    #[test]
    fn of_two_files_of_the_name_the_one_long_enough_in_the_same_folders_wins() {
        let wanted = [Wanted {
            original: PathBuf::from("/old/Drums/Kicks/kick.wav"),
            name: "kick.wav".into(),
            needed_seconds: Some(2.0),
        }];
        let short = PathBuf::from("/new/Drums/Kicks/kick.wav");
        let elsewhere = PathBuf::from("/new/Other/kick.wav");
        let right = PathBuf::from("/disk/Samples/Drums/Kicks/kick.wav");
        let found = HashMap::from([(
            "kick.wav".to_string(),
            vec![elsewhere.clone(), short.clone(), right.clone()],
        )]);
        let length = |path: &Path| Some(if path == short { 0.5 } else { 3.0 });
        let chosen = choose(&wanted, &found, length);
        assert_eq!(chosen.get(&wanted[0].original), Some(&right));
        // Only files too short: none is taken.
        let chosen = choose(&wanted, &found, |_| Some(1.0));
        assert!(chosen.is_empty());
        // A length the file does not tell is trusted; the first found wins
        // among equals.
        let chosen = choose(&wanted, &found, |_| None);
        assert_eq!(chosen.get(&wanted[0].original), Some(&short));
    }

    #[test]
    fn a_stopped_search_ends_and_counts_what_it_looked_at() {
        let folder = tempfile::tempdir().unwrap();
        for i in 0..20 {
            std::fs::write(folder.path().join(format!("{i}.wav")), b"x").unwrap();
        }
        let control = SearchControl::default();
        let found = search(&[folder.path().to_path_buf()], &["3.wav".into()], &control);
        assert_eq!(found.len(), 1);
        assert_eq!(control.looked(), 20);
        control.stop();
        assert!(search(&[folder.path().to_path_buf()], &["3.wav".into()], &control).is_empty());
    }

    #[test]
    fn a_clip_says_how_long_its_file_must_be_unless_warped() {
        let mut clips = vec![
            clip(Path::new("/gone/a.wav")),
            clip(Path::new("/gone/a.wav")),
        ];
        clips[1].info.source_offset = 100;
        let entries = missing_of(&clips, 100);
        assert_eq!(entries[0].needed_seconds, Some(2.0));
        clips[0].info.warped = true;
        clips[1].info.warped = true;
        assert_eq!(missing_of(&clips, 100)[0].needed_seconds, None);
    }

    /// A link to a folder, or `None` where the system refuses one (Windows
    /// without the right to make links).
    fn link_folder(target: &Path, link: &Path) -> Option<()> {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(target, link);
        made.ok()
    }

    #[test]
    fn a_search_follows_links_and_a_link_back_up_does_not_loop() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("project");
        let library = root.path().join("library");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&library).unwrap();
        std::fs::write(library.join("pad.wav"), b"x").unwrap();
        let (Some(()), Some(())) = (
            link_folder(&library, &project.join("samples")),
            link_folder(&project, &project.join("back")),
        ) else {
            eprintln!("links cannot be made here: nothing to check");
            return;
        };

        let found = search(
            std::slice::from_ref(&project),
            &["pad.wav".into(), "absent.wav".into()],
            &SearchControl::default(),
        );

        assert_eq!(
            found.get("pad.wav").and_then(|all| all.first()),
            Some(&project.join("samples").join("pad.wav"))
        );
    }
}
