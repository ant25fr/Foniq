//! The context menu of the Arrange and its tracks.

use iced::widget::{
    button, column, container, mouse_area, row, text,
};
use iced::{Element, Length, Theme};

use crate::domains::arrangement::{ArrangementMsg, AudioSliceMarkers};
use crate::domains::automation::{target_label_with_buses, AutomationMsg};
use crate::domains::perform::{ClipMsg, PerformMsg};
use crate::domains::piano_roll::PianoRollMsg;
use crate::domains::view::ViewMsg;
use foniq_core::meter::TimeSignature;

use crate::icons;
use crate::message::{MenuOverlay, Message};
use crate::state::ContextMenuTarget;
use crate::theme as th;
use crate::widgets::quiet_scroll;

use super::*;


impl App {
    pub(in crate::app) fn view_context_menu_overlay(&self) -> Element<'_, Message> {
        let Some(menu) = self.state.view.context_menu.as_ref() else {
            return iced::widget::Space::new(Length::Shrink, Length::Shrink).into();
        };
        let menu_btn =
            |icon_char: char, label_text: String, msg: Message| -> Element<'_, Message> {
                button(
                    row![
                        icons::icon(icon_char).size(13).color(th::text()),
                        text(label_text).size(13).color(th::text())
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                )
                .on_press(Message::menu_item(MenuOverlay::ArrangementContext, msg))
                .padding([6, 12])
                .width(Length::Fill)
                .style(|_theme: &Theme, status| {
                    let bg = match status {
                        button::Status::Hovered | button::Status::Pressed => th::bg_hover(),
                        _ => th::bg_surface(),
                    };
                    button::Style {
                        background: Some(bg.into()),
                        text_color: th::text(),
                        border: iced::Border::default(),
                        ..Default::default()
                    }
                })
                .into()
            };

        let menu_items: Element<'_, Message> = match &menu.target {
            ContextMenuTarget::Clip {
                track_id,
                clip_id,
                is_note_clip,
            } => {
                let track_id = *track_id;
                let clip_id = *clip_id;
                let is_note_clip = *is_note_clip;

                let mut col = column![].spacing(0).width(Length::Fixed(220.0));

                col = col.push(menu_btn(
                    icons::TRASH_2,
                    "Delete".into(),
                    Message::Arrangement(ArrangementMsg::DeleteSelectedClip),
                ));
                col = col.push(menu_btn(
                    icons::COPY,
                    "Copy".into(),
                    Message::Arrangement(ArrangementMsg::CopySelectedClips),
                ));
                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Cut".into(),
                    Message::Arrangement(ArrangementMsg::CutSelectedClips),
                ));
                col = col.push(menu_btn(
                    icons::COPY,
                    "Duplicate".into(),
                    Message::Arrangement(ArrangementMsg::DuplicateSelectedClip),
                ));
                col = col.push(menu_btn(
                    icons::REPEAT,
                    "Toggle Loop".into(),
                    Message::Arrangement(ArrangementMsg::ToggleSelectedClipLoop),
                ));
                let muted = self
                    .state
                    .arrangement
                    .timeline
                    .get(track_id)
                    .is_some_and(|content| {
                        if is_note_clip {
                            content
                                .note_clips
                                .iter()
                                .any(|c| c.id == clip_id && c.muted)
                        } else {
                            content.clips.iter().any(|c| c.id == clip_id && c.muted)
                        }
                    });
                col = col.push(menu_btn(
                    icons::BAN,
                    if muted {
                        "Unmute Clip".into()
                    } else {
                        "Mute Clip".into()
                    },
                    Message::Arrangement(ArrangementMsg::ToggleSelectedClipMute),
                ));
                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Trim Start to Playhead".into(),
                    Message::Arrangement(ArrangementMsg::TrimSelectedToPlayhead { end: false }),
                ));
                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Trim End to Playhead".into(),
                    Message::Arrangement(ArrangementMsg::TrimSelectedToPlayhead { end: true }),
                ));
                if !is_note_clip {
                    let reversed = self
                        .state
                        .arrangement
                        .timeline
                        .get(track_id)
                        .and_then(|content| content.clips.iter().find(|c| c.id == clip_id))
                        .is_some_and(|clip| {
                            clip.playback_direction
                                == foniq_core::track::ClipPlaybackDirection::Reverse
                        });
                    col = col.push(menu_btn(
                        icons::FLIP_HORIZONTAL_2,
                        if reversed {
                            "Play Forward".into()
                        } else {
                            "Reverse".into()
                        },
                        Message::Arrangement(ArrangementMsg::ToggleClipReverse(track_id, clip_id)),
                    ));
                }
                // Clip color: one swatch per palette entry, for patterns and
                // audio clips alike; the clip falls back to the track color
                // until one is picked.
                let current_color =
                    self.state
                        .arrangement
                        .timeline
                        .get(track_id)
                        .and_then(|content| {
                            if is_note_clip {
                                content
                                    .note_clips
                                    .iter()
                                    .find(|c| c.id == clip_id)
                                    .and_then(|clip| clip.color_index)
                            } else {
                                content
                                    .clips
                                    .iter()
                                    .find(|c| c.id == clip_id)
                                    .and_then(|clip| clip.color_index)
                            }
                        });
                col = col.push(color_swatch_grid(
                    current_color,
                    th::CLIP_COLOR_COUNT,
                    th::clip_color,
                    |index| {
                        if is_note_clip {
                            Message::Arrangement(ArrangementMsg::SetNoteClipColor {
                                track_id,
                                clip_id,
                                color_index: Some(index),
                            })
                        } else {
                            Message::Arrangement(ArrangementMsg::SetAudioClipColor {
                                track_id,
                                clip_id,
                                color_index: Some(index),
                            })
                        }
                    },
                ));
                // Only for a clip that holds wheel or aftertouch moves.
                let written: &[_] = if is_note_clip {
                    self.state
                        .arrange_content(track_id)
                        .and_then(|content| {
                            content.note_clips.iter().find(|clip| clip.id == clip_id)
                        })
                        .map_or(&[], |clip| &clip.controllers)
                } else {
                    &[]
                };
                for (label, only) in clear_controller_entries(written) {
                    col = col.push(menu_btn(
                        icons::AUDIO_WAVEFORM,
                        label.into(),
                        Message::Arrangement(ArrangementMsg::ClearClipControllers {
                            track_id,
                            clip_id,
                            only,
                        }),
                    ));
                }
                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Split Selection (Ctrl+E)".into(),
                    Message::split_selected_at_playhead(),
                ));
                col = col.push(menu_btn(
                    icons::COPY,
                    "Join Clips (Ctrl+J)".into(),
                    Message::join_selected_clips(),
                ));
                if !is_note_clip {
                    col = col.push(menu_btn(
                        icons::AUDIO_WAVEFORM,
                        "Create Crossfade".into(),
                        Message::Arrangement(ArrangementMsg::CrossfadeSelectedAudioClips),
                    ));
                }
                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Trim Track Mutes".into(),
                    Message::Arrangement(ArrangementMsg::TrimSelectedByTrackMutes),
                ));

                // Rename clip
                col = col.push(menu_btn(
                    icons::PENCIL,
                    "Rename".into(),
                    Message::View(ViewMsg::StartEditingClipName(track_id, clip_id)),
                ));

                // Bounce to audio
                col = col.push(menu_btn(
                    icons::AUDIO_WAVEFORM,
                    "Bounce to Audio".into(),
                    Message::BounceClipToAudio {
                        track_id,
                        clip_id,
                        is_note_clip,
                    },
                ));

                // Quantize (grid follows the snap setting)
                if is_note_clip {
                    col = col.push(menu_btn(
                        icons::CIRCLE_DOT,
                        format!("Quantize ({})", self.clip_editor_grid().label()),
                        Message::PianoRoll(PianoRollMsg::QuantizeNoteClip { track_id, clip_id }),
                    ));
                } else {
                    col = col.push(menu_btn(
                        icons::CIRCLE_DOT,
                        format!("Quantize ({})", self.clip_editor_grid().label()),
                        Message::QuantizeAudioClip { track_id, clip_id },
                    ));
                    for (label, message) in convert_to_midi_entries(track_id, clip_id) {
                        col = col.push(menu_btn(icons::MUSIC, label.into(), message));
                    }
                }

                col.into()
            }
            ContextMenuTarget::TimeSelection {
                start_beats,
                end_beats,
                track_id,
            } => {
                let start = *start_beats;
                let end = *end_beats;
                let mut col = column![]
                    .spacing(0)
                    .width(Length::Fixed(crate::app::views_grid_menu::TIMELINE_MENU_WIDTH));

                // "Create Note Clip" if track is an instrument track
                let effective_track = track_id.or(self.state.arrangement.selected_track);
                if let Some(tid) = effective_track {
                    if let Some(track) = self.state.find_track(tid) {
                        if track.kind.is_midi() {
                            col = col.push(menu_btn(
                                icons::MUSIC,
                                "Create Note Clip".into(),
                                Message::create_note_clip_from_selection(tid),
                            ));
                        }
                    }
                }

                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Split Clips at Region".into(),
                    Message::split_clips_at_region(start, end, *track_id),
                ));
                col = col.push(menu_btn(
                    icons::TRASH_2,
                    "Delete Clips in Region".into(),
                    Message::delete_clips_in_region(start, end, *track_id),
                ));
                col = col.push(menu_btn(
                    icons::REPEAT,
                    "Set as Loop Region".into(),
                    Message::Arrangement(ArrangementMsg::SetSelectionAsLoop),
                ));
                col = col.push(menu_btn(
                    icons::AUDIO_WAVEFORM,
                    "Bounce Selection".into(),
                    Message::BounceSelectionToAudio,
                ));
                col = col.push_maybe(self.timeline_on_screen().then(|| self.view_grid_menu()));

                col.into()
            }
            ContextMenuTarget::AudioClipDetail {
                location,
                track_id,
                clip_id,
                source_frame,
                timeline_frame,
                transient_marker,
                warp_marker,
            } => {
                let location = *location;
                let track_id = *track_id;
                let clip_id = *clip_id;
                let source_frame = *source_frame;
                let timeline_frame = *timeline_frame;
                let mut col = column![].spacing(0).width(Length::Fixed(200.0));

                if let Some(marker) = *warp_marker {
                    col = col.push(menu_btn(
                        icons::TRASH_2,
                        "Delete Warp marker".into(),
                        Message::Arrangement(ArrangementMsg::RemoveWarpMarker {
                            track_id,
                            clip_id,
                            source_frame: marker,
                        }),
                    ));
                } else if let Some(marker) = *transient_marker {
                    col = col.push(menu_btn(
                        icons::PLUS,
                        "Make Warp marker".into(),
                        Message::Arrangement(ArrangementMsg::AddWarpMarker {
                            track_id,
                            clip_id,
                            source_frame: marker,
                            timeline_frame,
                        }),
                    ));
                    col = col.push(menu_btn(
                        icons::TRASH_2,
                        "Delete transient".into(),
                        Message::Arrangement(ArrangementMsg::RemoveTransientMarker {
                            track_id,
                            clip_id,
                            source_frame: marker,
                        }),
                    ));
                } else {
                    col = col.push(menu_btn(
                        icons::PLUS,
                        "Add transient here".into(),
                        Message::Arrangement(ArrangementMsg::AddTransientMarker {
                            track_id,
                            clip_id,
                            source_frame,
                        }),
                    ));
                }
                col = col.push(menu_btn(
                    icons::SLIDERS_VERTICAL,
                    "Transient analysis…".into(),
                    Message::OpenTransientAnalysisDialog {
                        location,
                        track_id,
                        clip_id,
                    },
                ));
                col = col.push(menu_btn(
                    icons::X,
                    "Clear detected markers".into(),
                    Message::Arrangement(ArrangementMsg::ReplaceDetectedTransientMarkers {
                        track_id,
                        clip_id,
                        source_frames: Vec::new(),
                    }),
                ));
                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Slice Clip at transients".into(),
                    Message::Arrangement(ArrangementMsg::SliceAudioClipAtMarkers {
                        track_id,
                        clip_id,
                        markers: AudioSliceMarkers::Transients,
                    }),
                ));
                col = col.push(menu_btn(
                    icons::SCISSORS,
                    "Slice Clip at Warp markers".into(),
                    Message::Arrangement(ArrangementMsg::SliceAudioClipAtMarkers {
                        track_id,
                        clip_id,
                        markers: AudioSliceMarkers::Warp,
                    }),
                ));
                col = col.push(menu_btn(
                    icons::MUSIC,
                    "Slice to Drum Rack…".into(),
                    Message::Arrangement(ArrangementMsg::RequestSliceAudioClipToDrumRack {
                        track_id,
                        clip_id,
                    }),
                ));
                for (label, message) in convert_to_midi_entries(track_id, clip_id) {
                    col = col.push(menu_btn(icons::MUSIC, label.into(), message));
                }
                col.into()
            }
            ContextMenuTarget::TrackHeader { track_id } => {
                let track_id = *track_id;
                let project = &self.state.project_tracks;
                let is_group = project
                    .buses
                    .iter()
                    .any(|bus| bus.id == track_id && bus.is_group);
                // A group is removed by ungrouping, which keeps its tracks.
                let is_return = project
                    .buses
                    .iter()
                    .any(|bus| bus.id == track_id && !bus.is_group);
                let delete = (!is_group).then(|| {
                    if is_return {
                        [(
                            icons::TRASH_2,
                            "Delete Return",
                            Message::remove_bus(track_id),
                        )]
                    } else {
                        track_header_menu(track_id)
                    }
                });
                let rename = project
                    .sender(track_id)
                    .filter(|_| !track_id.is_master())
                    .map(|channel| {
                        (
                            icons::PENCIL,
                            "Rename",
                            Message::View(ViewMsg::StartEditingTrackName {
                                track_id,
                                name: channel.name.clone(),
                            }),
                        )
                    });
                let takes = take_menu(&self.state.arrangement, project, track_id);
                let entries = rename
                    .into_iter()
                    .chain(takes)
                    .chain(group_menu(project, &self.state.arrangement, track_id))
                    .chain(bounce_menu(project, track_id))
                    .chain(delete.into_iter().flatten());
                let mut col = iced::widget::Column::with_children(
                    entries.map(|(icon, label, msg)| menu_btn(icon, label.into(), msg)),
                )
                .spacing(0)
                .width(Length::Fixed(200.0));
                // Track color: one swatch per track palette entry.
                let current_color = self.state.find_track(track_id).map(|t| t.color_index);
                col = col.push(color_swatch_grid(
                    current_color,
                    th::track_color_count(),
                    th::track_color,
                    |index| {
                        Message::Arrangement(ArrangementMsg::SetTrackColor {
                            track_id,
                            color_index: index,
                        })
                    },
                ));
                col.into()
            }
            ContextMenuTarget::GridChoice {
                target,
                module,
                param,
            } => {
                let (target, id, param) = (*target, *module, *param);
                let mut col = column![].spacing(0).width(Length::Fixed(200.0));
                let chosen = crate::domains::grid::patch_of(&self.state.project_tracks, target)
                    .and_then(|patch| patch.module(id));
                if let Some(module) = chosen {
                    for (index, name) in
                        module.kind.choices(param).into_iter().flatten().enumerate()
                    {
                        let icon = if module.params[param] as usize == index {
                            icons::CHECK
                        } else {
                            ' '
                        };
                        let pick = crate::domains::grid::GridEdit::SetParams {
                            id,
                            values: vec![(param, index as f32)],
                        };
                        col = col.push(menu_btn(
                            icon,
                            (*name).to_string(),
                            Message::Grid(crate::domains::grid::GridMsg::Edit(target, pick)),
                        ));
                    }
                }
                col.into()
            }
            ContextMenuTarget::GridFamily { target, family } => {
                let (target, family) = (*target, *family);
                let mut col = column![].spacing(0).width(Length::Fixed(200.0));
                for kind in family.kinds() {
                    if crate::domains::grid::is_useless_here(*kind, target) {
                        continue;
                    }
                    let add = crate::domains::grid::GridEdit::Add(*kind);
                    col = col.push(menu_btn(
                        ' ',
                        kind.name().to_string(),
                        Message::Grid(crate::domains::grid::GridMsg::Edit(target, add)),
                    ));
                }
                col.into()
            }
            ContextMenuTarget::Metronome => {
                let now = self.state.record_count_in;
                let mut col = column![].spacing(0).width(Length::Fixed(200.0));
                for bars in crate::ui_settings::RECORD_COUNT_INS {
                    let label = match bars {
                        0 => "Count-In: None".to_owned(),
                        1 => "Count-In: 1 Bar".to_owned(),
                        bars => format!("Count-In: {bars} Bars"),
                    };
                    let icon = if bars == now { icons::CHECK } else { ' ' };
                    col = col.push(menu_btn(icon, label, Message::SetRecordCountIn(bars)));
                }
                col.into()
            }
            ContextMenuTarget::AutomationClip {
                track_id,
                lane_id,
                index,
            } => {
                let (track_id, lane_id, index) = (*track_id, *lane_id, *index);
                let automation = Message::Automation;
                let mut col = column![].spacing(0).width(Length::Fixed(200.0));
                col = col.push(menu_btn(
                    icons::COPY,
                    "Duplicate".into(),
                    automation(AutomationMsg::Clip {
                        track_id,
                        lane_id,
                        edit: crate::domains::automation::ClipEdit::Duplicate { index },
                    }),
                ));
                let target = self
                    .state
                    .active_timeline_content(track_id)
                    .and_then(|content| content.automation.iter().find(|lane| lane.id == lane_id))
                    .map(|lane| lane.target);
                if let Some(target) = target {
                    let from = self.state.find_track(track_id);
                    // Every other track, scrolled past a dozen so that
                    // Delete stays in the window.
                    let mut tracks = column![].spacing(0);
                    for other in self
                        .state
                        .project_tracks
                        .tracks
                        .iter()
                        .filter(|other| other.id != track_id)
                        .filter(|other| {
                            from.is_some_and(|from| {
                                crate::domains::automation::target_on_track(target, from, other)
                                    .is_some()
                            })
                        })
                    {
                        tracks = tracks.push(menu_btn(
                            icons::COPY,
                            format!("Copy to {}", other.name),
                            automation(AutomationMsg::CopyClipToTrack {
                                track_id,
                                lane_id,
                                index,
                                to_track: other.id,
                            }),
                        ));
                    }
                    col = col.push(
                        container(quiet_scroll::vertical(tracks).width(Length::Fill))
                            .max_height(320.0),
                    );
                }
                col = col.push(menu_btn(
                    icons::TRASH_2,
                    "Delete".into(),
                    automation(AutomationMsg::Clip {
                        track_id,
                        lane_id,
                        edit: crate::domains::automation::ClipEdit::Delete { index },
                    }),
                ));
                col.into()
            }
            ContextMenuTarget::LauncherScene { row } => {
                let row = *row;
                let scene = self.state.perform.clips.scene(row);
                let clips = |msg| Message::Perform(PerformMsg::Clips(msg));
                let mut col = column![].spacing(0).width(Length::Fixed(200.0));
                col = col.push(menu_btn(
                    icons::PENCIL,
                    "Rename".into(),
                    Message::View(ViewMsg::StartEditingSceneName {
                        row,
                        name: scene.map(|scene| scene.name.clone()).unwrap_or_default(),
                    }),
                ));
                for (icon, label, msg) in [
                    (icons::PLUS, "Insert scene above", ClipMsg::InsertScene(row)),
                    (icons::COPY, "Duplicate scene", ClipMsg::DuplicateScene(row)),
                    (icons::TRASH_2, "Delete scene", ClipMsg::DeleteScene(row)),
                ] {
                    col = col.push(menu_btn(icon, label.into(), clips(msg)));
                }
                if row > 0 {
                    col = col.push(menu_btn(
                        icons::CHEVRON_UP,
                        "Move up".into(),
                        clips(ClipMsg::MoveScene {
                            from: row,
                            to: row - 1,
                        }),
                    ));
                }
                col = col.push(menu_btn(
                    icons::CHEVRON_DOWN,
                    "Move down".into(),
                    clips(ClipMsg::MoveScene {
                        from: row,
                        to: row.saturating_add(1),
                    }),
                ));
                col = col.push(menu_btn(
                    icons::CIRCLE_DOT,
                    format!("Set tempo to {:.0} BPM", self.state.transport.bpm),
                    clips(ClipMsg::SetSceneTempo {
                        row,
                        tempo: Some(self.state.transport.bpm),
                    }),
                ));
                if scene.is_some_and(|scene| scene.tempo.is_some()) {
                    col = col.push(menu_btn(
                        icons::X,
                        "Remove tempo".into(),
                        clips(ClipMsg::SetSceneTempo { row, tempo: None }),
                    ));
                }
                // A press sets the signature; one on the lit signature drops it.
                let chosen = scene.and_then(|scene| scene.signature);
                let signatures = crate::domains::perform::MENU_SIGNATURES
                    .iter()
                    .filter_map(|&(beats, unit)| TimeSignature::new(beats, unit))
                    .map(|signature| {
                        let lit = chosen == Some(signature);
                        let msg = clips(ClipMsg::SetSceneSignature {
                            row,
                            signature: (!lit).then_some(signature),
                        });
                        button(text(signature.to_string()).size(11))
                            .padding([3, 4])
                            .style(crate::widgets::control_style::style(lit.then(th::accent)))
                            .on_press(Message::menu_item(MenuOverlay::ArrangementContext, msg))
                            .into()
                    });
                col = col.push(
                    container(iced::widget::Row::with_children(signatures).spacing(2))
                        .padding([6, 8]),
                );
                if scene.is_some_and(|scene| scene.color_index.is_some()) {
                    col = col.push(menu_btn(
                        icons::X,
                        "Remove colour".into(),
                        clips(ClipMsg::SetSceneColor {
                            row,
                            color_index: None,
                        }),
                    ));
                }
                col = col.push(color_swatch_grid(
                    scene.and_then(|scene| scene.color_index),
                    th::CLIP_COLOR_COUNT,
                    th::clip_color,
                    move |index| {
                        clips(ClipMsg::SetSceneColor {
                            row,
                            color_index: Some(index),
                        })
                    },
                ));
                col.into()
            }
            ContextMenuTarget::ArrangementEmpty => self.view_add_track_menu(None),
            ContextMenuTarget::ArrangementLane { track_id } => {
                self.view_add_track_menu(Some(*track_id))
            }
            ContextMenuTarget::BrowserEntry { source } => {
                let source = source.clone();
                let pinned = self.state.browser.is_pinned(&source);
                let selected_count = self.state.browser.selection_count();
                let in_selection = self.state.browser.is_selected(&source);
                // The label counts the selection when the row is part of it.
                let (pin_label, pin_msg) = if in_selection && selected_count > 1 {
                    let sources = self.visible_browser_results();
                    (
                        if pinned {
                            format!("Unpin {selected_count} items")
                        } else {
                            format!("Pin {selected_count} items")
                        },
                        Message::Browser(BrowserMsg::TogglePinSelection(
                            self.state.browser.selection_sources(&sources),
                        )),
                    )
                } else {
                    (
                        if pinned {
                            "Unpin".to_string()
                        } else {
                            "Pin".to_string()
                        },
                        Message::Browser(BrowserMsg::TogglePin(source.clone())),
                    )
                };
                let mut col = column![
                    menu_btn(icons::PIN, pin_label, pin_msg,),
                    menu_btn(
                        icons::FOLDER_OPEN,
                        "Show in folder".into(),
                        Message::Browser(BrowserMsg::ShowEntryInFolder(source.clone())),
                    ),
                ]
                .spacing(0)
                .width(Length::Fixed(200.0));
                // TAGS: one toggle per tag (menu stays open), then new tag.
                let tags = self.state.browser.tags.clone();
                if !tags.is_empty() {
                    let tag_targets = if in_selection && selected_count > 1 {
                        self.state
                            .browser
                            .selection_sources(&self.visible_browser_results())
                    } else {
                        vec![source.clone()]
                    };
                    col = col.push(menu_caption("TAGS".into()));
                    for tag in &tags {
                        let carried = tag_targets
                            .iter()
                            .all(|s| self.state.browser.tags_of(s).contains(&tag.id));
                        col = col.push(tag_toggle_menu_button(
                            tag.name.clone(),
                            crate::state::BrowserState::tag_color(tag.color),
                            carried,
                            Message::Browser(BrowserMsg::ToggleItemTag {
                                sources: tag_targets.clone(),
                                tag_id: tag.id,
                            }),
                        ));
                    }
                    col = col.push(menu_ctx_item(
                        icons::PLUS,
                        format!(
                            "New tag for {} item{}…",
                            tag_targets.len(),
                            if tag_targets.len() == 1 { "" } else { "s" }
                        ),
                        Message::Browser(BrowserMsg::NewTag {
                            apply_to: tag_targets,
                            folder: None,
                        }),
                    ));
                }
                col.into()
            }
            ContextMenuTarget::BrowserTag { id } => {
                let id = *id;
                match self.state.browser.tag(id).cloned() {
                    Some(tag) => self.view_tag_context_menu(id, tag),
                    None => column![text("That tag is gone").size(12).color(th::text_dim())]
                        .padding(8)
                        .width(Length::Fixed(200.0))
                        .into(),
                }
            }
            ContextMenuTarget::BrowserTagFolder { id } => self.view_tag_folder_context_menu(*id),
            ContextMenuTarget::AutomationParam { track_id, target } => {
                let track_id = *track_id;
                let target = *target;
                let label = self
                    .state
                    .project_tracks
                    .find(track_id)
                    .map(|track| {
                        target_label_with_buses(&target, track, &self.state.project_tracks.buses)
                    })
                    .unwrap_or_else(|| "parameter".to_string());
                let mut col = column![menu_ctx_item(
                    icons::SLIDERS_VERTICAL,
                    format!("Automate {label}"),
                    Message::Automation(AutomationMsg::AddLane { track_id, target }),
                )]
                .spacing(0)
                .width(Length::Fixed(200.0));
                if self.state.automation_ui.is_overridden(track_id, target) {
                    col = col.push(menu_ctx_item(
                        icons::CHECK,
                        "Re-enable automation".into(),
                        Message::Automation(AutomationMsg::ReenableAutomation { track_id, target }),
                    ));
                }
                col.into()
            }
            ContextMenuTarget::BrowserTaggable { item } => {
                // TAGS: one toggle per tag (menu stays open), then new tag.
                let tags = self.state.browser.tags.clone();
                let mut col = column![].spacing(0).width(Length::Fixed(200.0));
                if !tags.is_empty() {
                    col = col.push(menu_caption("TAGS".into()));
                    for tag in &tags {
                        let carried = self.state.browser.tags_of_taggable(item).contains(&tag.id);
                        col = col.push(tag_toggle_menu_button(
                            tag.name.clone(),
                            crate::state::BrowserState::tag_color(tag.color),
                            carried,
                            Message::Browser(BrowserMsg::ToggleTaggableTag {
                                item: item.clone(),
                                tag_id: tag.id,
                            }),
                        ));
                    }
                    col = col.push(menu_ctx_item(
                        icons::PLUS,
                        "New tag for this item…".into(),
                        Message::Browser(BrowserMsg::NewTagForTaggable {
                            item: item.clone(),
                            folder: None,
                        }),
                    ));
                } else {
                    col = col.push(menu_ctx_item(
                        icons::PLUS,
                        "New tag…".into(),
                        Message::Browser(BrowserMsg::NewTagForTaggable {
                            item: item.clone(),
                            folder: None,
                        }),
                    ));
                }
                col.into()
            }
        };

        let menu_container = container(menu_items)
            .style(|_theme: &Theme| container::Style {
                background: Some(th::bg_surface().into()),
                border: iced::Border {
                    color: th::border(),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            })
            .padding(4);

        // Below the pointer, or above it when there is no room below. The
        // menus of Arrange's free space lead with their add-track rows, which
        // stay at the pointer: they slide up instead of opening above it.
        let at = iced::Point::new(menu.x, menu.y);
        let width = context_menu_width(&menu.target);
        let positioned: Element<'_, Message> = if matches!(
            menu.target,
            ContextMenuTarget::ArrangementEmpty | ContextMenuTarget::ArrangementLane { .. }
        ) {
            crate::widgets::anchored::anchored_sliding(menu_container, at, width).into()
        } else {
            crate::widgets::anchored::anchored(menu_container, at, width).into()
        };

        // Full-screen click-eating backdrop
        mouse_area(
            container(positioned)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::dismiss_menu(MenuOverlay::ArrangementContext))
        .into()
    }
}
