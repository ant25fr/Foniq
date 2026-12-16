//! View domain: how the project is being looked at. Workspace and
//! detail-panel tabs, timeline zoom/scroll, snap grid, the
//! right-click context menu, cursor/window tracking, and inline
//! renames. Nothing in here is part of the project itself.

use foniq_core::id::{ClipId, TrackId};

use crate::state::{
    ContextMenuTarget, DetailPanelTab, GridCommand, TimelineEditorState, ViewState, Workspace,
};
use crate::timeline_geometry::TimelineViewport;
use crate::widgets::clip_editor_view::StoredClipView;

/// Messages the view domain handles.
/// The place of a context menu that opens at the pointer: resolved when the
/// click is handled (see `App::menu_at_the_pointer`).
pub const AT_POINTER: f32 = f32::NAN;

#[derive(Debug, Clone)]
pub enum ViewMsg {
    SwitchWorkspace(Workspace),
    /// Shows this bank of buses on the mixer's send rows.
    SetMixerSendBank(usize),
    /// Shows or hides the mixer under Perform's launcher.
    ToggleSessionMixer,
    /// Shows this pane under the Arrange timeline, or hides it when shown.
    ToggleArrangeLower(crate::state::ArrangeLowerPane),
    /// Show or hide the rack under Perform.
    TogglePerformRack,
    /// Shows the clip editor under Arrange, whatever the lower pane was:
    /// a double-click on a clip, as in Live.
    ShowClipEditor,
    /// Fills the screen with the window, or gives it back its frame.
    ToggleFullscreen,
    /// The window now fills the screen, or no longer does.
    FullscreenChanged(bool),
    /// Pressed on the top edge of that mixer, `height` tall.
    BeginSessionMixerResize {
        height: f32,
    },
    SwitchDetailTab(DetailPanelTab),
    /// Shows or hides the audio editor's stretch marker.
    ToggleTimestretch,
    ZoomIn,
    ZoomOut,
    ZoomAround {
        factor: f32,
        anchor_x: f32,
    },
    ZoomToFit,
    /// Frame the time selection, or the selected clips, in the lanes
    /// (Ableton's Z). The router sends an open clip editor
    /// [`ViewMsg::FrameClipEditorLoop`] instead.
    ZoomToSelection,
    /// Return to the view from before the last zoom to selection
    /// (Ableton's X), or [`ViewMsg::ClipEditorZoomBack`] for an open clip
    /// editor.
    ZoomBack,
    ScrollArrangement(f64),
    /// Jump straight to a zoom and scroll, as a ruler drag does.
    SetViewport(TimelineViewport),
    /// The producer zoomed or scrolled the clip editor showing this clip.
    SetClipEditorView {
        clip_id: ClipId,
        viewport: TimelineViewport,
    },
    /// Frame the loop in the clip editor showing this clip.
    FrameClipEditorLoop(ClipId),
    /// Return that clip editor to its view from before it framed the loop.
    ClipEditorZoomBack(ClipId),
    Grid(GridTarget, GridCommand),
    BeginDetailPanelResize,
    ResizeDetailPanel(f32),
    EndDetailPanelResize,
    CursorMoved(f32, f32),
    WindowResized(f32, f32),
    MouseReleased,
    /// `x` and `y` are [`AT_POINTER`] for a menu that opens where the pointer
    /// is when the click is handled.
    ShowContextMenu {
        x: f32,
        y: f32,
        target: ContextMenuTarget,
    },
    ToggleEditMenu,
    StartEditingTrackName {
        track_id: TrackId,
        name: String,
    },
    StartEditingClipName(TrackId, ClipId),
    StartEditingTakeLane {
        track_id: TrackId,
        lane: u32,
        name: String,
    },
    StartEditingSceneName {
        row: u32,
        name: String,
    },
    /// A press on a scene's name; a second one soon after renames it.
    SceneNamePressed {
        row: u32,
        name: String,
    },
    EditNameText(String),
    FinishEditing,
    CancelEditing,
    TrackHeaderHovered {
        track_id: TrackId,
        hovered: bool,
    },
}

impl ViewMsg {
    /// Zooms or scrolls `viewport`, a timeline `viewport_width` wide over
    /// `total_beats`, the one way Arrange and the Section editor navigate.
    /// False, leaving it alone, for any other message.
    pub fn navigate(
        &self,
        viewport: &mut TimelineViewport,
        total_beats: f64,
        viewport_width: f32,
    ) -> bool {
        let centre = viewport_width / 2.0;
        match *self {
            ViewMsg::ZoomIn => viewport.zoom_around(
                TimelineViewport::ZOOM_STEP,
                centre,
                total_beats,
                viewport_width,
            ),
            ViewMsg::ZoomOut => viewport.zoom_around(
                1.0 / TimelineViewport::ZOOM_STEP,
                centre,
                total_beats,
                viewport_width,
            ),
            ViewMsg::ZoomAround { factor, anchor_x } => {
                viewport.zoom_around(factor, anchor_x, total_beats, viewport_width);
            }
            ViewMsg::ScrollArrangement(delta) => {
                viewport.scroll_by(delta, total_beats, viewport_width);
            }
            ViewMsg::SetViewport(target) => {
                *viewport = TimelineViewport::new(
                    TimelineViewport::clamp_zoom(target.zoom_level),
                    target.scroll_offset_beats,
                );
                viewport.clamp(total_beats, viewport_width);
            }
            _ => return false,
        }
        true
    }
}

/// The least and most a drag makes Perform's mixer.
const SESSION_MIXER_HEIGHTS: (f32, f32) = (116.0, 480.0);

/// How soon a second press on a scene's name renames it.
const SCENE_DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(300);

/// Which editor's grid a [`ViewMsg::Grid`] edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridTarget {
    /// Arrange and Section timelines.
    Arrange,
    /// Piano roll and audio clip editor.
    Clip,
}

/// A committed inline rename, for the router to replay through the
/// arrangement domain.
#[derive(Debug, Clone, PartialEq)]
pub enum RenameRequest {
    Track(TrackId, String),
    Clip(TrackId, ClipId, String),
    /// A launcher scene, by its row; an empty name clears it.
    Scene(u32, String),
    TakeLane(TrackId, u32, String),
}

/// Read-only cross-domain facts for view updates.
#[derive(Debug, Clone, Copy, Default)]
pub struct ViewCtx {
    /// Padded arrangement length in beats (scroll clamp).
    pub total_beats: f64,
    /// Where the song's last clip ends, in beats (zoom-to-fit).
    pub song_beats: f64,
    /// Width of the Arrange clip lanes, which fit and zoom to selection
    /// frame into.
    pub lane_width: f32,
    /// Converts audio clip positions for zoom to selection.
    pub samples_per_beat: f64,
}

/// Cross-domain effects requested by a view update.
#[derive(Debug, Default, PartialEq)]
pub struct ViewAction {
    /// Right-clicking a clip also selects it (arrangement owns
    /// selection): (track, clip, is_note_clip).
    pub select_clip: Option<(TrackId, ClipId, bool)>,
    /// An inline rename was committed.
    pub rename: Option<RenameRequest>,
    /// A mouse release ends any clip-resize drag.
    pub end_drag_resize: bool,
    /// Cancelling an edit also dismisses the device context menu.
    pub close_device_menu: bool,
    /// A global view preference changed and should be persisted.
    pub persist_settings: bool,
    /// The window should leave or enter full screen, whichever it is not in.
    pub toggle_fullscreen: bool,
}

impl ViewState {
    pub fn update(
        &mut self,
        msg: ViewMsg,
        timeline: &TimelineEditorState,
        ctx: ViewCtx,
    ) -> ViewAction {
        let mut action = ViewAction::default();
        match msg {
            ViewMsg::SwitchWorkspace(ws) => {
                self.workspace = ws;
                // The visual mixer is Mix's: elsewhere the rack takes its tab.
                if ws != crate::state::Workspace::Mix
                    && self.detail_panel_tab == crate::state::DetailPanelTab::VisualMix
                {
                    self.detail_panel_tab = crate::state::DetailPanelTab::Devices;
                }
            }
            ViewMsg::SwitchDetailTab(tab) => {
                self.detail_panel_tab = tab;
            }
            ViewMsg::SetMixerSendBank(bank) => self.mixer_send_bank = bank,
            ViewMsg::ToggleArrangeLower(pane) => {
                self.arrange_lower = self.arrange_lower.toggled(pane);
                action.persist_settings = true;
            }
            // The app reads the window's mode before changing it, so a
            // full screen left through the system is not toggled twice.
            ViewMsg::ToggleFullscreen => action.toggle_fullscreen = true,
            ViewMsg::ShowClipEditor => {
                self.detail_panel_tab = DetailPanelTab::Clip;
                if self.workspace == Workspace::Perform {
                    if self.perform_rack_hidden {
                        self.perform_rack_hidden = false;
                        action.persist_settings = true;
                    }
                } else if self.arrange_lower != crate::state::ArrangeLowerPane::Detail {
                    self.arrange_lower = crate::state::ArrangeLowerPane::Detail;
                    action.persist_settings = true;
                }
            }
            ViewMsg::FullscreenChanged(on) => self.fullscreen = on,
            ViewMsg::TogglePerformRack => {
                self.perform_rack_hidden = !self.perform_rack_hidden;
                action.persist_settings = true;
            }
            ViewMsg::ToggleSessionMixer => {
                self.session_mixer_hidden = !self.session_mixer_hidden;
                action.persist_settings = true;
            }
            ViewMsg::BeginSessionMixerResize { height } => {
                self.session_mixer_resize = Some((self.cursor_y, height));
            }
            ViewMsg::ZoomIn
            | ViewMsg::ZoomOut
            | ViewMsg::ZoomAround { .. }
            | ViewMsg::ScrollArrangement(_)
            | ViewMsg::SetViewport(_) => {
                // The producer's own view is not framed over again.
                self.frame_song_on_resize = false;
                msg.navigate(&mut self.viewport, ctx.total_beats, ctx.lane_width);
            }
            ViewMsg::ZoomToFit => {
                let song_end = if ctx.song_beats > 0.0 {
                    ctx.song_beats
                } else {
                    ctx.total_beats
                };
                if song_end > 0.0 {
                    self.viewport.frame(0.0, song_end, ctx.lane_width);
                }
            }
            ViewMsg::ZoomToSelection => {
                if let Some((start, end)) = timeline.selection_span_beats(ctx.samples_per_beat) {
                    self.zoom_before_selection = Some(self.viewport);
                    self.viewport.frame(start, end, ctx.lane_width);
                }
            }
            ViewMsg::ZoomBack => {
                if let Some(previous) = self.zoom_before_selection.take() {
                    self.viewport = previous;
                    self.viewport.clamp(ctx.total_beats, ctx.lane_width);
                }
            }
            ViewMsg::SetClipEditorView { clip_id, viewport } => {
                self.stored_clip_editor_view = Some((clip_id, StoredClipView::Viewport(viewport)));
            }
            ViewMsg::FrameClipEditorLoop(clip_id) => {
                self.clip_view_before_loop = Some((clip_id, self.clip_editor_view(clip_id)));
                self.stored_clip_editor_view = Some((clip_id, StoredClipView::Loop));
            }
            ViewMsg::ClipEditorZoomBack(clip_id) => {
                if let Some((_, before)) = self
                    .clip_view_before_loop
                    .take_if(|(framed, _)| *framed == clip_id)
                {
                    self.stored_clip_editor_view = before.map(|view| (clip_id, view));
                }
            }
            ViewMsg::Grid(target, command) => {
                match target {
                    GridTarget::Arrange => &mut self.arrange_grid,
                    GridTarget::Clip => &mut self.clip_grid,
                }
                .apply(command);
                action.persist_settings = true;
            }
            ViewMsg::BeginDetailPanelResize => {
                self.detail_panel_resize_active = true;
            }
            ViewMsg::ResizeDetailPanel(height) => {
                if self.detail_panel_resize_active {
                    if self.workspace == Workspace::Mix {
                        self.mix_detail_panel_height = Some(height);
                    } else {
                        self.detail_panel_height = Some(height);
                    }
                }
            }
            ViewMsg::EndDetailPanelResize => {
                if self.detail_panel_resize_active {
                    self.detail_panel_resize_active = false;
                    action.persist_settings = true;
                }
            }
            ViewMsg::CursorMoved(x, y) => {
                if let Some((from, height)) = self.session_mixer_resize {
                    // The edge goes up as the mixer grows.
                    let (least, most) = SESSION_MIXER_HEIGHTS;
                    let to = (height + from - y).clamp(least, most);
                    self.session_mixer_height = Some(to);
                }
                self.cursor_x = x;
                self.cursor_y = y;
            }
            ViewMsg::WindowResized(w, h) => {
                self.window_width = w;
                self.window_height = h;
                self.window_size_reported = true;
            }
            ViewMsg::MouseReleased => {
                self.dragged_scene = None;
                if self.session_mixer_resize.take().is_some() {
                    action.persist_settings = true;
                }
                action.end_drag_resize = true;
            }
            ViewMsg::ShowContextMenu { x, y, target } => {
                // Also select the clip if targeting one; the router
                // applies this to the arrangement slice.
                if let ContextMenuTarget::Clip {
                    track_id,
                    clip_id,
                    is_note_clip,
                } = &target
                {
                    action.select_clip = Some((*track_id, *clip_id, *is_note_clip));
                }
                // Asked "at the pointer" and not resolved on the way: where
                // the pointer is now.
                let (x, y) = if x.is_finite() && y.is_finite() {
                    (x, y)
                } else {
                    (self.cursor_x, self.cursor_y)
                };
                self.context_menu = Some(crate::state::ContextMenu { x, y, target });
            }
            ViewMsg::ToggleTimestretch => {
                self.timestretch = !self.timestretch;
            }
            ViewMsg::ToggleEditMenu => {
                self.edit_menu_open = !self.edit_menu_open;
            }
            ViewMsg::StartEditingTrackName { track_id, name } => {
                self.close_name_fields();
                self.edit_name_text = name;
                self.editing_track_name = Some(track_id);
                self.editing_clip_name = None;
                self.editing_scene = None;
            }
            ViewMsg::SceneNamePressed { row, name } => {
                self.dragged_scene = Some(row);
                let now = std::time::Instant::now();
                let again = self.last_scene_press.take().is_some_and(|(last, at)| {
                    last == row && now.duration_since(at) < SCENE_DOUBLE_CLICK
                });
                if again {
                    self.close_name_fields();
                    self.edit_name_text = name;
                    self.editing_scene = Some(row);
                    self.dragged_scene = None;
                    self.editing_track_name = None;
                    self.editing_clip_name = None;
                } else {
                    self.last_scene_press = Some((row, now));
                }
            }
            ViewMsg::StartEditingSceneName { row, name } => {
                self.close_name_fields();
                self.edit_name_text = name;
                self.editing_scene = Some(row);
                self.editing_track_name = None;
                self.editing_clip_name = None;
            }
            ViewMsg::StartEditingTakeLane {
                track_id,
                lane,
                name,
            } => {
                self.edit_name_text = name;
                self.editing_take_lane = Some((track_id, lane));
                self.editing_track_name = None;
                self.editing_clip_name = None;
                self.editing_scene = None;
            }
            ViewMsg::StartEditingClipName(track_id, clip_id) => {
                let name = timeline.get(track_id).and_then(|t| {
                    t.clips
                        .iter()
                        .find(|c| c.id == clip_id)
                        .map(|c| c.name.clone())
                        .or_else(|| {
                            t.note_clips
                                .iter()
                                .find(|c| c.id == clip_id)
                                .map(|c| c.name.clone())
                        })
                });
                if let Some(name) = name {
                    self.close_name_fields();
                    self.edit_name_text = name;
                    self.editing_clip_name = Some((track_id, clip_id));
                    self.editing_track_name = None;
                    self.editing_scene = None;
                }
            }
            ViewMsg::EditNameText(t) => {
                self.edit_name_text = t;
            }
            ViewMsg::FinishEditing => {
                // A name of spaces alone would leave nothing to read or click.
                let new_name = self.edit_name_text.trim().to_string();
                if let Some((track_id, lane)) = self.editing_take_lane.take() {
                    action.rename = Some(RenameRequest::TakeLane(track_id, lane, new_name));
                    return action;
                }
                if let Some(row) = self.editing_scene.take() {
                    action.rename = Some(RenameRequest::Scene(row, new_name));
                    return action;
                }
                if let Some(track_id) = self.editing_track_name.take() {
                    if !new_name.is_empty() {
                        action.rename = Some(RenameRequest::Track(track_id, new_name));
                        return action;
                    }
                }
                if let Some((track_id, clip_id)) = self.editing_clip_name.take() {
                    if !new_name.is_empty() {
                        action.rename = Some(RenameRequest::Clip(track_id, clip_id, new_name));
                        return action;
                    }
                }
            }
            ViewMsg::CancelEditing => {
                self.editing_take_lane = None;
                self.editing_track_name = None;
                self.editing_clip_name = None;
                self.editing_scene = None;
                self.edit_name_text.clear();
                action.close_device_menu = true;
            }
            ViewMsg::TrackHeaderHovered { track_id, hovered } => {
                if hovered {
                    self.hovered_track_header = Some(track_id);
                } else if self.hovered_track_header == Some(track_id) {
                    self.hovered_track_header = None;
                }
            }
        }
        action
    }
}

impl ViewState {
    /// One name is typed at a time: a field left open would take the next
    /// one's text on Enter.
    fn close_name_fields(&mut self) {
        self.editing_take_lane = None;
        self.editing_track_name = None;
        self.editing_clip_name = None;
        self.editing_scene = None;
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
