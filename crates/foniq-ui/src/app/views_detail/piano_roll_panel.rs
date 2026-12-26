//! The piano roll panel and its note and scale controls.

use iced::widget::{button, canvas, column, container, horizontal_space, pick_list, row, text};
use iced::{Color, Element, Length, Theme};

use crate::domains::piano_roll::PianoRollMsg;
use foniq_core::id::TrackId;

use crate::icons;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::help::help;
use crate::widgets::piano_roll::{PianoRollWidget, VelocityLaneWidget};

use super::*;

impl App {
    pub(in crate::app) fn view_piano_roll_panel(
        &self,
        track_id: TrackId,
        track_color: Color,
    ) -> Element<'_, Message> {
        use crate::state::PianoRollEditMode;

        let playhead_beats = self.detail_playhead_beats();

        let visible_clip = self
            .visible_piano_roll_clip()
            .filter(|(open_track_id, _)| *open_track_id == track_id)
            .and_then(|(_, clip_id)| {
                let content = self.state.active_timeline_content(track_id)?;
                content.note_clips.iter().find(|clip| clip.id == clip_id)
            });

        let (mut piano_widget, mut velocity_widget) = match visible_clip {
            Some(clip) => {
                let content_playhead = clip.content_beat_at(playhead_beats).unwrap_or(-1.0);
                (
                    PianoRollWidget::from_clip(
                        track_id,
                        clip,
                        content_playhead,
                        clip.editor_beats(),
                        track_color,
                        self.state.view.clip_grid,
                        self.state.piano_roll.scroll_y,
                        self.state.piano_roll.edit_mode,
                    ),
                    VelocityLaneWidget::from_clip(
                        track_id,
                        clip,
                        clip.editor_beats(),
                        track_color,
                        self.state.view.clip_grid,
                    ),
                )
            }
            None => (
                PianoRollWidget::empty(track_id, playhead_beats, track_color),
                VelocityLaneWidget::empty(track_id, track_color),
            ),
        };

        let clip_view = visible_clip.and_then(|clip| self.state.view.clip_editor_view(clip.id));
        piano_widget.view = clip_view;
        piano_widget.pad_labels = self.drum_pad_labels(track_id);
        piano_widget.scale = self
            .edited_note_clip()
            .and_then(|(_, _, scale)| scale)
            .or(self.state.project_tracks.key);
        piano_widget.step_cursor = self
            .state
            .piano_roll
            .step
            .as_ref()
            .filter(|step| visible_clip.is_some_and(|clip| clip.id == step.clip_id))
            .map(|step| step.cursor_beats);
        piano_widget.wheel_zoom = self.wheel_zoom();
        velocity_widget.view = clip_view;
        velocity_widget.lane = self.state.piano_roll.lane;
        piano_widget.step_velocity = self.state.piano_roll.step_velocity;
        piano_widget.reserve_arrow_keys = self.keys_are_covered()
            || (self.state.view.workspace == crate::state::Workspace::Perform
                && !self.piano_roll_has_selected_notes());
        let piano_canvas: Element<'_, Message> = canvas(piano_widget)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let piano_canvas =
            crate::widgets::help::help(piano_canvas, crate::i18n::tr(super::area_help::PIANO_ROLL));
        let velocity_canvas: Element<'_, Message> = canvas(velocity_widget)
            .width(Length::Fill)
            .height(Length::Fixed(self.velocity_lane_height()))
            .into();
        let velocity_canvas = crate::widgets::help::help(
            velocity_canvas,
            crate::i18n::tr(super::area_help::VELOCITY_LANE),
        );
        // The lane's top edge, which a drag makes taller or shorter.
        let resizing = self.state.piano_roll.lane_resize.is_some();
        let velocity_handle: Element<'_, Message> = iced::widget::mouse_area(
            container(text(""))
                .width(Length::Fill)
                .height(Length::Fixed(super::piano_roll_framing::HANDLE_H))
                .style(move |_theme: &Theme| container::Style {
                    background: resizing.then(|| th::accent_dim().into()),
                    ..Default::default()
                }),
        )
        .on_press(Message::PianoRoll(PianoRollMsg::BeginLaneResize {
            y: self.state.view.cursor_y,
            height: self.velocity_lane_height(),
        }))
        .interaction(iced::mouse::Interaction::ResizingVertically)
        .into();

        // ── Clip properties bar (shown when a clip is selected) ──
        let mut content_col = column![].spacing(2).padding(4);

        if let Some(clip) = visible_clip {
            let clip_id = clip.id;
            let clip_loop = clip.loop_enabled;
            let groove_grid = clip.groove_grid;
            let clip_name = text(clip.name.clone())
                .shaping(crate::typography::USER_TEXT_SHAPING)
                .size(11)
                .color(th::text());
            let pos_label = text(format!("Pos: {:.1}", clip.position_beats))
                .size(10)
                .color(th::text_dim());
            let dur_label = text(
                foniq_core::time::MusicalTime(clip.duration_beats)
                    .length_label_in(self.state.view.clip_grid.meter.signature_at_bar(0)),
            )
            .size(10)
            .color(th::text_dim());

            let swing_relationship = self.view_clip_swing_relationship(
                track_id,
                track_color,
                Some((clip_id, groove_grid)),
            );

            // Loop toggle
            let loop_icon_color = if clip_loop {
                th::accent()
            } else {
                th::text_dim()
            };
            let loop_btn = button(icons::icon(icons::REPEAT).size(10).color(loop_icon_color))
                .on_press(Message::PianoRoll(PianoRollMsg::ToggleNoteClipLoop(
                    track_id, clip_id,
                )))
                .padding([2, 4])
                .style(move |_theme: &Theme, _status| button::Style {
                    background: if clip_loop {
                        Some(th::accent_dim().into())
                    } else {
                        Some(th::bg_elevated().into())
                    },
                    text_color: loop_icon_color,
                    border: iced::Border {
                        color: if clip_loop {
                            th::accent_dim()
                        } else {
                            th::border()
                        },
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..Default::default()
                });

            // Clip operation buttons
            let op_btn_style = |_theme: &Theme, _status| button::Style {
                background: Some(th::bg_elevated().into()),
                text_color: th::text_dim(),
                border: iced::Border {
                    color: th::border(),
                    width: 1.0,
                    radius: 3.0.into(),
                },
                ..Default::default()
            };

            let dup_btn = button(
                row![
                    icons::icon(icons::COPY).size(10).color(th::text_dim()),
                    text("Dup").size(10).color(th::text_dim())
                ]
                .spacing(2)
                .align_y(iced::Alignment::Center),
            )
            .on_press(Message::duplicate_note_clip(track_id, clip_id))
            .padding([2, 6])
            .style(op_btn_style);

            let double_btn = button(text("2x").size(10).color(th::text_dim()))
                .on_press(Message::PianoRoll(PianoRollMsg::DoubleNoteClip(
                    track_id, clip_id,
                )))
                .padding([2, 6])
                .style(op_btn_style);

            let halve_btn = button(text("\u{00BD}x").size(10).color(th::text_dim()))
                .on_press(Message::PianoRoll(PianoRollMsg::HalveNoteClip(
                    track_id, clip_id,
                )))
                .padding([2, 6])
                .style(op_btn_style);

            let crop_btn = button(
                row![
                    icons::icon(icons::SCISSORS).size(10).color(th::text_dim()),
                    text("Crop").size(10).color(th::text_dim())
                ]
                .spacing(2)
                .align_y(iced::Alignment::Center),
            )
            .on_press(Message::PianoRoll(PianoRollMsg::CropNoteClip(
                track_id, clip_id,
            )))
            .padding([2, 6])
            .style(op_btn_style);

            let props_row = row![
                clip_name,
                swing_relationship,
                horizontal_space(),
                pos_label,
                dur_label,
                help(loop_btn, "Loop the clip"),
                help(dup_btn, "Duplicate the clip after itself"),
                help(
                    double_btn,
                    "Double the clip and its notes; what now lies under it is overwritten"
                ),
                help(halve_btn, "Halve the clip's length"),
                help(crop_btn, "Crop to what the clip plays, loops written out"),
            ]
            .spacing(6)
            .align_y(iced::Alignment::Center);

            content_col = content_col.push(props_row);
        }

        // ── Header row: label, edit mode toggle, snap grid ──
        let label = text("Piano Roll").size(11).color(th::text_dim());

        // Edit mode toggle: Select / Draw
        let select_active = self.state.piano_roll.edit_mode == PianoRollEditMode::Select;
        let draw_active = self.state.piano_roll.edit_mode == PianoRollEditMode::Draw;

        let select_btn = {
            let (bg, tc) = if select_active {
                (th::accent_dim(), th::accent())
            } else {
                (th::bg_elevated(), th::text_dim())
            };
            button(icons::icon(icons::MOUSE_POINTER).size(10).color(tc))
                .on_press(Message::PianoRoll(PianoRollMsg::ToggleEditMode))
                .padding([2, 5])
                .style(move |_theme: &Theme, _status| button::Style {
                    background: Some(bg.into()),
                    text_color: tc,
                    border: iced::Border {
                        color: if select_active {
                            th::accent_dim()
                        } else {
                            th::border()
                        },
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..Default::default()
                })
        };

        let draw_btn = {
            let (bg, tc) = if draw_active {
                (th::accent_dim(), th::accent())
            } else {
                (th::bg_elevated(), th::text_dim())
            };
            button(icons::icon(icons::PENCIL).size(10).color(tc))
                .on_press(Message::PianoRoll(PianoRollMsg::ToggleEditMode))
                .padding([2, 5])
                .style(move |_theme: &Theme, _status| button::Style {
                    background: Some(bg.into()),
                    text_color: tc,
                    border: iced::Border {
                        color: if draw_active {
                            th::accent_dim()
                        } else {
                            th::border()
                        },
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..Default::default()
                })
        };

        let mode_row = row![
            help(select_btn, "Select mode: move and resize notes"),
            help(draw_btn, "Draw mode: click to add notes")
        ]
        .spacing(1);

        let header_row = row![
            label,
            mode_row,
            self.piano_roll_scale_controls(),
            self.piano_roll_note_controls(),
            horizontal_space(),
            self.clip_grid_snap_list()
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);

        content_col = content_col
            .push(header_row)
            .push(piano_canvas)
            .push_maybe(self.velocity_lane_shown().then_some(velocity_handle))
            .push_maybe(self.velocity_lane_shown().then_some(velocity_canvas));

        container(content_col.height(Length::Fill))
            .width(Length::FillPortion(1))
            .height(Length::Fill)
            .style(|_theme: &Theme| container::Style {
                background: Some(th::bg_dark().into()),
                border: iced::Border {
                    color: th::border(),
                    width: 1.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }
}

/// A root of the scale menu. `None` gives the Clip no scale of its own, so
/// it follows the project's key when there is one; `free` keeps it out of
/// that key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RootChoice {
    root: Option<u8>,
    has_key: bool,
    free: bool,
}

/// A chance menu entry, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Chance(u8);

impl std::fmt::Display for Chance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Chance {}%", self.0)
    }
}

/// A repeats menu entry: how many hits divide a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Repeats(u8);

impl std::fmt::Display for Repeats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Repeat x{}", self.0)
    }
}

const CHANCES: [u8; 7] = [100, 90, 75, 50, 25, 10, 0];

impl std::fmt::Display for RootChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.free {
            return f.write_str("No scale");
        }
        let none = if self.has_key {
            "Project key"
        } else {
            "Scale off"
        };
        f.write_str(self.root.map_or(none, |root| {
            foniq_core::scale::ROOT_NAMES[usize::from(root % 12)]
        }))
    }
}

impl App {
    /// The note clip open in the piano roll, with its scale.
    pub(in crate::app) fn edited_note_clip(
        &self,
    ) -> Option<(
        foniq_core::id::TrackId,
        foniq_core::id::ClipId,
        Option<foniq_core::scale::Scale>,
    )> {
        let editor = self.state.active_timeline_editor();
        let (track_id, clip_id) = editor.selected_clips.iter().find_map(|clip| match clip {
            crate::state::ArrangementSelection::NoteClip { track_id, clip_id } => {
                Some((*track_id, *clip_id))
            }
            _ => None,
        })?;
        let clip = editor
            .timeline
            .get(track_id)?
            .note_clips
            .iter()
            .find(|clip| clip.id == clip_id)?;
        Some((track_id, clip_id, clip.scale))
    }

    /// Step input, then the chance and repeats of the selected notes.
    pub(in crate::app) fn piano_roll_note_controls(&self) -> Element<'_, Message> {
        let mut controls = row![].spacing(4).align_y(iced::Alignment::Center);
        let Some((track_id, clip_id)) = self.visible_piano_roll_clip() else {
            return controls.into();
        };
        let stepping = self
            .state
            .piano_roll
            .step
            .as_ref()
            .is_some_and(|step| step.clip_id == clip_id);
        controls = controls.push(help(
            button(text("Step").size(10))
                .on_press(Message::PianoRoll(PianoRollMsg::ToggleStepInput(
                    track_id, clip_id,
                )))
                .padding([2, 6])
                .style(crate::widgets::control_style::style(
                    stepping.then(th::accent),
                )),
            "Step input: type notes from the keyboard, one grid step at a time",
        ));
        let selected: Vec<_> = self
            .state
            .active_timeline_content(track_id)
            .and_then(|content| content.note_clips.iter().find(|clip| clip.id == clip_id))
            .map(|clip| {
                clip.selected_notes
                    .iter()
                    .filter_map(|&index| clip.notes.get(index).map(|note| note.play))
                    .collect()
            })
            .unwrap_or_default();
        let Some(first) = selected.first().copied() else {
            return controls.into();
        };
        // A menu shows a value only when the selected notes share it.
        let chance = selected
            .iter()
            .all(|play| play.chance() == first.chance())
            .then(|| Chance(first.chance()));
        let repeats = selected
            .iter()
            .all(|play| play.repeats() == first.repeats())
            .then(|| Repeats(first.repeats()));
        let set = move |chance: Option<u8>, repeats: Option<u8>| {
            Message::PianoRoll(PianoRollMsg::SetSelectedNotePlay {
                track_id,
                clip_id,
                chance,
                repeats,
            })
        };
        controls
            .push(
                pick_list(CHANCES.map(Chance), chance, move |Chance(value)| {
                    set(Some(value), None)
                })
                .placeholder("Chance")
                .text_size(10)
                .style(crate::widgets::control_style::list(th::accent()))
                .padding([2, 6]),
            )
            .push(
                pick_list(
                    (1..=foniq_core::note_play::MAX_REPEATS)
                        .map(Repeats)
                        .collect::<Vec<_>>(),
                    repeats,
                    move |Repeats(value)| set(None, Some(value)),
                )
                .placeholder("Repeat")
                .text_size(10)
                .style(crate::widgets::control_style::list(th::accent()))
                .padding([2, 6]),
            )
            .into()
    }

    /// Scale root and kind, snapping, and the chord drawn notes make.
    pub(in crate::app) fn piano_roll_scale_controls(&self) -> Element<'_, Message> {
        use foniq_core::scale::{ChordKind, Scale, ScaleKind};
        let state = &self.state.piano_roll;
        let edited = self.edited_note_clip();
        let scale = edited.and_then(|(_, _, scale)| scale);
        let key = self.state.project_tracks.key;
        let has_key = key.is_some();
        let kind = scale.map(|scale| scale.kind).unwrap_or_default();
        let choice = move |root| RootChoice {
            root,
            has_key,
            free: false,
        };
        let free = RootChoice {
            root: None,
            has_key,
            free: true,
        };
        let freed = has_key && scale.is_some_and(|scale| scale.kind == ScaleKind::Chromatic);
        // Without a project key, "Scale off" already leaves the Clip free.
        let roots: Vec<RootChoice> = std::iter::once(choice(None))
            .chain(has_key.then_some(free))
            .chain((0..12).map(Some).map(choice))
            .collect();
        let mut controls = row![pick_list(
            roots,
            Some(if freed {
                free
            } else {
                choice(scale.map(|scale| scale.root))
            }),
            move |choice: RootChoice| match edited {
                Some((track, clip, _)) => {
                    let chosen = if choice.free {
                        Some(Scale {
                            root: 0,
                            kind: ScaleKind::Chromatic,
                        })
                    } else {
                        // A root picked after "No scale" starts on a scale.
                        let kind = if kind == ScaleKind::Chromatic && freed {
                            ScaleKind::default()
                        } else {
                            kind
                        };
                        choice.root.map(|root| Scale { root, kind })
                    };
                    Message::PianoRoll(PianoRollMsg::SetScale(track, clip, chosen))
                }
                // No clip to give a scale to: the choice changes nothing.
                None => Message::PianoRoll(PianoRollMsg::SetChord(state.chord)),
            },
        )
        .text_size(10)
        .style(crate::widgets::control_style::list(th::accent()))
        .padding([2, 6])]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        if let (Some((track, clip, _)), Some(scale)) = (edited, scale.filter(|_| !freed)) {
            controls = controls.push(
                pick_list(ScaleKind::ALL, Some(scale.kind), move |kind| {
                    Message::PianoRoll(PianoRollMsg::SetScale(
                        track,
                        clip,
                        Some(Scale { kind, ..scale }),
                    ))
                })
                .text_size(10)
                .style(crate::widgets::control_style::list(th::accent()))
                .padding([2, 6]),
            );
        }
        if scale.or(key).is_some() {
            controls = controls.push(help(
                button(text("In scale").size(10))
                    .on_press(Message::PianoRoll(PianoRollMsg::ToggleScaleSnap))
                    .padding([2, 6])
                    .style(crate::widgets::control_style::style(
                        state.snap_to_scale.then(th::accent),
                    )),
                "Keep drawn and moved notes in the scale",
            ));
        }
        controls
            .push(
                pick_list(ChordKind::ALL, Some(state.chord), |chord| {
                    Message::PianoRoll(PianoRollMsg::SetChord(chord))
                })
                .text_size(10)
                .style(crate::widgets::control_style::list(th::accent()))
                .padding([2, 6]),
            )
            .into()
    }
}
