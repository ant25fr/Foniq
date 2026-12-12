//! What frames the launcher's grid, as in a session view: the scene column at
//! its right, the stop button under each track, and the mixers of the tracks,
//! of the returns beside the scenes, and of the master.

use iced::widget::{button, canvas, column, container, mouse_area, row, text, Space};
use iced::{Element, Length};
use iced::{Theme, Vector};

use foniq_core::automation::AutomationTarget;
use foniq_core::midi::TrackKind;

use crate::domains::arrangement::ArrangementMsg;
use crate::domains::perform::{ClipMsg, PerformMsg};
use crate::domains::view::ViewMsg;
use crate::icons;
use crate::message::Message;
use crate::state::{ContextMenuTarget, ProjectTrack};
use crate::theme as th;
use crate::typography::{PERFORM_LABEL, PERFORM_TECH};
use crate::widgets::clip_slot::{LauncherTrackName, SLOT_HEIGHT, TILE_GAP, TRACK_TITLE_HEIGHT};
use crate::widgets::control_style;
use crate::widgets::effect_knob::EffectKnobWidget;
use crate::widgets::fader::{FaderWidget, HorizontalFaderWidget};
use crate::widgets::help::help;
use crate::widgets::hint::with_hint;
use crate::widgets::knob::KnobWidget;
use crate::widgets::{console, mixer_strip};

use super::App;

/// The width of a track's column.
pub(super) const LANE_WIDTH: f32 = 112.0;
/// The width of the scene column, which holds the master.
pub(super) const SCENE_WIDTH: f32 = 124.0;
/// The height of the row of stop buttons.
pub(super) const STOP_ROW_HEIGHT: f32 = 24.0;
/// The width of a return's column.
pub(super) const RETURN_WIDTH: f32 = 88.0;
/// A mixer's height until its top edge is dragged.
pub(crate) const MIXER_HEIGHT: f32 = 150.0;
/// The least height of a mixer without sends: its fader stays usable.
const MIXER_MIN_HEIGHT: f32 = 116.0;
/// The mixer a small window keeps: a volume bar and the channel buttons.
pub(super) const COMPACT_HEIGHT: f32 = 52.0;
const SENDS_PER_ROW: usize = 3;
/// The rows of sends in view; further returns scroll.
const SEND_ROWS_SHOWN: usize = 2;
const SEND_ROW_HEIGHT: f32 = 34.0;
const SEND_KNOB: f32 = 20.0;

/// The width of a scene's launch button.
const LAUNCH_WIDTH: f32 = 22.0;
const PAN_SIZE: f32 = 24.0;
/// The width of a group's fold switch.
const FOLD_WIDTH: f32 = 18.0;
const FADER_WIDTH: f32 = 30.0;
const METER_WIDTH: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 18.0;
const BUTTON_WIDTH: f32 = 28.0;
/// What the window holds besides the launcher's slots, stop row and mixer:
/// the bars, the Perform header, the card's toolbar, titles and splitter.
const CHROME_HEIGHT: f32 = 300.0;
/// The slots a mixer leaves in view, and the fewest one dragged taller, or a
/// compact one, may leave.
const SLOTS_KEPT: f32 = 6.0;
const SLOTS_LEAST: f32 = 3.0;

/// The rows of send knobs in view for `returns` returns.
fn send_rows(returns: usize) -> usize {
    returns.div_ceil(SENDS_PER_ROW).min(SEND_ROWS_SHOWN)
}

/// The height the mixer takes in a launcher in `window_height`, above a detail
/// panel `detail_height` tall, with sends to `returns` returns. `dragged` is
/// the height its edge was dragged to, if it was. A whole mixer keeps six
/// slots in view, or three once dragged; a window without that room gets the
/// compact one, and one without room for that none.
pub(super) fn mixer_height(
    window_height: f32,
    detail_height: f32,
    returns: usize,
    dragged: Option<f32>,
) -> Option<f32> {
    let beside = |slots: f32| {
        window_height - detail_height - CHROME_HEIGHT - STOP_ROW_HEIGHT - slots * SLOT_HEIGHT
    };
    let least = MIXER_MIN_HEIGHT + send_rows(returns) as f32 * SEND_ROW_HEIGHT;
    let room = beside(if dragged.is_some() {
        SLOTS_LEAST
    } else {
        SLOTS_KEPT
    });
    if room >= least {
        Some(dragged.unwrap_or(MIXER_HEIGHT).clamp(least, room))
    } else {
        (beside(SLOTS_LEAST) >= COMPACT_HEIGHT).then_some(COMPACT_HEIGHT)
    }
}

/// A flat button filling its cell, its content centred.
fn cell_button<'a>(
    content: impl Into<Element<'a, Message>>,
    on_press: Message,
) -> Element<'a, Message> {
    button(
        container(content)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .on_press(on_press)
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(0)
    .style(control_style::style(None))
    .into()
}

/// `content` in a column's cell `height` tall, spaced as the slots are.
fn framed<'a>(content: impl Into<Element<'a, Message>>, height: f32) -> Element<'a, Message> {
    container(content)
        .width(Length::Fill)
        .height(height)
        .padding(TILE_GAP / 2.0)
        .into()
}

/// The ground a column's mixer sits on, `height` tall.
fn desk<'a>(content: impl Into<Element<'a, Message>>, height: f32) -> Element<'a, Message> {
    framed(
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .style(|_: &Theme| container::Style {
                background: Some(th::bg_elevated().into()),
                shadow: iced::Shadow {
                    color: iced::Color::TRANSPARENT,
                    offset: Vector::ZERO,
                    blur_radius: 0.0,
                },
                ..Default::default()
            }),
        height,
    )
}

/// The letter a return goes by: A for the first.
fn return_letter(index: usize) -> String {
    char::from(b'A' + (index % 26) as u8).to_string()
}

fn small<'a>(value: String) -> Element<'a, Message> {
    text(value)
        .font(PERFORM_TECH)
        .size(9)
        .color(th::text_dim())
        .into()
}

/// A mixer button, lit in `lit` while it is on.
fn chip<'a>(
    content: impl Into<Element<'a, Message>>,
    lit: Option<iced::Color>,
    on_press: Message,
) -> Element<'a, Message> {
    button(
        container(content)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .on_press(on_press)
    .width(BUTTON_WIDTH)
    .height(BUTTON_HEIGHT)
    .padding(0)
    .style(control_style::style(lit))
    .into()
}

impl App {
    /// A scene's button: it launches every Clip of `row`.
    pub(super) fn view_scene_slot(&self, row_index: u32) -> Element<'_, Message> {
        let launch = Message::Perform(PerformMsg::Clips(ClipMsg::LaunchRow(row_index)));
        let scene = self.state.perform.clips.scene(row_index);
        let number = format!("{}", row_index + 1);
        let name = scene
            .map(|scene| scene.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| number.clone());
        let fill = scene
            .and_then(|scene| scene.color_index)
            .map(th::clip_color);
        let ink = if fill.is_some() {
            th::cap_ink()
        } else {
            th::text()
        };
        let label: Element<'_, Message> = if self.state.view.editing_scene == Some(row_index) {
            self.view_launcher_name_input()
        } else {
            let mut label = row![container(
                text(name)
                    .shaping(crate::typography::USER_TEXT_SHAPING)
                    .size(10)
                    .color(ink)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(Length::Fill)
            .clip(true)]
            .spacing(4)
            .align_y(iced::Alignment::Center);
            if let Some(signature) = scene.and_then(|scene| scene.signature) {
                label = label.push(
                    text(signature.to_string())
                        .font(PERFORM_TECH)
                        .size(9)
                        .color(ink),
                );
            }
            if let Some(tempo) = scene.and_then(|scene| scene.tempo) {
                label = label.push(
                    text(format!("{tempo:.0}"))
                        .font(PERFORM_TECH)
                        .size(9)
                        .color(ink),
                );
            }
            let name = scene.map(|scene| scene.name.clone()).unwrap_or_default();
            let area = mouse_area(
                container(label)
                    .padding([0, 5])
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_y(Length::Fill)
                    .style(move |_: &Theme| container::Style {
                        background: Some(fill.unwrap_or_else(th::field).into()),
                        ..Default::default()
                    }),
            )
            .on_press(Message::View(ViewMsg::SceneNamePressed {
                row: row_index,
                name,
            }))
            .on_right_press(Message::View(ViewMsg::ShowContextMenu {
                x: crate::domains::view::AT_POINTER,
                y: crate::domains::view::AT_POINTER,
                target: ContextMenuTarget::LauncherScene { row: row_index },
            }));
            // A scene dragged from another row lands here.
            match self.state.view.dragged_scene {
                Some(from) if from != row_index => {
                    area.on_release(Message::Perform(PerformMsg::Clips(ClipMsg::MoveScene {
                        from,
                        to: row_index,
                    })))
                }
                _ => area,
            }
            .into()
        };
        let play = container(with_hint(
            cell_button(icons::icon(icons::PLAY).size(9).color(th::text()), launch),
            "Launch the scene · Alt + a key of its row",
        ))
        .width(LAUNCH_WIDTH);
        framed(
            help(
                row![play, label].spacing(1),
                "Scene · the triangle launches the row · drag the name to move it, double-click to rename (\"174 BPM\", \"7/8\"), right-click for more",
            ),
            SLOT_HEIGHT,
        )
    }

    /// The button under the scenes that stops every Clip.
    pub(super) fn view_stop_all(&self) -> Element<'_, Message> {
        let content = row![
            icons::icon(icons::STOP).size(9).color(th::text()),
            text("Stop all")
                .font(PERFORM_LABEL)
                .size(10)
                .color(th::text()),
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center);
        framed(
            with_hint(
                cell_button(
                    content,
                    Message::Perform(PerformMsg::Clips(ClipMsg::StopAll)),
                ),
                "Stop every clip",
            ),
            STOP_ROW_HEIGHT,
        )
    }

    /// The button under a track's slots that stops its Clip.
    pub(super) fn view_track_stop(&self, track: &ProjectTrack) -> Element<'_, Message> {
        let playing = self
            .state
            .perform
            .clip_editor
            .playing
            .contains_key(&track.id);
        let mark = icons::icon(icons::STOP).size(9).color(if playing {
            th::text()
        } else {
            th::text_muted()
        });
        framed(
            with_hint(
                cell_button(
                    mark,
                    Message::Perform(PerformMsg::Clips(ClipMsg::StopTrack(track.id))),
                ),
                "Stop this track's clip",
            ),
            STOP_ROW_HEIGHT,
        )
    }

    /// The channel's sends, a knob for each return it may reach, with the
    /// switch taking it before or after the fader.
    fn view_session_sends<'a>(&'a self, channel: &'a ProjectTrack) -> Element<'a, Message> {
        let buses = &self.state.project_tracks.buses;
        let lanes = self
            .state
            .arrange_content(channel.id)
            .map(|content| content.automation.as_slice())
            .unwrap_or(&[]);
        let beat = self.state.transport.position_beats();
        let returns: Vec<_> = mixer_strip::returns(buses).enumerate().collect();
        let shown = send_rows(returns.len());
        let mut rows = column![]
            .width(Length::Fill)
            .align_x(iced::Alignment::Center);
        for chunk in returns.chunks(SENDS_PER_ROW) {
            let mut knobs = row![].spacing(4).height(SEND_ROW_HEIGHT);
            for &(index, bus) in chunk {
                // Its own return, and those that would loop back, stay empty.
                if crate::state::send_would_loop(buses, channel.id, bus.id) || bus.id == channel.id
                {
                    knobs = knobs.push(Space::with_width(SEND_KNOB));
                    continue;
                }
                let target = AutomationTarget::Send { bus_id: bus.id };
                // A send taken back from its lane shows its own setting.
                let heard: &[_] = if self.state.automation_ui.is_overridden(channel.id, target) {
                    &[]
                } else {
                    lanes
                };
                let amount = mixer_strip::effective_send_amount(channel, heard, bus.id, beat);
                let colour = th::track_color(bus.color_index);
                let knob = EffectKnobWidget::for_send(channel.id, bus.id, amount, colour);
                let pre = channel.pre_fader_sends.contains(&bus.id);
                let switch = button(
                    container(text(return_letter(index)).font(PERFORM_LABEL).size(8))
                        .center_x(Length::Fill),
                )
                .width(SEND_KNOB)
                .padding(0)
                .style(control_style::style(pre.then_some(colour)))
                .on_press(Message::Arrangement(
                    ArrangementMsg::ToggleSendPreFader {
                        track_id: channel.id,
                        bus_id: bus.id,
                    },
                ));
                knobs = knobs.push(
                    column![
                        help(
                            canvas(knob).width(SEND_KNOB).height(SEND_KNOB),
                            format!("Send to {} · drag", bus.name)
                        ),
                        help(
                            switch,
                            "Lit, the send leaves before the fader (PRE); unlit, after it"
                        ),
                    ]
                    .align_x(iced::Alignment::Center),
                );
            }
            rows = rows.push(knobs);
        }
        let height = shown as f32 * SEND_ROW_HEIGHT;
        if returns.len() > shown * SENDS_PER_ROW {
            crate::widgets::quiet_scroll::vertical(rows)
                .height(height)
                .into()
        } else {
            container(rows).height(height).into()
        }
    }

    /// A track's or a return's sends, pan, fader, meter and channel buttons.
    /// `mark` names it on its activator: a track's number, a return's letter.
    fn view_channel_mixer<'a>(
        &'a self,
        channel: &'a ProjectTrack,
        mark: String,
        height: f32,
    ) -> Element<'a, Message> {
        let id = channel.id;
        let color = th::track_color(channel.color_index);
        let lanes = self
            .state
            .arrange_content(id)
            .map(|content| content.automation.as_slice())
            .unwrap_or(&[]);
        let beat = self.state.transport.position_beats();
        let gain = self.state.automation_ui.heard_gain(channel, lanes, beat);
        let pan = self
            .state
            .automation_ui
            .driven_value(id, AutomationTarget::TrackPan, lanes, beat)
            .unwrap_or(channel.pan);
        let mut buttons = row![
            // The mark is the channel's activator: lit while it sounds.
            help(
                chip(
                    text(mark).font(PERFORM_LABEL).size(9),
                    (!channel.mute).then_some(color),
                    Message::set_track_mute(id),
                ),
                "Activator · lit while the channel sounds, click to mute"
            ),
            help(
                chip(
                    text("S").font(PERFORM_LABEL).size(9),
                    channel.solo.then(th::solo_active),
                    Message::set_track_solo(id),
                ),
                "Solo the channel"
            ),
        ]
        .spacing(3);
        let is_return = self
            .state
            .project_tracks
            .buses
            .iter()
            .any(|bus| bus.id == id);
        let arm = match channel.kind {
            _ if is_return => None,
            TrackKind::Audio => Some((
                self.state.audio_recording.armed_track == Some(id),
                Message::ToggleAudioTrackArm(id),
            )),
            TrackKind::Midi => Some((
                self.state.midi_recording.armed == Some(id),
                Message::ToggleMidiTrackArm(id),
            )),
            _ => None,
        };
        if let Some((armed, toggle)) = arm {
            buttons = buttons.push(help(
                chip(
                    icons::icon(icons::CIRCLE).size(9),
                    armed.then(th::danger),
                    toggle,
                ),
                "Arm the track: its input plays it",
            ));
        }
        if height < MIXER_MIN_HEIGHT {
            let compact = column![
                help(
                    canvas(HorizontalFaderWidget::new(id, gain, color))
                        .width(Length::Fill)
                        .height(16),
                    "Channel volume · drag, double-click for 0 dB"
                ),
                buttons,
            ]
            .spacing(6)
            .padding([4, 6])
            .align_x(iced::Alignment::Center);
            return desk(compact, height);
        }
        let pan_knob = help(
            canvas(KnobWidget::new(id, pan, color))
                .width(PAN_SIZE)
                .height(PAN_SIZE),
            "Pan · drag, double-click to centre",
        );
        // Returns and groups have no Track Delay: only tracks sound later.
        let knobs: Element<'a, Message> = if is_return {
            pan_knob
        } else {
            row![
                pan_knob,
                help(
                    canvas(KnobWidget::delay(id, channel.track_delay_ms, color))
                        .width(PAN_SIZE)
                        .height(PAN_SIZE),
                    "Track delay · drag, double-click for 0 ms · the track sounds later, uncompensated"
                ),
            ]
            .spacing(6)
            .into()
        };
        let strip = column![
            self.view_session_sends(channel),
            knobs,
            self.view_session_fader(id, gain, color),
            small(mixer_strip::format_gain_db(gain)),
            buttons,
        ]
        .spacing(2)
        .padding([3, 0])
        .align_x(iced::Alignment::Center);
        desk(strip, height)
    }

    /// The mixer of the track numbered `number`.
    pub(super) fn view_track_mixer<'a>(
        &'a self,
        track: &'a ProjectTrack,
        number: usize,
        height: f32,
    ) -> Element<'a, Message> {
        self.view_channel_mixer(track, number.to_string(), height)
    }

    /// The mixer of the return at `index` among the returns.
    pub(super) fn view_return_mixer<'a>(
        &'a self,
        bus: &'a ProjectTrack,
        index: usize,
        height: f32,
    ) -> Element<'a, Message> {
        self.view_channel_mixer(bus, return_letter(index), height)
    }

    /// A group's title: its name, and the switch folding its tracks away.
    pub(super) fn view_group_title<'a>(&'a self, group: &'a ProjectTrack) -> Element<'a, Message> {
        let name: Element<'a, Message> = if self.state.view.editing_track_name == Some(group.id) {
            self.view_launcher_name_input()
        } else {
            canvas(LauncherTrackName {
                track_id: group.id,
                name: &group.name,
                color: th::track_color(group.color_index),
                selected: self.state.arrangement.selected_track == Some(group.id),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };
        let fold = with_hint(
            cell_button(
                text(if group.folded { "+" } else { "-" })
                    .font(PERFORM_LABEL)
                    .size(11),
                Message::Arrangement(ArrangementMsg::ToggleGroupFold(group.id)),
            ),
            "Show or hide the group's tracks",
        );
        row![container(fold).width(FOLD_WIDTH), name]
            .width(LANE_WIDTH)
            .height(TRACK_TITLE_HEIGHT)
            .into()
    }

    /// A group's slot: it launches the row for the group's tracks, or stops
    /// them where none holds a Clip there.
    pub(super) fn view_group_cell(
        &self,
        group: &ProjectTrack,
        row_index: u32,
    ) -> Element<'_, Message> {
        let held = self
            .state
            .project_tracks
            .group_members(group.id)
            .any(|id| self.state.perform.clips.at(id, row_index).is_some());
        let colour = th::track_color(group.color_index);
        let message = Message::Perform(PerformMsg::Clips(ClipMsg::LaunchGroup {
            group: group.id,
            row: Some(row_index),
        }));
        let mark = icons::icon(if held { icons::PLAY } else { icons::STOP })
            .size(9)
            .color(if held {
                th::cap_ink()
            } else {
                th::text_muted()
            });
        let fill = if held {
            th::blend(th::field(), colour, 0.55)
        } else {
            th::bg_elevated()
        };
        framed(
            button(container(mark).padding([0, 6]).center_y(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(0)
                .on_press(message)
                .style(move |_: &Theme, status| button::Style {
                    background: Some(
                        if matches!(status, button::Status::Hovered) {
                            th::blend(fill, th::text(), 0.1)
                        } else {
                            fill
                        }
                        .into(),
                    ),
                    ..Default::default()
                }),
            SLOT_HEIGHT,
        )
    }

    /// The button under a group's slots that stops its tracks.
    pub(super) fn view_group_stop(&self, group: &ProjectTrack) -> Element<'_, Message> {
        let playing = self
            .state
            .project_tracks
            .group_members(group.id)
            .any(|id| self.state.perform.clip_editor.playing.contains_key(&id));
        let mark = icons::icon(icons::STOP).size(9).color(if playing {
            th::text()
        } else {
            th::text_muted()
        });
        framed(
            with_hint(
                cell_button(
                    mark,
                    Message::Perform(PerformMsg::Clips(ClipMsg::LaunchGroup {
                        group: group.id,
                        row: None,
                    })),
                ),
                "Stop the group's clips",
            ),
            STOP_ROW_HEIGHT,
        )
    }

    /// The mixer of a group.
    pub(super) fn view_group_mixer<'a>(
        &'a self,
        group: &'a ProjectTrack,
        height: f32,
    ) -> Element<'a, Message> {
        self.view_channel_mixer(group, "G".into(), height)
    }

    /// The master's fader and meter, under the scenes.
    pub(super) fn view_master_mixer(&self, height: f32) -> Element<'_, Message> {
        let master = &self.state.project_tracks.master;
        if height < MIXER_MIN_HEIGHT {
            let compact = column![
                help(
                    canvas(HorizontalFaderWidget::new(
                        master.id,
                        master.gain,
                        th::accent()
                    ))
                    .width(Length::Fill)
                    .height(16),
                    "Master volume · drag, double-click for 0 dB"
                ),
                small("MASTER".into()),
            ]
            .spacing(6)
            .padding([4, 6])
            .align_x(iced::Alignment::Center);
            return desk(compact, height);
        }
        let strip = column![
            container(text("MASTER").font(PERFORM_LABEL).size(9).color(th::text()))
                .center_y(PAN_SIZE),
            self.view_session_fader(master.id, master.gain, th::accent()),
            small(mixer_strip::format_gain_db(master.gain)),
            Space::with_height(BUTTON_HEIGHT),
        ]
        .spacing(2)
        .padding([3, 0])
        .align_x(iced::Alignment::Center);
        desk(strip, height)
    }

    /// A fader and its meter taking the height its mixer leaves.
    fn view_session_fader(
        &self,
        id: foniq_core::id::TrackId,
        gain: f32,
        color: iced::Color,
    ) -> Element<'_, Message> {
        let (peak_l, peak_r) = self.track_meter_peaks.get(&id).copied().unwrap_or_default();
        let clipped = self.track_clipped(id, std::time::Instant::now());
        let meter = console::LedMeter {
            peak_l,
            peak_r,
            clipped,
        };
        row![
            help(
                canvas(FaderWidget::new(id, gain, color))
                    .width(FADER_WIDTH)
                    .height(Length::Fill),
                "Channel volume · drag, double-click for 0 dB"
            ),
            crate::widgets::vu_meter::clears_witness(
                canvas(meter).width(METER_WIDTH).height(Length::Fill),
                clipped,
                id,
            ),
        ]
        .spacing(3)
        .height(Length::Fill)
        .into()
    }
}

#[cfg(test)]
#[path = "views_session_tests.rs"]
mod tests;
