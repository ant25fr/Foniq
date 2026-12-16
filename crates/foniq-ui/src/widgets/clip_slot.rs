//! The launcher's slots, one line each as in a session view: a launch button,
//! the Clip filled with its colour, and the actions under the pointer. Their
//! thumbnails share the clip editor's loop geometry and cached audio peaks.

use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme};

use crate::domains::perform::LauncherClip;
use crate::icons;
use crate::message::Message;
use crate::theme as th;
use crate::typography::{PERFORM_LABEL, PERFORM_TECH};

pub struct ClipSlot<'a> {
    pub clip: Option<&'a LauncherClip>,
    pub cell: (foniq_core::id::TrackId, u32),
    /// The clip being dragged across the launcher, from any cell.
    pub drag_source: Option<foniq_core::id::ClipId>,
    pub empty_action: Message,
    pub color: Color,
    pub key: &'a str,
    pub selected: bool,
    pub recording: bool,
    pub audio_recording: Option<ClipRecordingWaveform>,
    pub playing: bool,
    /// Playing, or queued to: its button then stops it.
    pub triggered: bool,
    pub looping: bool,
    pub progress: Option<f32>,
    pub queued: bool,
}

pub struct ClipRecordingWaveform {
    pub preview: crate::domains::audio_recording::AudioRecordingPreview,
    pub offset: u64,
    pub loop_length: Option<u64>,
}

#[derive(Default)]
pub struct ClipSlotState {
    cache: canvas::Cache,
    double_click: crate::widgets::double_click::DoubleClick,
    fingerprint: Cell<u64>,
    source: RefCell<Option<Arc<crate::state::ArrangementTimeline>>>,
    press: Option<Point>,
    dragging: bool,
    modifiers: iced::keyboard::Modifiers,
    /// The control under the pointer, whose help the status bar shows.
    hovered: Option<Control>,
}

#[path = "clip_slot_layout.rs"]
mod layout;
pub(crate) use layout::*;


impl ClipSlot<'_> {
    /// What pressing `control` asks for.
    fn control_message(&self, control: Control) -> Message {
        use crate::domains::perform::clip_record::ClipRecordMsg;
        use crate::domains::perform::{ClipMsg, PerformMsg};
        let (track_id, row) = self.cell;
        let record = PerformMsg::ClipRecord(ClipRecordMsg::Slot(track_id, row));
        Message::Perform(match (control, self.clip) {
            (Control::Record, _) => record,
            (Control::Launch, Some(clip)) => PerformMsg::Clips(ClipMsg::Toggle(clip.id)),
            (Control::Loop, Some(clip)) => PerformMsg::Clips(ClipMsg::ToggleLoop(clip.id)),
            (Control::Delete, Some(clip)) => PerformMsg::Clips(ClipMsg::Delete(clip.id)),
            (_, None) => PerformMsg::Clips(ClipMsg::StopTrack(track_id)),
        })
    }
}

impl canvas::Program<Message> for ClipSlot<'_> {
    type State = ClipSlotState;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        use crate::domains::perform::{ClipMsg, PerformMsg};
        match event {
            canvas::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) => {
                state.modifiers = modifiers;
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let (Some(clip), Some(press)) = (self.clip, state.press) {
                    if !state.dragging && press.distance(position) > DRAG_START {
                        state.dragging = true;
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::Perform(PerformMsg::Clips(ClipMsg::BeginDrag(
                                clip.id,
                            )))),
                        );
                    }
                }
                // The help of the control under the pointer, said once as it
                // comes and once as it goes.
                let has_clip = self.clip.is_some();
                let under = cursor
                    .position_in(bounds)
                    .and_then(|point| control_at(point.x, bounds.width, has_clip));
                let before = std::mem::replace(&mut state.hovered, under);
                let message = match (under, before) {
                    (Some(control), _) if under != before => {
                        Some(Message::ShowHelp(control.help(has_clip).into()))
                    }
                    (None, Some(control)) => Some(Message::HideHelp(control.help(has_clip).into())),
                    _ => None,
                };
                if message.is_some() {
                    return (canvas::event::Status::Ignored, message);
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.press = None;
                // Ignored, so the cell's button under this canvas still
                // sees its own release and resets.
                if std::mem::take(&mut state.dragging) {
                    return (
                        canvas::event::Status::Ignored,
                        Some(Message::Perform(PerformMsg::Clips(ClipMsg::EndDrag))),
                    );
                }
                if let Some(source) = self.drag_source.filter(|_| cursor.is_over(bounds)) {
                    if self.clip.is_none_or(|clip| clip.id != source) {
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::Perform(PerformMsg::Clips(ClipMsg::Drop {
                                clip: source,
                                track_id: self.cell.0,
                                row: self.cell.1,
                                copy: crate::app::command_held(
                                    state.modifiers,
                                    crate::app::ON_MACOS,
                                ),
                            }))),
                        );
                    }
                }
            }
            _ => {}
        }
        if matches!(
            event,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) {
            if let Some(point) = cursor.position_in(bounds) {
                if let Some(control) = control_at(point.x, bounds.width, self.clip.is_some()) {
                    state.double_click.clear();
                    return (
                        canvas::event::Status::Captured,
                        Some(self.control_message(control)),
                    );
                }
                if self.clip.is_some() {
                    state.press = cursor.position();
                }
                if state.double_click.press(
                    std::time::Instant::now(),
                    point,
                    std::time::Duration::from_millis(300),
                    Some(5.0),
                ) {
                    state.double_click.clear();
                    return (
                        canvas::event::Status::Captured,
                        Some(self.clip.map_or_else(
                            || self.empty_action.clone(),
                            |clip| {
                                Message::View(crate::domains::view::ViewMsg::StartEditingClipName(
                                    clip.track_id,
                                    clip.id,
                                ))
                            },
                        )),
                    );
                }
            }
        }

        (canvas::event::Status::Ignored, None)
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let hovered = cursor.is_over(bounds);
        let drop_target = hovered
            && self
                .drag_source
                .is_some_and(|source| self.clip.is_none_or(|clip| clip.id != source));
        let mut hash = DefaultHasher::new();
        self.clip
            .map(|c| Arc::as_ptr(&c.timeline) as usize)
            .hash(&mut hash);
        self.key.hash(&mut hash);
        (
            self.selected,
            self.recording,
            self.playing,
            self.triggered,
            self.looping,
            self.queued,
            hovered,
            drop_target,
            th::epoch(),
        )
            .hash(&mut hash);
        for component in [self.color.r, self.color.g, self.color.b, self.color.a] {
            component.to_bits().hash(&mut hash);
        }
        let fingerprint = hash.finish();
        if state.fingerprint.replace(fingerprint) != fingerprint {
            state.cache.clear();
            // Retaining the source forces edits through copy-on-write and prevents
            // an allocator-reused address from keeping stale thumbnail geometry.
            *state.source.borrow_mut() = self.clip.map(|clip| Arc::clone(&clip.timeline));
        }
        let mut geometry = vec![state.cache.draw(renderer, bounds.size(), |frame| {
            let w = frame.width();
            let h = frame.height();
            if w < 8.0 || h < 8.0 {
                return;
            }
            let size = Size::new(w, h);
            let attention = if self.selected {
                Attention::Selected
            } else if hovered {
                Attention::Hovered
            } else {
                Attention::Idle
            };
            let tile = tile(size);
            let tile_path = rounded(tile, TILE_RADIUS);
            let drop_ring = |frame: &mut canvas::Frame| {
                frame.fill(&tile_path, th::with_alpha(th::accent(), 0.08));
                frame.stroke(
                    &ring_path(tile, 1.5),
                    canvas::Stroke::default()
                        .with_color(th::accent())
                        .with_width(1.5),
                );
            };
            let middle = h / 2.0;
            let mark = Point::new(LAUNCH_W / 2.0 + TILE_INSET, middle);
            // The actions and the key share the slot's right end.
            let controls = |frame: &mut canvas::Frame, ink: Color| {
                if hovered && !drop_target {
                    let actions = actions(self.clip.is_some());
                    let from = w - TILE_INSET - actions.len() as f32 * ACTION_W;
                    for (index, control) in actions.iter().enumerate() {
                        let icon = match control {
                            Control::Record if self.recording => icons::STOP,
                            Control::Record => icons::CIRCLE,
                            Control::Loop if self.looping => icons::REPEAT,
                            Control::Loop => icons::SKIP_FORWARD,
                            Control::Delete => icons::X,
                            Control::Launch => continue,
                        };
                        let x = from + index as f32 * ACTION_W;
                        glyph(
                            frame,
                            icon,
                            Point::new(x + ACTION_W / 2.0, middle),
                            11.0,
                            if *control == Control::Record {
                                th::danger()
                            } else {
                                ink
                            },
                        );
                    }
                } else if !self.key.is_empty() {
                    label(
                        frame,
                        self.key,
                        w - 13.0,
                        middle - 6.0,
                        10.0,
                        th::with_alpha(ink, 0.7),
                        true,
                    );
                }
            };
            let Some(slot) = self.clip else {
                frame.fill(&tile_path, th::field());
                if drop_target {
                    drop_ring(frame);
                } else if let Some(colour) = ring(attention, false) {
                    frame.stroke(
                        &ring_path(tile, 1.0),
                        canvas::Stroke::default().with_color(colour).with_width(1.0),
                    );
                }
                if self.recording {
                    launch_mark(frame, mark, false, th::danger());
                    label(
                        frame,
                        "Recording",
                        LAUNCH_W + 4.0,
                        middle - 7.0,
                        TITLE_SIZE,
                        th::danger(),
                        false,
                    );
                } else {
                    launch_mark(frame, mark, false, th::text_muted());
                }
                controls(frame, th::text_dim());
                return;
            };
            let ink = if self.recording {
                th::danger()
            } else {
                self.color
            };
            frame.fill(&tile_path, th::field());
            let body = body(size);
            frame.fill(&rounded(body, TILE_RADIUS), clip_fill(ink, hovered));
            launch_mark(
                frame,
                mark,
                !(self.triggered && hovered),
                if self.recording {
                    th::danger()
                } else if self.playing {
                    th::meter_green()
                } else if self.triggered {
                    th::text()
                } else {
                    ink
                },
            );
            // The content shows faintly beside the name.
            let plot = thumbnail_plot(size);
            let shade = th::with_alpha(th::cap_ink(), 0.30);
            if let Some(content) = slot.timeline.get(slot.track_id) {
                if let Some(clip) = content.note_clips.first() {
                    let duration = clip.duration_beats;
                    if duration.is_finite() && duration > 0.0 {
                        let rows =
                            crate::note_rows::NoteRows::of(clip.notes.iter().map(|n| n.pitch));
                        for note in &clip.notes {
                            if !note.duration_beats.is_finite() || note.duration_beats <= 0.0 {
                                continue;
                            }
                            // Loop occurrences come from the same source as the piano-roll
                            // timeline. A dense loop cannot paint more than one onset per
                            // thumbnail pixel.
                            for start in preview_onsets(
                                clip.timeline(),
                                note.start_beat,
                                plot.width.ceil() as usize,
                            ) {
                                let width = (note.duration_beats.min(duration - start) / duration)
                                    as f32
                                    * plot.width;
                                let x = plot.x + (start / duration) as f32 * plot.width;
                                let y = plot.y + rows.depth(note.pitch) * (plot.height - 2.0);
                                frame.fill_rectangle(
                                    Point::new(x, y),
                                    Size::new(
                                        width.max(2.0).min(plot.x + plot.width - x),
                                        rows.note_height(plot.height).min(3.0),
                                    ),
                                    shade,
                                );
                            }
                        }
                    }
                } else if let Some(clip) = content.clips.first() {
                    let peaks = crate::widgets::timeline::compute_clip_peaks(clip);
                    let columns = plot.width.floor().max(1.0) as usize;
                    let mid = plot.y + plot.height / 2.0;
                    for x in 0..columns {
                        let first = x * peaks.len() / columns;
                        let end = ((x + 1) * peaks.len()).div_ceil(columns).min(peaks.len());
                        let (low, high) = peaks[first..end]
                            .iter()
                            .fold((0.0f32, 0.0f32), |(low, high), &(a, b)| {
                                (low.min(a), high.max(b))
                            });
                        let top = mid - high.clamp(-1.0, 1.0) * plot.height * 0.5;
                        let bottom = mid - low.clamp(-1.0, 1.0) * plot.height * 0.5;
                        frame.fill_rectangle(
                            Point::new(plot.x + x as f32, top),
                            Size::new(1.0, (bottom - top).max(1.0)),
                            shade,
                        );
                    }
                }
            }
            if drop_target {
                drop_ring(frame);
            } else if let Some(colour) = ring(attention, true) {
                // A dark line inside keeps the ring clear of the Clip's colour.
                frame.stroke(
                    &ring_path(tile, 3.0),
                    canvas::Stroke::default()
                        .with_color(th::cap_ink())
                        .with_width(3.0),
                );
                frame.stroke(
                    &ring_path(tile, 1.5),
                    canvas::Stroke::default().with_color(colour).with_width(1.5),
                );
            }
            let end_room = if hovered {
                actions(true).len() as f32 * ACTION_W
            } else if self.key.is_empty() {
                0.0
            } else {
                14.0
            };
            if hovered {
                // The actions need a plain ground over the name and content.
                frame.fill_rectangle(
                    Point::new(w - TILE_INSET - end_room, body.y),
                    Size::new(end_room, body.height),
                    th::field(),
                );
            }
            let missing = slot.timeline.get(slot.track_id).is_none();
            label(
                frame,
                &crate::typography::fit(
                    match (missing, self.recording) {
                        (true, true) => "Recording audio",
                        (true, false) => "Media unavailable",
                        (false, _) => slot.name(),
                    },
                    // The name gives way to the actions, and to the content.
                    (body.width - end_room - 8.0).min(body.width * NAME_SHARE - 4.0),
                    TITLE_SIZE,
                    PERFORM_LABEL,
                ),
                body.x + 4.0,
                middle - 7.0,
                TITLE_SIZE,
                th::cap_ink(),
                false,
            );
            controls(frame, if hovered { th::text() } else { th::cap_ink() });
        })];
        if let Some(recording) = &self.audio_recording {
            let preview = &recording.preview;
            let elapsed = preview.duration.saturating_sub(recording.offset);
            let duration = recording.loop_length.unwrap_or(elapsed).max(1);
            let plot = thumbnail_plot(bounds.size());
            let width = plot.width as usize;
            let height = plot.height;
            let mut overlay = canvas::Frame::new(renderer, bounds.size());
            overlay.fill_rectangle(plot.position(), plot.size(), th::field());
            for x in 0..width {
                let local = x as u64 * duration / width as u64;
                let pass = elapsed.saturating_sub(local + 1) / duration;
                let sample = local + pass * duration;
                if sample >= elapsed {
                    continue;
                }
                let index = (recording.offset + sample) as usize / preview.frames_per_peak;
                if let Some(&(low, high)) = preview.peaks.get(index) {
                    let top = plot.y + height * (0.5 - high.clamp(-1.0, 1.0) * 0.48);
                    let bottom = plot.y + height * (0.5 - low.clamp(-1.0, 1.0) * 0.48);
                    overlay.fill_rectangle(
                        Point::new(plot.x + x as f32, top),
                        Size::new(1.0, (bottom - top).max(1.0)),
                        self.color,
                    );
                }
            }
            geometry.push(overlay.into_geometry());
        }
        if self.progress.is_some() || self.queued {
            let mut overlay = canvas::Frame::new(renderer, bounds.size());
            if let Some(progress) = self.progress {
                let line = progress_line(body(bounds.size()), progress);
                overlay.fill_rectangle(line.position(), line.size(), th::text());
            }
            if self.queued {
                // An outlined launch button: the Clip waits for its boundary.
                let tile = tile(bounds.size());
                overlay.stroke(
                    &ring_path(
                        Rectangle {
                            width: LAUNCH_W - TILE_INSET - 1.0,
                            ..tile
                        },
                        1.5,
                    ),
                    canvas::Stroke::default()
                        .with_color(th::text())
                        .with_width(1.5),
                );
            }
            geometry.push(overlay.into_geometry());
        }
        geometry
    }

    fn mouse_interaction(
        &self,
        _: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match cursor.position_in(bounds) {
            Some(point) if control_at(point.x, bounds.width, self.clip.is_some()).is_some() => {
                mouse::Interaction::Pointer
            }
            _ => mouse::Interaction::default(),
        }
    }
}

/// The height of a launcher column's title bar.
pub(crate) const TRACK_TITLE_HEIGHT: f32 = 22.0;

/// A column's title bar in its track's colour: a click selects the track, a
/// second renames it, and a right click opens its menu.
pub struct LauncherTrackName<'a> {
    pub track_id: foniq_core::id::TrackId,
    pub name: &'a str,
    pub color: Color,
    pub selected: bool,
}

impl canvas::Program<Message> for LauncherTrackName<'_> {
    type State = crate::widgets::double_click::DoubleClick;
    fn draw(
        &self,
        _: &Self::State,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let tile = tile(bounds.size());
        frame.fill(&rounded(tile, TILE_RADIUS), self.color);
        if self.selected {
            frame.fill_rectangle(
                Point::new(tile.x, tile.y + tile.height - 3.0),
                Size::new(tile.width, 3.0),
                th::text(),
            );
        }
        label(
            &mut frame,
            &crate::typography::fit(self.name, tile.width - 10.0, 12.0, PERFORM_LABEL),
            tile.x + 5.0,
            bounds.height / 2.0 - 8.0,
            12.0,
            th::cap_ink(),
            false,
        );
        vec![frame.into_geometry()]
    }
    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        if let canvas::Event::Mouse(mouse::Event::ButtonPressed(button)) = event {
            let Some(point) = cursor.position_in(bounds) else {
                return (canvas::event::Status::Ignored, None);
            };
            if button == mouse::Button::Right {
                let at = cursor.position().unwrap_or(point);
                return (
                    canvas::event::Status::Captured,
                    Some(Message::View(
                        crate::domains::view::ViewMsg::ShowContextMenu {
                            x: at.x,
                            y: at.y,
                            target: crate::state::ContextMenuTarget::TrackHeader {
                                track_id: self.track_id,
                            },
                        },
                    )),
                );
            }
            if button == mouse::Button::Left {
                if state.press(
                    std::time::Instant::now(),
                    point,
                    std::time::Duration::from_millis(300),
                    Some(5.0),
                ) {
                    state.clear();
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::View(
                            crate::domains::view::ViewMsg::StartEditingTrackName {
                                track_id: self.track_id,
                                name: self.name.into(),
                            },
                        )),
                    );
                }
                return (
                    canvas::event::Status::Captured,
                    Some(Message::select_track(self.track_id)),
                );
            }
        }
        (canvas::event::Status::Ignored, None)
    }
    fn mouse_interaction(
        &self,
        _: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
#[path = "clip_slot_tests.rs"]
mod tests;

#[cfg(test)]
mod name_tests {
    use super::*;
    use iced::widget::canvas::Program;
    #[test]
    fn a_track_name_needs_two_clicks_to_start_editing() {
        let track_id = foniq_core::id::TrackId::new();
        let name = LauncherTrackName {
            track_id,
            name: "Bass",
            color: Color::WHITE,
            selected: false,
        };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(120.0, 20.0));
        let cursor = mouse::Cursor::Available(Point::new(10.0, 10.0));
        let mut state = Default::default();
        let click = || canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        assert!(matches!(
            name.update(&mut state, click(), bounds, cursor).1,
            Some(message)
                if format!("{message:?}") == format!("{:?}", Message::select_track(track_id))
        ));
        assert!(
            matches!(name.update(&mut state, click(), bounds, cursor).1, Some(Message::View(crate::domains::view::ViewMsg::StartEditingTrackName { track_id: id, .. })) if id == track_id)
        );
    }
}

#[cfg(test)]
mod empty_cell_tests {
    use super::*;
    use crate::domains::perform::{ClipMsg, PerformMsg};
    use iced::widget::canvas::Program;

    #[test]
    fn empty_cell_creation_requires_a_double_click() {
        let track = foniq_core::id::TrackId::new();
        let slot = ClipSlot {
            clip: None,
            cell: (track, 2),
            drag_source: None,
            empty_action: Message::Perform(PerformMsg::Clips(ClipMsg::CreateMidi {
                track_id: track,
                row: 2,
            })),
            color: Color::WHITE,
            key: "A",
            selected: false,
            recording: false,
            audio_recording: None,
            playing: false,
            progress: None,
            queued: false,
            triggered: false,
            looping: false,
        };
        let mut state = ClipSlotState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(150.0, SLOT_HEIGHT));
        let cursor = mouse::Cursor::Available(Point::new(70.0, 12.0));
        let press = canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let (status, message) = slot.update(&mut state, press.clone(), bounds, cursor);
        assert_eq!(status, canvas::event::Status::Ignored);
        assert!(message.is_none());
        let (status, message) = slot.update(&mut state, press, bounds, cursor);
        assert_eq!(status, canvas::event::Status::Captured);
        assert!(
            matches!(message, Some(Message::Perform(PerformMsg::Clips(ClipMsg::CreateMidi {track_id, row: 2}))) if track_id == track)
        );
    }
}

#[cfg(test)]
mod drag_tests {
    use super::*;
    use crate::domains::perform::{ClipMsg, PerformMsg};
    use foniq_core::id::{ClipId, TrackId};
    use iced::widget::canvas::Program;

    fn slot(
        clip: Option<&LauncherClip>,
        cell: (TrackId, u32),
        drag_source: Option<ClipId>,
    ) -> ClipSlot<'_> {
        ClipSlot {
            clip,
            cell,
            drag_source,
            empty_action: Message::Perform(PerformMsg::Clips(ClipMsg::StopAll)),
            color: Color::WHITE,
            key: "",
            selected: false,
            recording: false,
            audio_recording: None,
            playing: false,
            progress: None,
            queued: false,
            triggered: false,
            looping: false,
        }
    }

    fn mouse(event: mouse::Event) -> canvas::Event {
        canvas::Event::Mouse(event)
    }

    #[test]
    fn the_actions_of_a_slot_say_what_they_do_while_hovered() {
        let track = TrackId::new();
        let clip = crate::domains::perform::clip_record::empty_midi_clip(
            ClipId::new(),
            track,
            0,
            "Pattern 1".into(),
            4.0,
        );
        let source = slot(Some(&clip), (track, 0), None);
        let mut state = ClipSlotState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(150.0, SLOT_HEIGHT));
        let mut move_to = |x: f32| {
            let event = mouse(mouse::Event::CursorMoved {
                position: Point::new(x, 12.0),
            });
            let cursor = mouse::Cursor::Available(Point::new(x, 12.0));
            source.update(&mut state, event, bounds, cursor).1
        };
        assert!(
            matches!(move_to(5.0), Some(Message::ShowHelp(help)) if help.starts_with("Launch"))
        );
        assert!(move_to(8.0).is_none(), "said once");
        assert!(
            matches!(move_to(70.0), Some(Message::HideHelp(help)) if help.starts_with("Launch"))
        );
        let delete = 150.0 - TILE_INSET - ACTION_W / 2.0;
        assert!(
            matches!(move_to(delete), Some(Message::ShowHelp(help)) if help.starts_with("Delete"))
        );
        assert!(
            matches!(move_to(400.0), Some(Message::HideHelp(help)) if help.starts_with("Delete"))
        );
    }

    #[test]
    fn dragging_a_clip_past_a_few_pixels_starts_a_drag_that_release_ends() {
        let track = TrackId::new();
        let clip = crate::domains::perform::clip_record::empty_midi_clip(
            ClipId::new(),
            track,
            0,
            "Pattern 1".into(),
            4.0,
        );
        let source = slot(Some(&clip), (track, 0), None);
        let mut state = ClipSlotState::default();
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(150.0, SLOT_HEIGHT));
        let at = |x, y| mouse::Cursor::Available(Point::new(x, y));
        let press = mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        source.update(&mut state, press, bounds, at(70.0, 12.0));
        let nudge = mouse(mouse::Event::CursorMoved {
            position: Point::new(72.0, 13.0),
        });
        assert!(source
            .update(&mut state, nudge, bounds, at(72.0, 13.0))
            .1
            .is_none());
        let away = mouse(mouse::Event::CursorMoved {
            position: Point::new(200.0, 12.0),
        });
        assert!(matches!(
            source.update(&mut state, away, bounds, at(200.0, 12.0)).1,
            Some(Message::Perform(PerformMsg::Clips(ClipMsg::BeginDrag(id)))) if id == clip.id
        ));
        let release = mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        assert!(matches!(
            source
                .update(&mut state, release, bounds, at(200.0, 12.0))
                .1,
            Some(Message::Perform(PerformMsg::Clips(ClipMsg::EndDrag)))
        ));
    }

    #[test]
    fn releasing_a_drag_over_another_cell_drops_there_and_command_copies() {
        let (track, dragged) = (TrackId::new(), ClipId::new());
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(150.0, SLOT_HEIGHT));
        let inside = mouse::Cursor::Available(Point::new(70.0, 12.0));
        let release = mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let command = if crate::app::ON_MACOS {
            iced::keyboard::Modifiers::LOGO
        } else {
            iced::keyboard::Modifiers::CTRL
        };
        for (modifiers, copy) in [(iced::keyboard::Modifiers::empty(), false), (command, true)] {
            let target = slot(None, (track, 2), Some(dragged));
            let mut state = ClipSlotState::default();
            target.update(
                &mut state,
                canvas::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)),
                bounds,
                inside,
            );
            let dropped = target.update(&mut state, release.clone(), bounds, inside).1;
            assert!(
                matches!(
                    dropped,
                    Some(Message::Perform(PerformMsg::Clips(ClipMsg::Drop {
                        clip,
                        track_id,
                        row: 2,
                        copy: copied,
                    }))) if clip == dragged && track_id == track && copied == copy
                ),
                "{modifiers:?} drops with copy {copy}"
            );
        }
    }
}
