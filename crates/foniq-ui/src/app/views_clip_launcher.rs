//! Clip Project creation and grid authoring use the shared FONIQ shell.

use crate::domains::browser::BrowserMsg;
use foniq_core::follow_action::{FollowAction, FollowKind, FollowTime};
use iced::widget::{
    button, canvas, center, column, container, horizontal_space, mouse_area, pick_list, row, stack,
    text, text_input, Space,
};
use iced::{Element, Length};

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::perform::{ClipMsg, PadPosition, PerformMode, PerformMsg};
use crate::icons;
use crate::message::Message;
use crate::state::LauncherColumn;
use crate::theme as th;
use crate::typography::{PERFORM_DISPLAY, PERFORM_LABEL, PERFORM_TECH};
use crate::widgets::control_style;

use super::App;

/// The fewest Clip slot rows the launcher lays out; they scroll where the
/// window is shorter.
pub(super) const LAUNCHER_ROWS: u32 = 12;
/// The empty rows kept under the last one in use.
const SPARE_ROWS: u32 = 8;
/// The most rows laid out at once; the arrows reach the rows beyond.
const MOST_ROWS: u32 = 128;

/// The narrowest launcher whose toolbar holds the launch options.
const LAUNCH_OPTIONS_INLINE_WIDTH: f32 = 1500.0;

/// The chance of follow action A, shown as A against B.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Chance(u8);

impl std::fmt::Display for Chance {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}:{}", self.0, 100u8.saturating_sub(self.0))
    }
}

/// A selected Clip's launch option: its Track's, shown with the value it
/// resolves to, or its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipLaunchChoice<T> {
    Track(T),
    Own(T),
}

impl<T: std::fmt::Display> std::fmt::Display for ClipLaunchChoice<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Track(value) => write!(formatter, "Track ({value})"),
            Self::Own(value) => write!(formatter, "{value}"),
        }
    }
}

fn clip_launch_picker<'a, T>(
    track: T,
    own: Option<T>,
    all: impl IntoIterator<Item = T>,
    on_select: impl Fn(Option<T>) -> Message + 'a,
) -> Element<'a, Message>
where
    T: Copy + PartialEq + std::fmt::Display + 'static,
{
    let track = ClipLaunchChoice::Track(track);
    let mut choices = vec![track];
    choices.extend(all.into_iter().map(ClipLaunchChoice::Own));
    let selected = own.map_or(track, ClipLaunchChoice::Own);
    pick_list(choices, Some(selected), move |choice| {
        on_select(match choice {
            ClipLaunchChoice::Track(_) => None,
            ClipLaunchChoice::Own(value) => Some(value),
        })
    })
    .text_size(10)
    .padding([3, 6])
    .style(control_style::list(th::accent()))
    .into()
}

fn track_launch_picker<'a, T, L>(
    all: L,
    selected: T,
    on_select: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message>
where
    T: Clone + PartialEq + std::fmt::Display + 'static,
    L: std::borrow::Borrow<[T]> + 'a,
{
    pick_list(all, Some(selected), on_select)
        .text_size(9)
        .padding([1, 4])
        .style(control_style::list(th::accent()))
        .into()
}

pub(super) const MIN_CLIP_DOCK_WIDTH: f32 = 900.0;
pub(super) const LAUNCHER_NAME_INPUT_ID: &str = "launcher-name";

impl App {
    pub(super) fn view_clip_perform(&self) -> Element<'_, Message> {
        let width = self.browser_workspace_width();
        let content = if self.state.perform.mode == PerformMode::Sections {
            self.view_clip_grid(width)
        } else {
            let dock_width = width.max(MIN_CLIP_DOCK_WIDTH);
            let pad_width = super::views_perform::effective_perform_surface_width(
                self.state.view.perform_surface_width,
                dock_width,
            );
            let pad_width = self.clip_pad_surface_width(pad_width);
            let grid_width = dock_width - pad_width - crate::shell_layout::PANE_GAP;
            crate::widgets::quiet_scroll::horizontal(
                row![
                    self.view_pad_surface(pad_width),
                    self.view_perform_surface_splitter(),
                    container(self.view_clip_grid(grid_width)).width(grid_width),
                ]
                .width(dock_width)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };
        self.perform_cards(self.clip_record_group(), content)
    }

    fn clip_record_group(&self) -> super::views_perform_header::RecordGroup<'_> {
        use crate::domains::perform::clip_record::{ClipRecordMsg, RecordLength};
        use crate::domains::perform::loop_record::{
            LoopRecordCountIn, LoopRecordMode, LoopRecordQuantization,
        };
        let record = &self.state.perform.clip_record;
        let msg = |value| Message::Perform(PerformMsg::ClipRecord(value));
        let status = record
            .session
            .as_ref()
            .map(|session| {
                let phase = if session.stop.is_some() {
                    "FINISHING"
                } else if session.start.is_some() {
                    "RECORDING"
                } else {
                    "COUNT-IN / ARMED"
                };
                format!(
                    "{phase} · {}",
                    self.state
                        .find_track(session.working.track_id)
                        .map_or("Track", |track| track.name.as_str())
                )
            })
            .unwrap_or_else(|| "Record inside a cell".into());
        let controls: Vec<Element<'_, Message>> = vec![
            text("NEW CLIP")
                .font(PERFORM_TECH)
                .size(9)
                .color(th::text_dim())
                .into(),
            pick_list(RecordLength::ALL, Some(record.length), move |v| {
                msg(ClipRecordMsg::SetLength(v))
            })
            .text_size(9)
            .padding(super::views_perform_record::RECORD_CONTROL_PADDING)
            .style(control_style::list(th::accent()))
            .into(),
            pick_list(
                LoopRecordCountIn::ALL,
                Some(record.notes.count_in),
                move |v| msg(ClipRecordMsg::SetCountIn(v)),
            )
            .text_size(9)
            .padding(super::views_perform_record::RECORD_CONTROL_PADDING)
            .style(control_style::list(th::accent()))
            .into(),
            text("MIDI")
                .font(PERFORM_TECH)
                .size(9)
                .color(th::text_dim())
                .into(),
            pick_list(LoopRecordMode::ALL, Some(record.notes.mode), move |v| {
                msg(ClipRecordMsg::SetMode(v))
            })
            .text_size(9)
            .padding(super::views_perform_record::RECORD_CONTROL_PADDING)
            .style(control_style::list(th::accent()))
            .into(),
            pick_list(
                LoopRecordQuantization::ALL,
                Some(record.notes.quantization),
                move |v| msg(ClipRecordMsg::SetQuantization(v)),
            )
            .text_size(9)
            .padding(super::views_perform_record::RECORD_CONTROL_PADDING)
            .style(control_style::list(th::accent()))
            .into(),
        ];
        super::views_perform_header::RecordGroup {
            status: text(status)
                .shaping(crate::typography::USER_TEXT_SHAPING)
                .font(PERFORM_TECH)
                .size(9)
                .wrapping(iced::widget::text::Wrapping::None)
                .color(if record.is_active() {
                    th::danger()
                } else {
                    th::text_dim()
                })
                .into(),
            controls,
        }
    }

    fn view_selected_clip_launch_options(&self) -> Element<'_, Message> {
        let clips = &self.state.perform.clips;
        let Some(clip) = self
            .state
            .perform
            .clip_editor
            .selected
            .and_then(|id| clips.by_id(id))
        else {
            return iced::widget::Space::new(0, 0).into();
        };
        let clip_id = clip.id;
        let follow = clip.launch.follow.unwrap_or_default();
        // A follow action doing nothing is not saved.
        let set_follow = move |follow: FollowAction| {
            Message::Perform(PerformMsg::Clips(ClipMsg::SetFollowAction {
                clip_id,
                follow: (follow != FollowAction::default()).then_some(follow),
            }))
        };
        let follow_controls = row![
            text("FOLLOW")
                .font(PERFORM_TECH)
                .size(9)
                .color(th::text_dim()),
            track_launch_picker(FollowKind::ALL, follow.a, move |a| set_follow(
                FollowAction { a, ..follow }
            )),
            track_launch_picker(
                [100u8, 90, 75, 50, 25, 10, 0].map(Chance),
                Chance(follow.chance_a),
                move |chance: Chance| set_follow(FollowAction {
                    chance_a: chance.0,
                    ..follow
                })
            ),
            track_launch_picker(FollowKind::ALL, follow.b, move |b| set_follow(
                FollowAction { b, ..follow }
            )),
            track_launch_picker(FollowTime::ALL, follow.time, move |time| set_follow(
                FollowAction { time, ..follow }
            )),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        row![
            container(
                text(clip.name())
                    .shaping(crate::typography::USER_TEXT_SHAPING)
                    .size(10)
                    .color(th::text())
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .max_width(140)
            .clip(true),
            text("LAUNCH")
                .font(PERFORM_TECH)
                .size(9)
                .color(th::text_dim()),
            clip_launch_picker(
                clips.launch_mode(clip.track_id),
                clip.launch.mode,
                foniq_core::perform::ClipLaunchMode::ALL,
                move |mode| {
                    Message::Perform(PerformMsg::Clips(ClipMsg::SetClipLaunchMode {
                        clip_id,
                        mode,
                    }))
                },
            ),
            clip_launch_picker(
                clips.launch_quantization(clip.track_id),
                clip.launch.quantization,
                foniq_core::perform::MusicalBoundary::ALL,
                move |quantization| {
                    Message::Perform(PerformMsg::Clips(ClipMsg::SetClipLaunchQuantization {
                        clip_id,
                        quantization,
                    }))
                },
            ),
            follow_controls,
        ]
        .spacing(6)
        .padding([0, 10])
        .align_y(iced::Alignment::Center)
        .into()
    }

    /// The launch defaults of the selected track, which its Clips follow
    /// unless they set their own.
    fn view_track_launch_options(&self) -> Option<Element<'_, Message>> {
        let selected = self.state.arrangement.selected_track?;
        let track = self
            .state
            .project_tracks
            .tracks
            .iter()
            .find(|track| track.id == selected)?;
        let track_id = track.id;
        let clips = &self.state.perform.clips;
        let mode = track_launch_picker(
            foniq_core::perform::ClipLaunchMode::ALL,
            clips.launch_mode(track_id),
            move |mode| {
                Message::Perform(PerformMsg::Clips(ClipMsg::SetLaunchMode { track_id, mode }))
            },
        );
        let quantization = track_launch_picker(
            foniq_core::perform::MusicalBoundary::ALL,
            clips.launch_quantization(track_id),
            move |quantization| {
                Message::Perform(PerformMsg::Clips(ClipMsg::SetLaunchQuantization {
                    track_id,
                    quantization,
                }))
            },
        );
        Some(
            row![
                text("TRACK")
                    .font(PERFORM_TECH)
                    .size(9)
                    .color(th::text_dim()),
                container(
                    text(&track.name)
                        .shaping(crate::typography::USER_TEXT_SHAPING)
                        .size(10)
                        .color(th::text())
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .max_width(100)
                .clip(true),
                mode,
                quantization,
            ]
            .spacing(6)
            .padding([0, 10])
            .align_y(iced::Alignment::Center)
            .into(),
        )
    }

    /// The rows shown from the first one chosen: those in use and a few
    /// more to fill.
    pub(super) fn launcher_rows(&self) -> u32 {
        let first = self.state.perform.clip_editor.first_row;
        self.state
            .perform
            .clips
            .last_used_row()
            .map_or(0, |last| {
                last.saturating_add(1 + SPARE_ROWS).saturating_sub(first)
            })
            .clamp(LAUNCHER_ROWS, MOST_ROWS)
    }

    /// The height the mixer under the launcher takes, if the window has room
    /// for one.
    pub(super) fn session_mixer_height(&self, returns: usize) -> Option<f32> {
        super::views_session::mixer_height(
            self.state.view.window_height,
            self.effective_detail_height(),
            returns,
            self.state.view.session_mixer_height,
        )
    }

    fn view_clip_grid(&self, width: f32) -> Element<'_, Message> {
        let keyboard_active = self.state.perform.mode == PerformMode::Sections;
        let compact = self.state.view.window_height < 800.0;
        let mut workspace = column![];
        let move_window = |label: &'static str, tracks, rows| {
            button(text(label).font(PERFORM_TECH).size(12))
                .on_press(Message::Perform(PerformMsg::Clips(ClipMsg::MoveWindow {
                    tracks,
                    rows,
                })))
                .padding([6, 10])
                .style(control_style::style(None))
        };
        let heading = row![
            text(if width < 780.0 { "" } else { "CLIPS" })
                .font(PERFORM_LABEL)
                .size(11)
                .color(th::text()),
            self.view_clip_capture_button(),
            text(if width < 780.0 {
                String::new()
            } else {
                format!("{} TRACKS", self.state.project_tracks.tracks.len())
            })
            .font(PERFORM_TECH)
            .size(9)
            .color(th::text_dim()),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        // The launch options sit in the toolbar where they fit, and on a
        // row of their own where they would be crushed.
        let options_inline = width >= LAUNCH_OPTIONS_INLINE_WIDTH;
        let options = || {
            row![self.view_selected_clip_launch_options()]
                .push_maybe(self.view_track_launch_options())
                .align_y(iced::Alignment::Center)
        };
        let heading = if options_inline {
            heading.push(options()).push(horizontal_space())
        } else {
            heading.push(horizontal_space())
        };
        let returns: Vec<_> =
            crate::widgets::mixer_strip::returns(&self.state.project_tracks.buses).collect();
        let mixer_room = self.session_mixer_height(returns.len());
        let mixer_fits = mixer_room.is_some();

        let mixer = mixer_room.filter(|_| !self.state.view.session_mixer_hidden);
        let actions = row![
            button(text("+ Audio").size(11))
                .padding([6, 10])
                .style(control_style::style(None))
                .on_press(Message::Arrangement(ArrangementMsg::AddTrack)),
            button(text("+ MIDI").size(11))
                .padding([6, 10])
                .style(control_style::style(None))
                .on_press(Message::Arrangement(ArrangementMsg::AddMidiTrack)),
            button(text("+ Return").size(11))
                .padding([6, 10])
                .style(control_style::style(None))
                .on_press(Message::add_bus()),
            button(text("Mixer").size(11))
                .padding([6, 10])
                .style(control_style::style(mixer.is_some().then(th::accent)))
                .on_press_maybe(mixer_fits.then_some(Message::View(
                    crate::domains::view::ViewMsg::ToggleSessionMixer,
                ))),
            move_window("←", -4, 0),
            move_window("→", 4, 0),
            move_window("↑", 0, -4),
            move_window("↓", 0, 4),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let toolbar: Element<'_, Message> = if width < 600.0 {
            column![heading, actions].spacing(6).into()
        } else {
            row![heading, actions]
                .spacing(6)
                .align_y(iced::Alignment::Center)
                .into()
        };
        workspace = workspace.push(container(toolbar).padding([if compact { 4 } else { 10 }, 12]));
        if !options_inline {
            workspace = workspace.push(container(options()).padding(iced::Padding {
                bottom: 4.0,
                left: 2.0,
                ..iced::Padding::ZERO
            }));
        }
        // A drag gets a column beside the last track to drop a new one in.
        let new_track_column = self.state.browser.drag_source.is_some();
        if self.state.project_tracks.tracks.is_empty() && !new_track_column {
            workspace = workspace.push(
                center(
                    column![
                        text("Start with a part")
                            .font(PERFORM_DISPLAY)
                            .size(22)
                            .color(th::text()),
                        text(
                            "Add an Audio or MIDI track. Each column holds its clip alternatives."
                        )
                        .size(12)
                        .color(th::text_dim()),
                    ]
                    .spacing(10),
                )
                .height(Length::Fill),
            );
        } else {
            use super::views_session::{LANE_WIDTH, RETURN_WIDTH, SCENE_WIDTH, STOP_ROW_HEIGHT};
            use crate::widgets::clip_slot::{SLOT_HEIGHT, TRACK_TITLE_HEIGHT};
            let first_track = self.state.perform.clip_editor.first_track;
            let first_row = self.state.perform.clip_editor.first_row;
            // Returns keep their columns as long as two tracks stay beside them.
            let shown_returns = returns.len().min(
                ((width - SCENE_WIDTH - 2.0 * LANE_WIDTH - 24.0) / RETURN_WIDTH)
                    .floor()
                    .max(0.0) as usize,
            );
            let returns_width = shown_returns as f32 * RETURN_WIDTH;
            let visible_tracks = ((width - SCENE_WIDTH - returns_width - 24.0) / LANE_WIDTH)
                .floor()
                .max(1.0) as usize;
            let mut columns = self.state.project_tracks.launcher_columns(first_track);
            // The column sits beside the last one, so it shows only while
            // that one is in view.
            let new_track_column = new_track_column && columns.len() <= visible_tracks;
            columns.truncate(visible_tracks);
            let mut titles = row![];
            let mut lanes = row![];
            let mut stops = row![];
            let mut desks = row![];
            // The keys count the tracks, not the groups among them.
            let mut column_index = 0;
            for column in columns {
                let track = match column {
                    LauncherColumn::Track(id) => {
                        let tracks = &self.state.project_tracks.tracks;
                        let Some(index) = tracks.iter().position(|track| track.id == id) else {
                            continue;
                        };
                        (index, &tracks[index])
                    }
                    LauncherColumn::Group(id) => {
                        let buses = &self.state.project_tracks.buses;
                        let Some(group) = buses.iter().find(|bus| bus.id == id) else {
                            continue;
                        };
                        titles = titles.push(self.view_group_title(group));
                        let mut lane = column![].width(LANE_WIDTH);
                        for offset in 0..self.launcher_rows() {
                            lane = lane.push(self.view_group_cell(group, first_row + offset));
                        }
                        lanes = lanes.push(lane);
                        stops =
                            stops.push(container(self.view_group_stop(group)).width(LANE_WIDTH));
                        if let Some(height) = mixer {
                            desks = desks.push(
                                container(self.view_group_mixer(group, height)).width(LANE_WIDTH),
                            );
                        }
                        continue;
                    }
                };
                let (number, track) = (track.0 + 1, track.1);
                let track_color = th::track_color(track.color_index);
                let track_name: Element<'_, Message> =
                    if self.state.view.editing_track_name == Some(track.id) {
                        self.view_launcher_name_input()
                    } else {
                        canvas(crate::widgets::clip_slot::LauncherTrackName {
                            track_id: track.id,
                            name: &track.name,
                            color: track_color,
                            selected: self.state.arrangement.selected_track == Some(track.id),
                        })
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                    };
                titles = titles.push(
                    container(track_name)
                        .width(LANE_WIDTH)
                        .height(TRACK_TITLE_HEIGHT),
                );
                let mut lane = column![].width(LANE_WIDTH);
                for offset in 0..self.launcher_rows() {
                    let slot_row = first_row + offset;
                    lane = lane.push(self.view_launcher_cell(
                        track,
                        slot_row,
                        // The keys play the first four rows and columns.
                        (keyboard_active && column_index < 4 && offset < 4).then_some(
                            PadPosition {
                                row: offset as u8,
                                column: column_index as u8,
                            },
                        ),
                    ));
                }
                lanes = lanes.push(lane);
                stops = stops.push(container(self.view_track_stop(track)).width(LANE_WIDTH));
                if let Some(height) = mixer {
                    desks = desks.push(
                        container(self.view_track_mixer(track, number, height)).width(LANE_WIDTH),
                    );
                }
                column_index += 1;
            }
            let mut return_titles = row![];
            let mut return_desks = row![];
            for (index, bus) in returns.iter().copied().take(shown_returns).enumerate() {
                let name: Element<'_, Message> =
                    if self.state.view.editing_track_name == Some(bus.id) {
                        self.view_launcher_name_input()
                    } else {
                        canvas(crate::widgets::clip_slot::LauncherTrackName {
                            track_id: bus.id,
                            name: &bus.name,
                            color: th::track_color(bus.color_index),
                            selected: self.state.arrangement.selected_track == Some(bus.id),
                        })
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                    };
                return_titles = return_titles.push(
                    container(name)
                        .width(RETURN_WIDTH)
                        .height(TRACK_TITLE_HEIGHT),
                );
                if let Some(height) = mixer {
                    return_desks = return_desks.push(
                        container(self.view_return_mixer(bus, index, height)).width(RETURN_WIDTH),
                    );
                }
            }
            if new_track_column {
                titles = titles.push(self.view_new_track_title(LANE_WIDTH));
                lanes = lanes.push(self.view_new_track_column(first_row, SLOT_HEIGHT, LANE_WIDTH));
            }
            let mut scenes = column![].width(SCENE_WIDTH);
            for offset in 0..self.launcher_rows() {
                scenes = scenes.push(self.view_scene_slot(first_row + offset));
            }
            let scene_title = container(
                text("SCENES")
                    .font(PERFORM_LABEL)
                    .size(10)
                    .color(th::text_dim()),
            )
            .center_x(SCENE_WIDTH)
            .center_y(TRACK_TITLE_HEIGHT);
            let below: Element<'_, Message> = if new_track_column {
                super::views_clip_launcher_new_track::below_new_track_column(
                    first_row + self.launcher_rows() - 1,
                )
            } else {
                Space::new(Length::Fill, Length::Fill).into()
            };
            // The scenes stay at the right, past any room the tracks leave.
            let slots = row![
                container(lanes).width(Length::Fill),
                Space::with_width(returns_width),
                scenes,
            ];
            workspace = workspace.push(
                column![
                    row![
                        container(titles).width(Length::Fill),
                        return_titles,
                        scene_title
                    ],
                    crate::widgets::quiet_scroll::vertical_above(
                        container(slots).width(Length::Fill),
                        below,
                    ),
                    row![
                        container(stops).width(Length::Fill),
                        Space::with_width(returns_width),
                        container(self.view_stop_all())
                            .width(SCENE_WIDTH)
                            .height(STOP_ROW_HEIGHT),
                    ],
                ]
                .push_maybe(mixer.map(|_| {
                    super::views_shell::vertical_pane_splitter(
                        self.state.view.session_mixer_resize.is_some(),
                        Message::View(crate::domains::view::ViewMsg::BeginSessionMixerResize {
                            height: mixer.unwrap_or_default(),
                        }),
                    )
                }))
                .push_maybe(mixer.map(|height| {
                    row![
                        container(desks).width(Length::Fill),
                        return_desks,
                        container(self.view_master_mixer(height)).width(SCENE_WIDTH),
                    ]
                }))
                .padding([0, 12])
                .height(Length::Fill),
            );
        }
        crate::widgets::shell_card::shell_card(workspace).into()
    }
}

impl App {
    /// The slot of `track` in `slot_row`, with its key and drop target.
    fn view_launcher_cell<'a>(
        &'a self,
        track: &'a crate::state::ProjectTrack,
        slot_row: u32,
        pad: Option<PadPosition>,
    ) -> Element<'a, Message> {
        let recording = self
            .state
            .perform
            .clip_record
            .session
            .as_ref()
            .is_some_and(|session| {
                session.working.track_id == track.id && session.working.row == slot_row
            });
        let slot = self.state.perform.clips.at(track.id, slot_row);
        let selected = self.state.perform.clip_editor.slot == Some((track.id, slot_row));
        let key = pad.map_or("", |pad| {
            self.state.perform.input_mapping.key_for(pad).label()
        });
        let empty_action = if track.kind.is_midi() {
            Message::Perform(PerformMsg::Clips(ClipMsg::CreateMidi {
                track_id: track.id,
                row: slot_row,
            }))
        } else {
            Message::ImportLauncherClip {
                track_id: track.id,
                row: slot_row,
            }
        };
        let message = Message::Perform(PerformMsg::Clips(ClipMsg::SelectSlot {
            track_id: track.id,
            row: slot_row,
        }));
        let slot_cell = button(
            canvas(crate::widgets::clip_slot::ClipSlot {
                clip: slot,
                cell: (track.id, slot_row),
                drag_source: self.state.perform.clip_editor.dragging,
                empty_action,
                color: th::track_color(track.color_index),
                key,
                selected,
                recording,
                audio_recording: self
                    .state
                    .perform
                    .clip_record
                    .session
                    .as_ref()
                    .filter(|session| session.audio && recording)
                    .and_then(|session| {
                        Some(crate::widgets::clip_slot::ClipRecordingWaveform {
                            preview: self.state.audio_recording.preview_for_track(track.id)?,
                            offset: session
                                .output_start?
                                .saturating_sub(self.input_bridge.record_start_position()?),
                            loop_length: session.length_samples,
                        })
                    }),
                progress: slot.and_then(|clip| {
                    self.state.perform.clip_editor.progress(
                        clip.id,
                        self.state.perform.performance_position_samples,
                        self.state.transport.samples_per_beat(),
                    )
                }),
                playing: slot.is_some_and(|clip| {
                    self.state
                        .perform
                        .clip_editor
                        .playing
                        .get(&track.id)
                        .is_some_and(|active| active.id == clip.id)
                }),
                triggered: slot.is_some_and(|clip| self.state.perform.clip_is_triggered(clip)),
                looping: slot.is_some_and(|clip| {
                    clip.length_and_loop(self.state.transport.samples_per_beat())
                        .1
                }),
                queued: slot.is_some_and(|clip| {
                    self.state.perform.clip_editor.queued.get(&track.id) == Some(&Some(clip.id))
                }),
            })
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .on_press(message)
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style {
            background: None,
            border: iced::Border::default(),
            ..Default::default()
        });
        let slot_cell = crate::widgets::help::help(slot_cell, super::area_help::CLIP_SLOT);
        let cell: Element<'a, Message> =
            if slot.is_none() && self.state.browser.drag_lands_on(track.kind) {
                let target = crate::state::BrowserDropTarget::ClipSlot {
                    track_id: track.id,
                    row: slot_row,
                };
                super::desktop_pointer::drop_target(
                    mouse_area(slot_cell)
                        .on_enter(Message::Browser(BrowserMsg::DragHoverClipSlot {
                            track_id: track.id,
                            row: slot_row,
                        }))
                        .on_exit(Message::Browser(BrowserMsg::LeaveDragTarget(target)))
                        .on_release(Message::ImportLauncherClip {
                            track_id: track.id,
                            row: slot_row,
                        }),
                    crate::domains::desktop_pointer::PointerTarget::ClipSlot {
                        track_id: track.id,
                        row: slot_row,
                    },
                )
            } else {
                slot_cell
            };
        let renaming =
            slot.is_some_and(|clip| self.state.view.editing_clip_name == Some((track.id, clip.id)));
        let cell: Element<'a, Message> = if renaming {
            stack![cell, self.view_launcher_name_input()].into()
        } else {
            cell
        };
        container(cell)
            .height(crate::widgets::clip_slot::SLOT_HEIGHT)
            .into()
    }

    pub(super) fn view_launcher_name_input(&self) -> Element<'_, Message> {
        crate::widgets::on_blur::on_blur(
            text_input("Name", &self.state.view.edit_name_text)
                .id(LAUNCHER_NAME_INPUT_ID)
                .on_input(|name| Message::View(crate::domains::view::ViewMsg::EditNameText(name)))
                .on_submit(Message::View(crate::domains::view::ViewMsg::FinishEditing))
                .size(12)
                .padding([2, 4])
                .width(Length::Fill),
            true,
            Message::View(crate::domains::view::ViewMsg::FinishEditing),
        )
        .into()
    }

    fn view_clip_capture_button(&self) -> Element<'_, Message> {
        let active = self.state.perform.capture.is_active();
        button(
            row![
                row![
                    icons::icon(icons::CIRCLE).size(10),
                    text(if active { "CAPTURING" } else { "CAPTURE" })
                        .font(PERFORM_LABEL)
                        .size(10),
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
                text("F5").font(PERFORM_TECH).size(9),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center),
        )
        .padding([6, 10])
        .style(control_style::style(active.then(th::accent)))
        .on_press(Message::Perform(PerformMsg::Capture(
            crate::domains::perform::CaptureMsg::Toggle,
        )))
        .into()
    }
}
