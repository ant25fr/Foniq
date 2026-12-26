//! The wavetable library of the Hybrid Synth: the factory tables and the ones
//! imported, each shown as its frames in depth. An imported file is copied to
//! the library's folder, so every project can use it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;
use foniq_core::track::MediaSourceRef;
use foniq_core::wavetables::{tables, TableRef, Wavetable, TABLE_NAMES};
use foniq_instruments::hybrid::{oscillator, param, table_audio, IMPORTED_TABLE};
use iced::widget::{button, canvas, column, container, row, scrollable, text, Space};
use iced::{mouse, Alignment, Color, Element, Length, Point, Rectangle, Renderer, Task, Theme};

use crate::theme as th;
use crate::widgets::shell_card::shell_card;
use crate::widgets::wavetable_display::{draw_stack, Stack};

use super::*;

/// The most imported tables shown; each holds two megabytes while open.
const MOST_TABLES: usize = 64;
/// A file larger than this is not a wavetable.
const LARGEST_FILE: u64 = 16 * 1024 * 1024;
const COLUMNS: usize = 4;
const TILE_W: f32 = 160.0;
const PREVIEW_H: f32 = 84.0;

#[derive(Debug, Clone)]
pub enum WavetableMsg {
    Open(TrackId),
    Close,
    Scanned(Vec<UserTable>),
    /// Asks for a file to bring into the library.
    Import,
    Imported(Result<Vec<UserTable>, String>),
    /// A choice of `param::TABLE` that needs no file.
    Choose(TrackId, usize),
    /// An imported table, by its file.
    ChooseFile(TrackId, PathBuf),
    Loaded(TrackId, PathBuf, Result<Arc<DecodedAudio>, String>),
}

#[derive(Debug, Clone)]
pub struct UserTable {
    name: String,
    path: PathBuf,
    table: Arc<Wavetable>,
}

#[derive(Debug)]
pub(super) struct WavetableLibrary {
    track_id: TrackId,
    users: Vec<UserTable>,
    busy: bool,
    error: Option<String>,
}

fn folder() -> PathBuf {
    crate::ui_settings::settings_folder().join("wavetables")
}

fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The audio of a file small enough to be a wavetable.
fn decode(path: &Path) -> Result<DecodedAudio, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > LARGEST_FILE {
        return Err("the file is too large for a wavetable".into());
    }
    foniq_audio_io::file_io::decode_audio_file(path).map_err(|e| e.to_string())
}

fn read_table(path: &Path) -> Result<Wavetable, String> {
    let audio = decode(path)?;
    let cycles = audio.channels.first().ok_or("the file holds no audio")?;
    Wavetable::from_cycles(cycles).ok_or_else(|| "the file holds no wavetable".into())
}

/// The library's tables, by name. A file that cannot be read is left out.
fn scan(folder: &Path) -> Vec<UserTable> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_file())
        .collect();
    // By name, not by file: "saw" comes before "saw 2".
    paths.sort_by_key(|path| name_of(path));
    paths
        .into_iter()
        .filter_map(|path| {
            let table = Arc::new(read_table(&path).ok()?);
            Some(UserTable {
                name: name_of(&path),
                path,
                table,
            })
        })
        .take(MOST_TABLES)
        .collect()
}

/// Copies `from` into `folder` under a name no other file there has, once it
/// has been read as a wavetable.
fn import(from: &Path, folder: &Path) -> Result<(), String> {
    read_table(from)?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let stem = name_of(from);
    let extension = from
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_else(|| "wav".into());
    let free = (1..1_000)
        .map(|n| match n {
            1 => folder.join(format!("{stem}.{extension}")),
            n => folder.join(format!("{stem} {n}.{extension}")),
        })
        .find(|path| !path.exists())
        .ok_or("too many files of that name")?;
    std::fs::copy(from, free).map_err(|e| e.to_string())?;
    Ok(())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

impl App {
    pub(super) fn update_wavetables(&mut self, message: WavetableMsg) -> Task<Message> {
        match message {
            WavetableMsg::Open(track_id) => {
                self.wavetable_library = Some(WavetableLibrary {
                    track_id,
                    users: Vec::new(),
                    busy: true,
                    error: None,
                });
                return Task::perform(blocking(|| Ok(scan(&folder()))), |users| {
                    Message::Wavetables(WavetableMsg::Scanned(users.unwrap_or_default()))
                });
            }
            WavetableMsg::Close => self.wavetable_library = None,
            WavetableMsg::Scanned(users) => {
                if let Some(library) = &mut self.wavetable_library {
                    library.users = users;
                    library.busy = false;
                }
            }
            WavetableMsg::Import => {
                let Some(library) = &mut self.wavetable_library else {
                    return Task::none();
                };
                library.busy = true;
                library.error = None;
                return Task::perform(
                    async {
                        let picked = rfd::AsyncFileDialog::new()
                            .set_title("Import Wavetable")
                            .add_filter(
                                "Supported Audio",
                                foniq_core::audio_format::SUPPORTED_AUDIO_EXTENSIONS,
                            )
                            .pick_file()
                            .await
                            .map(|handle| handle.path().to_path_buf());
                        blocking(move || {
                            if let Some(path) = picked {
                                import(&path, &folder())?;
                            }
                            Ok(scan(&folder()))
                        })
                        .await
                    },
                    |result| Message::Wavetables(WavetableMsg::Imported(result)),
                );
            }
            WavetableMsg::Imported(result) => {
                if let Some(library) = &mut self.wavetable_library {
                    library.busy = false;
                    match result {
                        Ok(users) => library.users = users,
                        Err(error) => library.error = Some(format!("Could not import: {error}")),
                    }
                }
            }
            WavetableMsg::Choose(track_id, choice) => {
                if choice < IMPORTED_TABLE {
                    self.choose_table(track_id, choice);
                    self.wavetable_library = None;
                }
            }
            WavetableMsg::ChooseFile(track_id, path) => {
                let file = path.clone();
                return Task::perform(
                    blocking(move || {
                        let audio = decode(&file)?;
                        table_audio(&audio)
                            .map(Arc::new)
                            .ok_or_else(|| "the file holds no wavetable".into())
                    }),
                    move |result| {
                        Message::Wavetables(WavetableMsg::Loaded(track_id, path.clone(), result))
                    },
                );
            }
            WavetableMsg::Loaded(track_id, path, result) => match result {
                Ok(audio) => {
                    self.load_table(track_id, path, audio);
                    self.wavetable_library = None;
                }
                Err(error) => {
                    if let Some(library) = &mut self.wavetable_library {
                        library.error = Some(format!("Could not load: {error}"));
                    }
                }
            },
        }
        Task::none()
    }

    fn is_hybrid(&self, track_id: TrackId) -> bool {
        self.state
            .find_track(track_id)
            .is_some_and(|track| track.instrument_kind == Some(InstrumentKind::HybridSynth))
    }

    /// Puts the oscillator on the wavetable `choice`.
    fn choose_table(&mut self, track_id: TrackId, choice: usize) {
        if !self.is_hybrid(track_id) {
            return;
        }
        for (index, value) in [
            (param::OSCILLATOR, oscillator::WAVETABLE as f32),
            (param::TABLE, choice as f32),
        ] {
            let Some(track) = self.state.find_track_mut(track_id) else {
                return;
            };
            if track.instrument_params.len() <= index {
                let descriptors = foniq_instruments::hybrid::HYBRID_PARAMS;
                let from = track.instrument_params.len();
                track
                    .instrument_params
                    .extend(descriptors.iter().skip(from).map(|d| d.default));
            }
            track.instrument_params[index] = value;
            self.send_command(EngineCommand::SetInstrumentParam {
                track_id,
                param_index: index,
                value,
            });
        }
    }

    fn load_table(&mut self, track_id: TrackId, path: PathBuf, audio: Arc<DecodedAudio>) {
        if !self.is_hybrid(track_id) {
            return;
        }
        let source = MediaSourceRef::LocalFile { path };
        let name = source.display_name();
        if let Some(track) = self.state.find_track_mut(track_id) {
            track.sample_name = Some(name.clone());
            track.sample_source = Some(source);
            track.sample_audio = Some(Arc::clone(&audio));
        }
        self.send_command(EngineCommand::LoadSamplerSample {
            track_id,
            sample: audio,
            sample_name: name,
        });
        self.choose_table(track_id, IMPORTED_TABLE);
    }

    pub(super) fn view_wavetable_library(&self) -> Element<'_, Message> {
        let Some(library) = &self.wavetable_library else {
            return Space::new(0, 0).into();
        };
        let track_id = library.track_id;
        let chosen = self.state.find_track(track_id).map(|track| {
            let choice = track.instrument_params.get(param::TABLE);
            let choice = choice.copied().unwrap_or_default().round() as usize;
            (choice, track.sample_source.clone())
        });
        let (choice, source) = chosen.unwrap_or((0, None));
        let factory = tables()
            .iter()
            .zip(TABLE_NAMES)
            .enumerate()
            .map(|(index, (table, name))| {
                let press = WavetableMsg::Choose(track_id, index + 1);
                tile(name.into(), table.view(), choice == index + 1, press)
            })
            .collect::<Vec<Element<'_, Message>>>();
        let users = library
            .users
            .iter()
            .map(|user| {
                let lit = choice == IMPORTED_TABLE
                    && source
                        == Some(MediaSourceRef::LocalFile {
                            path: user.path.clone(),
                        });
                let press = WavetableMsg::ChooseFile(track_id, user.path.clone());
                tile(user.name.clone(), user.table.view(), lit, press)
            })
            .collect::<Vec<Element<'_, Message>>>();

        let small = |label: &'static str, press: Option<WavetableMsg>| {
            button(text(label).size(12))
                .padding([3, 10])
                .on_press_maybe(press.map(Message::Wavetables))
                .style(crate::widgets::control_style::style(None))
        };
        let header = row![
            text("Wavetables").size(16).color(th::text()),
            Space::with_width(Length::Fill),
            small(
                "By Timbre",
                (choice != 0).then_some(WavetableMsg::Choose(track_id, 0))
            ),
            small("Import…", (!library.busy).then_some(WavetableMsg::Import)),
            small("Close", Some(WavetableMsg::Close)),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let note = |line: String| text(line).size(11).color(th::text_dim());
        let mut content = column![
            note("Factory".into()),
            grid(factory),
            note("Imported".into())
        ]
        .spacing(8);
        content = if !users.is_empty() {
            content.push(grid(users))
        } else if library.busy {
            content.push(note("Reading…".into()))
        } else {
            content.push(note(
                "Import a WAV of 2048-sample frames, or a single cycle.".into(),
            ))
        };
        let mut body = column![header].spacing(10);
        if let Some(error) = &library.error {
            body = body.push(note(error.clone()));
        }
        let body = body.push(scrollable(content).height(Length::Fill));
        let width = COLUMNS as f32 * (TILE_W + 8.0) + (COLUMNS as f32 - 1.0) * 8.0 + 36.0;
        let card = container(shell_card(container(body).padding(14)))
            .width(width)
            .max_height(560.0);
        container(card)
            .center(Length::Fill)
            .padding(20)
            .style(|_: &Theme| container::Style {
                background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.55).into()),
                ..Default::default()
            })
            .into()
    }
}

/// A table of the library: its preview over its name, lit when chosen.
fn tile<'a>(
    name: String,
    table: TableRef<'a>,
    lit: bool,
    press: WavetableMsg,
) -> Element<'a, Message> {
    let accent = th::track_color(4);
    let preview = canvas(Preview {
        samples: table,
        accent,
    })
    .width(TILE_W)
    .height(PREVIEW_H);
    button(
        column![preview, text(name).size(11).color(th::text())]
            .spacing(4)
            .align_x(Alignment::Center),
    )
    .padding(4)
    .on_press(Message::Wavetables(press))
    .style(move |_: &Theme, status| button::Style {
        background: Some(th::bg_dark().into()),
        text_color: th::text(),
        border: iced::Border {
            color: if lit || status == button::Status::Hovered {
                accent
            } else {
                th::border()
            },
            width: if lit { 2.0 } else { 1.0 },
            radius: 4.0.into(),
        },
        ..Default::default()
    })
    .into()
}

fn grid<'a>(tiles: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut rows = column![].spacing(8);
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        rows = rows.push(row(tiles.by_ref().take(COLUMNS)).spacing(8));
    }
    rows.into()
}

/// One table's frames in depth.
struct Preview<'a> {
    samples: TableRef<'a>,
    accent: Color,
}

impl canvas::Program<Message> for Preview<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let area = Rectangle::new(Point::ORIGIN, bounds.size());
        let look = Stack {
            accent: self.accent,
            line: 0.7,
            played: 1.5,
            fewest: 8,
        };
        draw_stack(&mut frame, area, self.samples, 0.5, &|phase| phase, look);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domains::devices::DevicesMsg;
    use crate::state::ProjectTrack;
    use foniq_core::midi::TrackKind;

    /// A mono WAV of `samples`, 16 bits.
    fn wav(path: &Path, samples: &[i16]) {
        let data = samples.len() as u32 * 2;
        let mut bytes = b"RIFF".to_vec();
        bytes.extend((36 + data).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        for word in [16u32, 0x0001_0001, 48_000, 96_000, 0x0010_0002] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(b"data");
        bytes.extend(data.to_le_bytes());
        bytes.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        std::fs::write(path, bytes).unwrap();
    }

    /// Loading a table puts it on the oscillator, saves its file with the
    /// project, and undoes in one step.
    fn chooses(file: &Path) {
        let mut app = super::super::test_support::app();
        let mut track = ProjectTrack::new(TrackId::new(), "Lead".into(), 2);
        track.kind = TrackKind::Midi;
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let _ = app.update(Message::Devices(DevicesMsg::SetTrackInstrument(
            id,
            InstrumentKind::HybridSynth,
        )));
        app.state.project.history = Default::default();
        let _ = app.update(Message::Wavetables(WavetableMsg::Open(id)));
        let audio = Arc::new(table_audio(&decode(file).unwrap()).unwrap());
        let loaded = WavetableMsg::Loaded(id, file.to_path_buf(), Ok(audio));
        let _ = app.update(Message::Wavetables(loaded));
        let state = |app: &App| {
            let track = app.state.find_track(id).unwrap();
            let choice = track.instrument_params[param::TABLE] as usize;
            (choice, track.sample_source.is_some())
        };
        assert_eq!(state(&app), (IMPORTED_TABLE, true));
        assert!(app.wavetable_library.is_none());
        let saved = serde_json::to_string(&app.project_for_save()).unwrap();
        assert!(saved.contains("saw.wav"), "{saved}");

        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(state(&app), (0, false));
    }

    #[test]
    fn an_import_keeps_both_files_of_a_name_and_refuses_what_is_no_table() {
        let root = std::env::temp_dir().join(format!("foniq-wt-{}", std::process::id()));
        let library = root.join("library");
        std::fs::create_dir_all(&root).unwrap();
        let saw: Vec<i16> = (0..2_048).map(|n| (n * 16 - 16_384) as i16).collect();
        let good = root.join("saw.wav");
        wav(&good, &saw);
        import(&good, &library).unwrap();
        import(&good, &library).unwrap();
        let silent = root.join("silent.wav");
        wav(&silent, &[0; 2_048]);
        assert!(import(&silent, &library).is_err());
        std::fs::write(root.join("text.wav"), b"not audio").unwrap();
        assert!(import(&root.join("text.wav"), &library).is_err());

        let names: Vec<String> = scan(&library).into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["saw", "saw 2"]);
        assert!(scan(&root.join("nowhere")).is_empty());
        chooses(&library.join("saw.wav"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
