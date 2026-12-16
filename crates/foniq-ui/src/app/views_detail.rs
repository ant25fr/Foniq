//! Split out of app.rs; inherent methods on [`super::App`].

use iced::widget::{
    center, column, container, pick_list, row, text,
};
use iced::{Element, Length};

use crate::domains::view::{GridTarget, ViewMsg};
use foniq_core::id::{ClipId, TrackId};

use crate::message::Message;
use crate::shell_layout::DETAIL_PANEL_MIN_HEIGHT;
use crate::state::{ArrangementSelection, DetailPanelTab, GridCommand, TimelineEditorState};
use crate::theme as th;
use crate::widgets::audio_clip_detail::audio_clip_editor_view;
use crate::widgets::clip_editor_view::ClipEditorView;

use super::*;

const DETAIL_CARD_PADDING: f32 = 10.0;
/// Above the tabs and between them and what they show: a thin header.
const DETAIL_HEADER_GAP: f32 = 4.0;
const AUDIO_DETAIL_PANEL_PREFERRED_HEIGHT: f32 = 260.0;
const MIDI_DETAIL_PANEL_PREFERRED_HEIGHT: f32 = 360.0;
/// The shortest the panel gets over the audio Clip editor: its tabs and the
/// whole inspector, down to the Gain and Pitch knobs.
const AUDIO_CLIP_PANEL_MIN_HEIGHT: f32 = 410.0;
// The chrome row above the work column, the status bar below it and the
// frame gaps around them, which a dragged detail panel always leaves alone.
const APP_CHROME_AND_GAPS_HEIGHT: f32 = super::views_control_bar_style::BAR_HEIGHT
    + crate::shell_layout::STATUS_HEIGHT
    + 2.0 * crate::shell_layout::PANE_GAP;
// The room the workspace card keeps at least outside Arrange, where the pad
// surface needs its height. In Arrange the rack may grow until the card is
// down to one visible track, so the drag never crushes the timeline into a
// letterbox either.
const WORKSPACE_MIN_HEIGHT: f32 = 440.0;
// The dogfood reference at a 1,920 x 1,040 work area leaves about 364 px for
// the detail panel. Keep that 35% composition for the panel's resting height;
// a dragged height may use all the room the window has, so the rack can be
// enlarged past it in Arrange.
const DETAIL_PANEL_MAX_WINDOW_FRACTION: f32 = 0.35;

/// The detail card's padding, thinner above its header row.
fn detail_card_padding() -> iced::Padding {
    iced::Padding::new(DETAIL_CARD_PADDING).top(DETAIL_HEADER_GAP)
}

/// The tallest the detail card may get in a window `window_height` tall: all
/// the room the window leaves below the workspace card's `workspace_min`
/// minimum, never below the card's minimum. A drag may use this whole
/// range, so in Arrange the rack can be enlarged until one track stays
/// visible.
/// What a window keeps from the detail card for Perform's launcher: its
/// bars and titles, six slots and the compact mixer.
const LAUNCHER_KEPT_HEIGHT: f32 = 520.0;

fn detail_panel_maximum_height(window_height: f32, workspace_min: f32) -> f32 {
    (window_height - APP_CHROME_AND_GAPS_HEIGHT - workspace_min).max(DETAIL_PANEL_MIN_HEIGHT)
}

/// The tallest the detail card rests at before any drag: the window's room
/// for it, capped at the 35% composition so the workspace keeps its share.
fn detail_panel_resting_maximum_height(window_height: f32, workspace_min: f32) -> f32 {
    detail_panel_maximum_height(window_height, workspace_min)
        .min(window_height * DETAIL_PANEL_MAX_WINDOW_FRACTION)
        .max(DETAIL_PANEL_MIN_HEIGHT)
}

/// The detail card's height from the height `stored` the producer dragged,
/// if any. Until the divider is first dragged (`None`) the card rests at
/// the default, grown to an open editor's preferred height, within the 35%
/// composition; a dragged height is honoured over the whole range the
/// window allows, so the rack/piano roll can be enlarged or shrunk freely
/// even while the piano roll is open.
fn effective_detail_panel_height(
    stored: Option<f32>,
    window_height: f32,
    workspace_min: f32,
    editor_preferred_height: f32,
) -> f32 {
    match stored {
        Some(height) => height.clamp(
            DETAIL_PANEL_MIN_HEIGHT,
            detail_panel_maximum_height(window_height, workspace_min),
        ),
        None => crate::state::DETAIL_PANEL_DEFAULT_HEIGHT
            .max(editor_preferred_height)
            .clamp(
                DETAIL_PANEL_MIN_HEIGHT,
                detail_panel_resting_maximum_height(window_height, workspace_min),
            ),
    }
}

/// `height` lifted to an editor's `floor`, as far as the window's `maximum`
/// allows: the floor never raises the maximum.
fn raised_to_floor(height: f32, floor: f32, maximum: f32) -> f32 {
    height.max(floor.min(maximum))
}

fn visible_note_clip_for_track(editor: &TimelineEditorState, track_id: TrackId) -> Option<ClipId> {
    editor
        .selected_note_clip
        .filter(|(selected_track, _)| *selected_track == track_id)
        .map(|(_, clip_id)| clip_id)
        .or_else(|| {
            editor.selected_clips.iter().find_map(|selection| {
                if let ArrangementSelection::NoteClip {
                    track_id: selected_track,
                    clip_id,
                } = selection
                {
                    (*selected_track == track_id).then_some(*clip_id)
                } else {
                    None
                }
            })
        })
}

fn focused_note_clip_for_track(editor: &TimelineEditorState, track_id: TrackId) -> Option<ClipId> {
    editor
        .selected_note_clip
        .filter(|(selected_track, _)| *selected_track == track_id)
        .map(|(_, clip_id)| clip_id)
}

fn single_selected_audio_clip_for_track(
    editor: &TimelineEditorState,
    track_id: TrackId,
) -> Option<ClipId> {
    let mut selections = editor.selected_clips.iter();
    match (selections.next(), selections.next()) {
        (
            Some(ArrangementSelection::AudioClip {
                track_id: selected_track,
                clip_id,
            }),
            None,
        ) if *selected_track == track_id => Some(*clip_id),
        _ => None,
    }
}

/// Analog Drums' key names in pad order from the first drum note; keys that
/// play nothing keep their pitch name.
fn analog_drum_labels() -> Vec<String> {
    use foniq_core::track::{DRUM_RACK_BASE_NOTE, DRUM_RACK_PAD_COUNT};
    use foniq_instruments::analog_drums::Drum;
    (DRUM_RACK_BASE_NOTE..)
        .take(DRUM_RACK_PAD_COUNT)
        .map(|pitch| {
            Drum::ALL
                .into_iter()
                .find(|drum| drum.note() == pitch)
                .map_or_else(String::new, |drum| drum.name().to_string())
        })
        .collect()
}

impl App {
    // ── Detail panel (Ableton-style device chain) ──

    /// The note clip the step sequencer writes: the one the piano roll would
    /// show for the selected MIDI track.
    pub(super) fn step_sequencer_clip(
        &self,
        track_id: TrackId,
    ) -> Option<&crate::state::UiNoteClip> {
        let editor = self.state.active_timeline_editor();
        let clip_id = visible_note_clip_for_track(editor, track_id)?;
        self.state
            .active_timeline_content(track_id)?
            .note_clips
            .iter()
            .find(|clip| clip.id == clip_id)
    }

    /// Whether the clip editor is on screen: its tab, in a detail card that
    /// is not hidden. Keys never edit notes out of sight.
    pub(super) fn clip_tab_shown(&self) -> bool {
        self.state.view.detail_panel_tab == DetailPanelTab::Clip && self.detail_pane_shown()
    }

    /// Whether the rack is on screen.
    pub(super) fn rack_shown(&self) -> bool {
        self.state.view.detail_panel_tab == DetailPanelTab::Devices && self.detail_pane_shown()
    }

    fn detail_pane_shown(&self) -> bool {
        self.arrange_lower_pane() == crate::state::ArrangeLowerPane::Detail
    }

    /// The selected MIDI track that can host the piano-roll detail view.
    ///
    /// Visibility and keyboard focus intentionally share this structural
    /// gate, then resolve their clip from different selection state.
    fn piano_roll_track(&self) -> Option<TrackId> {
        if !self.clip_tab_shown() {
            return None;
        }

        let editor = self.state.active_timeline_editor();
        let track_id = editor.selected_track?;
        self.state
            .find_track(track_id)
            .is_some_and(|track| track.kind.is_midi())
            .then_some(track_id)
    }

    /// A note clip the piano roll can render. Arrangement selection may
    /// supply the clip without transferring keyboard focus into the editor.
    pub(super) fn visible_piano_roll_clip(&self) -> Option<(TrackId, ClipId)> {
        let track_id = self.piano_roll_track()?;
        let clip_id = visible_note_clip_for_track(self.state.active_timeline_editor(), track_id)?;
        Some((track_id, clip_id))
    }

    /// The explicitly opened note clip that owns editor shortcuts.
    pub(super) fn focused_piano_roll_clip(&self) -> Option<(TrackId, ClipId)> {
        let track_id = self.piano_roll_track()?;
        let clip_id = focused_note_clip_for_track(self.state.active_timeline_editor(), track_id)?;
        Some((track_id, clip_id))
    }

    /// The clip whose open editor owns the editor shortcuts: an opened
    /// note clip, or the one audio clip the audio editor shows.
    pub(super) fn focused_clip_editor(&self) -> Option<ClipId> {
        self.focused_piano_roll_clip()
            .map(|(_, clip_id)| clip_id)
            .or_else(|| {
                if !self.clip_tab_shown() {
                    return None;
                }
                let editor = self.state.active_timeline_editor();
                single_selected_audio_clip_for_track(editor, editor.selected_track?)
            })
    }

    /// Whether the open piano roll has notes selected: the arrow keys then
    /// move them, ahead of anything else that wants the arrows.
    pub(super) fn piano_roll_has_selected_notes(&self) -> bool {
        self.visible_piano_roll_clip()
            .and_then(|(track_id, clip_id)| {
                let content = self.state.active_timeline_content(track_id)?;
                content
                    .note_clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| !clip.selected_notes.is_empty())
            })
            .unwrap_or(false)
    }

    /// The open clip editor's step on the clip editor grid; quantize uses
    /// it so it matches the lines the editor draws.
    pub(super) fn clip_editor_grid(&self) -> crate::state::SnapGrid {
        self.state
            .view
            .clip_grid
            .effective_grid(self.clip_editor_pixels_per_beat())
    }

    /// The open clip editor's zoom, measured against the window's width
    /// until the producer zooms it; with no clip open the timeline's zoom
    /// stands in.
    pub(super) fn clip_editor_pixels_per_beat(&self) -> f32 {
        self.open_clip_editor_view()
            .map(|view| {
                crate::widgets::piano_roll::view_geometry(view, self.state.view.window_width)
                    .pixels_per_beat()
            })
            .unwrap_or_else(|| self.timeline_pixels_per_beat())
    }

    fn open_clip_editor_view(&self) -> Option<ClipEditorView> {
        let editor = self.state.active_timeline_editor();
        if let Some((track_id, clip_id)) = editor.selected_note_clip {
            let clip = self
                .state
                .active_timeline_content(track_id)?
                .note_clips
                .iter()
                .find(|clip| clip.id == clip_id)?;
            return Some(crate::widgets::piano_roll::framed_view(
                self.state.view.clip_editor_view(clip.id),
                clip.loop_enabled
                    .then_some((clip.loop_start_beats, clip.loop_end_beats)),
                clip.editor_beats(),
            ));
        }
        let track_id = editor.selected_track?;
        let clip_id = single_selected_audio_clip_for_track(editor, track_id)?;
        let clip = self
            .state
            .active_timeline_content(track_id)?
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)?;
        Some(audio_clip_editor_view(
            self.state.view.clip_editor_view(clip.id),
            self.state.transport.samples_per_beat(),
            clip.editor_frames(),
            clip.timeline(),
        ))
    }

    /// The Snap list for the clip editor grid, shown in each clip editor.
    pub(super) fn clip_grid_snap_list(&self) -> Element<'_, Message> {
        let grid = self.state.view.clip_grid;
        let pixels_per_beat = self.clip_editor_pixels_per_beat();
        let snap_picker = pick_list(
            grid.choices(pixels_per_beat),
            Some(grid.choice(pixels_per_beat)),
            |choice| Message::View(ViewMsg::Grid(GridTarget::Clip, GridCommand::Choose(choice))),
        )
        .width(Length::Fixed(90.0))
        .padding([3, 8])
        .text_size(11)
        .style(crate::widgets::control_style::list(th::accent()));
        let snap_label = text("Snap:").size(10).color(th::text_dim());
        row![snap_label, snap_picker]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .into()
    }

    fn midi_clip_editor_visible(&self) -> bool {
        self.visible_piano_roll_clip().is_some()
    }

    fn detail_editor_preferred_height(&self) -> f32 {
        if self.midi_clip_editor_visible() {
            return MIDI_DETAIL_PANEL_PREFERRED_HEIGHT;
        }
        let editor = self.state.active_timeline_editor();
        let audio_selected = editor.selected_track.is_some_and(|track_id| {
            single_selected_audio_clip_for_track(editor, track_id).is_some()
        });
        if audio_selected {
            AUDIO_DETAIL_PANEL_PREFERRED_HEIGHT
        } else {
            DETAIL_PANEL_MIN_HEIGHT
        }
    }

    /// The shortest the panel gets over what it shows now.
    fn detail_floor_height(&self) -> f32 {
        let editor = self.state.active_timeline_editor();
        let audio_editor_shown = self.state.view.detail_panel_tab == DetailPanelTab::Clip
            && !self.midi_clip_editor_visible()
            && editor.selected_track.is_some_and(|track_id| {
                single_selected_audio_clip_for_track(editor, track_id).is_some()
            });
        if audio_editor_shown {
            AUDIO_CLIP_PANEL_MIN_HEIGHT
        } else {
            DETAIL_PANEL_MIN_HEIGHT
        }
    }

    /// The detail panel's tabs: Mix adds its visual mixer.
    fn detail_tabs(&self) -> Element<'_, Message> {
        let tab = self.state.view.detail_panel_tab;
        let mut choices = vec![
            ("Clip", DetailPanelTab::Clip),
            ("Devices", DetailPanelTab::Devices),
            ("Step Sequencer", DetailPanelTab::Steps),
        ];
        if self.state.view.workspace == crate::state::Workspace::Mix {
            choices.push(("Visual Mix", DetailPanelTab::VisualMix));
        }
        let tabs =
            choices
                .into_iter()
                .map(|(label, choice)| crate::widgets::segment_group::Choice {
                    label,
                    shortcut: None,
                    selected: tab == choice,
                    on_press: Message::View(ViewMsg::SwitchDetailTab(choice)),
                });
        crate::widgets::help::help(
            crate::widgets::segment_group::compact_switch(tabs),
            "Clip edits the selected clip; Devices shows the track's rack; Step Sequencer writes the clip's notes step by step; Visual Mix places every channel by pan and level",
        )
    }

    /// Every channel on the visual mixer's stage: the master, drawn first so
    /// under the others where they meet, then the tracks, the groups and
    /// the returns.
    fn view_visual_mix(&self) -> Element<'_, Message> {
        let project = &self.state.project_tracks;
        let channels = std::iter::once(&project.master)
            .chain(
                project
                    .tracks
                    .iter()
                    .filter(|track| !project.is_folded_away(track.id)),
            )
            .chain(
                project
                    .buses
                    .iter()
                    .filter(|bus| bus.is_group && !project.is_folded_away(bus.id)),
            )
            .chain(crate::widgets::mixer_strip::returns(&project.buses))
            .map(|track| {
                let (left, right) = self
                    .track_meter_peaks
                    .get(&track.id)
                    .copied()
                    .unwrap_or_default();
                crate::widgets::visual_mixer::Channel {
                    id: track.id,
                    name: track.name.clone(),
                    color: th::track_color(track.color_index),
                    gain: track.gain,
                    pan: track.pan,
                    level: left.max(right),
                    selected: self.state.arrangement.selected_track == Some(track.id),
                }
            })
            .collect();
        let stage = iced::widget::canvas(crate::widgets::visual_mixer::VisualMixer {
            channels,
            pan_with: self
                .shortcuts
                .combos_for(crate::shortcuts::ShortcutAction::VisualMixPan),
            held: self.state.view.held_modifiers,
            kept: self.visual_mix_view,
        })
        .width(Length::Fill)
        .height(Length::Fill);
        column![self.detail_tabs(), stage]
            .spacing(DETAIL_HEADER_GAP)
            .height(Length::Fill)
            .into()
    }

    pub(super) fn view_detail_panel(&self) -> Element<'_, Message> {
        if self.state.view.detail_panel_tab == DetailPanelTab::VisualMix
            && self.state.view.workspace == crate::state::Workspace::Mix
        {
            return crate::widgets::shell_card::shell_card(
                container(self.view_visual_mix()).padding(detail_card_padding()),
            )
            .height(Length::Fill)
            .into();
        }
        let detail_content: Element<'_, Message> = if let Some(track) = self
            .state
            .active_timeline_editor()
            .selected_track
            .and_then(|id| self.state.find_track(id))
        {
            let track_id = track.id;
            let track_color = th::track_color(track.color_index);

            let tab_bar = row![
                self.detail_tabs(),
                text(&track.name)
                    .shaping(crate::typography::USER_TEXT_SHAPING)
                    .size(12)
                    .font(crate::typography::TRACK_TITLE)
                    .color(th::text()),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center);

            // Tab content
            let tab_content: Element<'_, Message> = match self.state.view.detail_panel_tab {
                DetailPanelTab::Clip => {
                    let is_midi = track.kind.is_midi();

                    if self.visible_piano_roll_clip().is_some() {
                        self.view_piano_roll_panel(track_id, track_color)
                    } else if is_midi {
                        self.view_midi_track_clip_placeholder(track_id, track_color)
                    } else {
                        // Find a single selected audio clip on this track
                        let audio_sel = single_selected_audio_clip_for_track(
                            self.state.active_timeline_editor(),
                            track_id,
                        );
                        if let Some(sel_cid) = audio_sel {
                            if let Some(clip) = self
                                .state
                                .active_timeline_content(track_id)
                                .and_then(|content| content.clips.iter().find(|c| c.id == sel_cid))
                            {
                                self.view_audio_clip_panel(track_id, clip, track_color)
                            } else {
                                self.view_clip_placeholder()
                            }
                        } else {
                            self.view_clip_placeholder()
                        }
                    }
                }
                // Out of Mix the visual mixer's tab shows the rack.
                DetailPanelTab::Devices | DetailPanelTab::VisualMix => {
                    self.view_device_chain(track_id, track, track_color)
                }
                DetailPanelTab::Steps => self.view_step_sequencer(track_id, track_color),
            };

            column![tab_bar, tab_content]
                .spacing(DETAIL_HEADER_GAP)
                .height(Length::Fill)
                .into()
        } else {
            let label = text("Select a track to view devices")
                .size(14)
                .color(th::text_dim());
            center(label)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };

        let height = if self.state.view.workspace == crate::state::Workspace::Mix {
            Length::Fill
        } else {
            Length::Fixed(self.effective_detail_height())
        };
        crate::widgets::shell_card::shell_card(
            container(detail_content).padding(detail_card_padding()),
        )
        .height(height)
        .into()
    }

    pub(super) fn detail_playhead_samples(&self) -> Option<u64> {
        if self.state.view.workspace == crate::state::Workspace::Perform {
            let id = self.state.perform.clip_editor.selected?;
            return self.state.perform.clip_editor.playhead_samples(
                id,
                self.state.perform.performance_position_samples,
                self.state.transport.samples_per_beat(),
            );
        }
        Some(self.state.transport.position_samples)
    }

    /// The playhead the detail panel draws, in beats; negative when none.
    pub(super) fn detail_playhead_beats(&self) -> f64 {
        self.detail_playhead_samples()
            .map(|samples| {
                samples as f64 * self.state.transport.bpm
                    / (f64::from(self.state.transport.sample_rate.max(1)) * 60.0)
            })
            .unwrap_or(-1.0)
    }

    /// The least height the workspace card keeps: one visible track in
    /// Arrange, the pad surface's room in Perform.
    fn workspace_card_min_height(&self) -> f32 {
        if self.state.view.workspace != crate::state::Workspace::Arrange {
            return WORKSPACE_MIN_HEIGHT;
        }
        // A second control bar row takes its height from the same window.
        let second_row =
            match super::views_control_bar::control_bar_rows(self.state.view.window_width) {
                super::views_control_bar::ControlBarRows::One => 0.0,
                super::views_control_bar::ControlBarRows::Two => {
                    super::views_control_bar_style::BAR_HEIGHT
                }
            };
        super::views_arrangement::ARRANGE_ONE_TRACK_VISIBLE_HEIGHT + second_row
    }

    /// Whether the detail card shows a channel's devices, whose height is
    /// fixed.
    /// Whether the panel shows the rack, or Mix's visual mixer in its place:
    /// both keep the device panel's fixed height, never dragged.
    pub(super) fn device_panel_shown(&self) -> bool {
        let tab = self.state.view.detail_panel_tab;
        if tab == DetailPanelTab::VisualMix {
            return true;
        }
        matches!(tab, DetailPanelTab::Devices | DetailPanelTab::Steps)
            && self
                .state
                .active_timeline_editor()
                .selected_track
                .is_some_and(|id| self.state.find_track(id).is_some())
    }

    /// The height the detail card takes from the workspace: none while it
    /// is hidden.
    pub(super) fn shown_detail_height(&self) -> f32 {
        if self.arrange_lower_pane() == crate::state::ArrangeLowerPane::Hidden {
            0.0
        } else {
            self.effective_detail_height()
        }
    }

    pub(super) fn effective_detail_height(&self) -> f32 {
        let window_height = self.state.view.window_height;
        let workspace_min = self.workspace_card_min_height();
        if self.device_panel_shown() {
            return crate::shell_layout::DEVICE_PANEL_HEIGHT
                .min(detail_panel_maximum_height(window_height, workspace_min));
        }
        let height = effective_detail_panel_height(
            self.state.view.detail_panel_height,
            window_height,
            workspace_min,
            self.detail_editor_preferred_height(),
        );
        let height = raised_to_floor(
            height,
            self.detail_floor_height(),
            detail_panel_maximum_height(window_height, workspace_min),
        );
        // Until it is dragged, the card leaves Perform's launcher its rows.
        let launcher = self.state.view.workspace == crate::state::Workspace::Perform;
        if launcher && self.state.view.detail_panel_height.is_none() {
            height.min((window_height - LAUNCHER_KEPT_HEIGHT).max(DETAIL_PANEL_MIN_HEIGHT))
        } else {
            height
        }
    }

    /// The height a drag on the divider asks for: the pointer's distance
    /// from the window's foot, clamped to the card's whole range. The open
    /// editor's preferred height does not pin a drag, so the rack/piano
    /// roll can be enlarged until the workspace is at its minimum — one
    /// visible track in Arrange — and shrunk below the editor's preference.
    pub(super) fn detail_panel_drag_height(&self, cursor_y: f32) -> f32 {
        let maximum = detail_panel_maximum_height(
            self.state.view.window_height,
            self.workspace_card_min_height(),
        );
        let height = crate::shell_layout::detail_height_at(cursor_y, self.state.view.window_height)
            .clamp(DETAIL_PANEL_MIN_HEIGHT, maximum);
        raised_to_floor(height, self.detail_floor_height(), maximum)
    }

    pub(super) fn view_clip_placeholder(&self) -> Element<'_, Message> {
        let label = text("Select a clip to view details")
            .size(14)
            .color(th::text_dim());
        center(label)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// The names of a drum track's keys for the piano roll: a Drum Rack pad's
    /// own name, else its sample's file name, else its pad number; the drums
    /// of Analog Drums. Empty for any other track.
    pub(super) fn drum_pad_labels(&self, track_id: TrackId) -> Vec<String> {
        let Some(track) = self.state.find_track(track_id) else {
            return Vec::new();
        };
        if crate::domains::analog_drums::is_native_analog_drums(track) {
            return analog_drum_labels();
        }
        if !crate::domains::sampler::is_native_drum_rack(track) {
            return Vec::new();
        }
        track
            .drum_rack_pads
            .iter()
            .enumerate()
            .map(|(index, pad)| {
                pad.name
                    .clone()
                    .filter(|name| !name.trim().is_empty())
                    .or_else(|| {
                        pad.source.as_ref().map(|source| {
                            let name = source.display_name();
                            std::path::Path::new(&name)
                                .file_stem()
                                .map_or(name.clone(), |stem| stem.to_string_lossy().into_owned())
                        })
                    })
                    .unwrap_or_else(|| format!("Pad {}", index + 1))
            })
            .collect()
    }
}

mod piano_roll_panel;
#[cfg(test)]
mod tests;
