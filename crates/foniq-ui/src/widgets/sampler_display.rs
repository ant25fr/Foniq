//! The Sampler's waveform: the loaded sample with its Start and End trim,
//! and its loop while looping, each marker dragged to move it.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::TrackId;
use foniq_instruments::sampler::param;
use foniq_instruments::sampler_slices::{Cuts, Playheads};
use iced::widget::canvas;
use iced::{keyboard, mouse};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::domains::device_params::DeviceSlot;
use crate::message::Message;
use crate::state::UndoGestureId;
use crate::theme as th;
use crate::widgets::sampler_zoom::View;

const LABEL_H: f32 = 14.0;
/// How close the pointer must be to a marker to pick it up.
const GRAB_PX: f32 = 6.0;
/// Markers keep this share of the sample apart.
const MIN_GAP: f32 = 0.001;

/// Two presses this close in time and place are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// The cut under `x`, the nearest within reach.
fn cut_at(cuts: &[f32], plot: Rectangle, view: View, x: f32) -> Option<usize> {
    cuts.iter()
        .enumerate()
        .map(|(n, &cut)| (n, (SampleView::x(plot, view, cut) - x).abs()))
        .filter(|(_, distance)| *distance <= GRAB_PX)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n)
}

/// Where the `n`th cut may go: between its neighbours and inside the trim.
fn limit_cut(cuts: &[f32], n: usize, value: f32, start: f32, end: f32) -> f32 {
    let before = n.checked_sub(1).and_then(|n| cuts.get(n)).copied();
    let low = before.unwrap_or(start).max(start) + MIN_GAP;
    let high = cuts.get(n + 1).copied().unwrap_or(end).min(end) - MIN_GAP;
    value.clamp(low, high.max(low))
}

/// What a double click at `value` asks for: the cut under it gone, or a new
/// one there.
fn double_clicked(
    cuts: &[f32],
    under: Option<usize>,
    value: f32,
    start: f32,
    end: f32,
) -> Option<Vec<f32>> {
    let mut cuts = cuts.to_vec();
    if let Some(n) = under {
        cuts.remove(n);
    } else if value > start + MIN_GAP && value < end - MIN_GAP {
        let at = cuts.partition_point(|&cut| cut < value);
        cuts.insert(at, value);
    } else {
        return None;
    }
    Some(cuts)
}

/// Where each marker sits, 0 to 1 through the sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Markers {
    pub start: f32,
    pub end: f32,
    /// The loop's start and end, when looping.
    pub looped: Option<(f32, f32)>,
}

impl Markers {
    /// The markers in drawing order: their parameter, name and place.
    fn each(&self) -> Vec<(usize, &'static str, f32)> {
        let mut markers = vec![(param::START, "Start", self.start)];
        if let Some((loop_start, loop_end)) = self.looped {
            markers.push((param::LOOP_START, "Loop Start", loop_start));
            markers.push((param::LOOP_END, "Loop End", loop_end));
        }
        markers.push((param::END, "End", self.end));
        markers
    }

    /// The markers the pointer can pick up, the loop's first: they sit
    /// inside the trim's, so they win a tie, as when the loop fills it.
    fn by_grab_order(&self) -> Vec<(usize, &'static str, f32)> {
        let mut markers = self.each();
        markers.sort_by_key(|(index, _, _)| !matches!(*index, param::LOOP_START | param::LOOP_END));
        markers
    }

    /// Where a marker may go: inside its neighbours, so the trim keeps the
    /// loop and each pair stays in order.
    pub fn limit(&self, index: usize, value: f32) -> f32 {
        let (loop_start, loop_end) = self.looped.unwrap_or((self.start, self.end));
        let (low, high) = match index {
            param::START => (0.0, self.end - MIN_GAP),
            param::END => (self.start + MIN_GAP, 1.0),
            param::LOOP_START => (self.start, loop_end - MIN_GAP),
            _ => (loop_start + MIN_GAP, self.end),
        };
        value.clamp(low, high.max(low))
    }
}

/// Seconds with no more digits than a sample's length needs.
fn time_label(seconds: f32) -> String {
    if seconds >= 10.0 {
        format!("{seconds:.0}")
    } else {
        format!("{seconds:.1}")
    }
}

pub struct SampleView<'a> {
    pub track_id: TrackId,
    pub slot: DeviceSlot,
    pub audio: Option<&'a Arc<DecodedAudio>>,
    pub markers: Markers,
    /// Where the slices fall, in source frames; none when not slicing.
    pub cuts: Cuts,
    /// The cuts the pointer may move, add to and take from, as shares of the
    /// sample in order; `None` when not slicing.
    pub editable: Option<Vec<f32>>,
    /// Where the sample is being read, and the colour it shows in.
    pub playheads: (Playheads, Color),
    /// Where a frozen play head stands, as a share of the sample, and the
    /// colour it shows in.
    pub frozen: Option<(f32, Color)>,
    pub accent: Color,
}

#[derive(Default)]
pub struct SampleViewState {
    dragging: Option<usize>,
    /// The cut being dragged, and the list it belongs to.
    cut: Option<(usize, Vec<f32>)>,
    /// When and where the last press on the plot was, to tell a double click.
    pressed: Option<(Instant, Point)>,
    command: bool,
    /// The part shown, of the sample it was chosen on.
    zoomed: Option<(usize, View)>,
    /// A zoom being dragged.
    zooming: Option<Zooming>,
    gesture: Option<UndoGestureId>,
    cache: canvas::Cache,
    /// (sample, width, theme, view) the cached waveform was drawn for.
    drawn_for: Cell<(usize, u32, u64, u32, u32)>,
}

struct Zooming {
    /// Where the press was, on the canvas.
    at: Point,
    from: View,
    moved: bool,
}

/// Travel under this is a click, not a zoom drag.
const CLICK_PX: f32 = 3.0;

/// The button that shows the whole sample again, in the top right corner.
fn whole_button(bounds: Size) -> Rectangle {
    Rectangle::new(Point::new(bounds.width - 66.0, 1.0), Size::new(64.0, 13.0))
}

impl SampleView<'_> {
    fn plot(bounds: Size) -> Rectangle {
        let labels = bounds.height >= 60.0;
        Rectangle::new(
            Point::new(4.0, if labels { LABEL_H } else { 4.0 }),
            Size::new(
                (bounds.width - 8.0).max(1.0),
                (bounds.height - if labels { LABEL_H * 2.0 } else { 8.0 }).max(1.0),
            ),
        )
    }

    /// Where `position` in the sample is drawn, outside the plot when out
    /// of view.
    fn x(plot: Rectangle, view: View, position: f32) -> f32 {
        plot.x + plot.width * view.across(position)
    }

    /// The part of the sample shown: all of it for one just loaded.
    fn view(&self, state: &SampleViewState) -> View {
        match (self.audio, state.zoomed) {
            (Some(audio), Some((on, view))) if on == Arc::as_ptr(audio) as usize => view,
            _ => View::WHOLE,
        }
    }
}

impl canvas::Program<Message> for SampleView<'_> {
    type State = SampleViewState;

    fn update(
        &self,
        state: &mut SampleViewState,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let plot = Self::plot(bounds.size());
        let view = self.view(state);
        let frames = self.audio.map_or(0, |audio| audio.num_frames());
        let sample = self.audio.map_or(0, |audio| Arc::as_ptr(audio) as usize);
        match event {
            canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.command = modifiers.command();
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                if self.audio.is_none() {
                    return (canvas::event::Status::Ignored, None);
                }
                if !view.is_whole() && whole_button(bounds.size()).contains(at) {
                    state.zoomed = None;
                    return (canvas::event::Status::Captured, None);
                }
                if state.command {
                    state.zooming = Some(Zooming {
                        at,
                        from: view,
                        moved: false,
                    });
                    state.pressed = None;
                    return (canvas::event::Status::Captured, None);
                }
                let grabbed = self
                    .markers
                    .by_grab_order()
                    .into_iter()
                    .map(|(index, _, position)| {
                        (index, (Self::x(plot, view, position) - at.x).abs())
                    })
                    .filter(|(_, distance)| *distance <= GRAB_PX)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(index, _)| index);
                if grabbed.is_some() {
                    state.dragging = grabbed;
                    state.gesture = Some(UndoGestureId::new());
                    return (canvas::event::Status::Captured, None);
                }
                if let Some(cuts) = &self.editable {
                    let now = Instant::now();
                    let double = state.pressed.is_some_and(|(then, there)| {
                        now.duration_since(then) <= DOUBLE_CLICK && there.distance(at) <= GRAB_PX
                    });
                    state.pressed = (!double).then_some((now, at));
                    let under = cut_at(cuts, plot, view, at.x);
                    if double {
                        let value = view.position((at.x - plot.x) / plot.width);
                        let Markers { start, end, .. } = self.markers;
                        let message = double_clicked(cuts, under, value, start, end).map(|cuts| {
                            Message::SetSamplerCuts {
                                track_id: self.track_id,
                                cuts: Some(cuts),
                            }
                        });
                        return (canvas::event::Status::Captured, message);
                    }
                    if let Some(n) = under {
                        state.cut = Some((n, cuts.clone()));
                        state.gesture = Some(UndoGestureId::new());
                        return (canvas::event::Status::Captured, None);
                    }
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let (Some(zooming), Some(at)) = (state.zooming.as_mut(), cursor.position()) {
                    let (x, y) = (at.x - bounds.x, at.y - bounds.y);
                    zooming.moved |= (x - zooming.at.x).abs() >= CLICK_PX
                        || (y - zooming.at.y).abs() >= CLICK_PX;
                    if zooming.moved {
                        let anchor = zooming.from.position((zooming.at.x - plot.x) / plot.width);
                        let across = (x - plot.x) / plot.width;
                        let up = zooming.at.y - y;
                        let next = zooming.from.dragged(up, anchor, across, frames);
                        state.zoomed = Some((sample, next));
                    }
                    return (canvas::event::Status::Captured, None);
                }
                if let (Some((n, cuts)), Some(at)) = (state.cut.as_mut(), cursor.position()) {
                    let position = view.position((at.x - bounds.x - plot.x) / plot.width);
                    let Markers { start, end, .. } = self.markers;
                    let value = limit_cut(cuts, *n, position, start, end);
                    // A still press leaves found cuts to their controls.
                    if value == cuts[*n]
                        || state
                            .pressed
                            .is_some_and(|(_, there)| (at.x - bounds.x - there.x).abs() < 2.0)
                    {
                        return (canvas::event::Status::Captured, None);
                    }
                    cuts[*n] = value;
                    state.pressed = None;
                    let gesture = *state.gesture.get_or_insert_with(UndoGestureId::new);
                    let message = Message::SetSamplerCuts {
                        track_id: self.track_id,
                        cuts: Some(cuts.clone()),
                    };
                    return (
                        canvas::event::Status::Captured,
                        Some(message.in_undo_gesture(gesture)),
                    );
                }
                if let (Some(index), Some(at)) = (state.dragging, cursor.position()) {
                    let position = view.position((at.x - bounds.x - plot.x) / plot.width);
                    let value = self.markers.limit(index, position);
                    let gesture = *state.gesture.get_or_insert_with(UndoGestureId::new);
                    return (
                        canvas::event::Status::Captured,
                        Some(
                            self.slot
                                .set(self.track_id, index, value)
                                .in_undo_gesture(gesture),
                        ),
                    );
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.zooming.is_some() =>
            {
                // A click without a drag doubles the zoom there.
                if let Some(zooming) = state.zooming.take().filter(|zooming| !zooming.moved) {
                    let across = (zooming.at.x - plot.x) / plot.width;
                    let anchor = zooming.from.position(across);
                    let next = zooming.from.zoomed(2.0, anchor, across, frames);
                    state.zoomed = Some((sample, next));
                }
                return (canvas::event::Status::Captured, None);
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.dragging.is_some() || state.cut.is_some() =>
            {
                state.dragging = None;
                state.cut = None;
                state.gesture = None;
                return (canvas::event::Status::Captured, None);
            }
            _ => {}
        }
        (canvas::event::Status::Ignored, None)
    }

    fn mouse_interaction(
        &self,
        state: &SampleViewState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let plot = Self::plot(bounds.size());
        let view = self.view(state);
        if self.audio.is_some()
            && (state.zooming.is_some() || (state.command && cursor.is_over(bounds)))
        {
            return mouse::Interaction::Crosshair;
        }
        let near = cursor.position_in(bounds).is_some_and(|at| {
            self.markers
                .each()
                .iter()
                .any(|(_, _, position)| (Self::x(plot, view, *position) - at.x).abs() <= GRAB_PX)
        });
        let near = near
            || self.editable.as_ref().is_some_and(|cuts| {
                cursor
                    .position_in(bounds)
                    .is_some_and(|at| cut_at(cuts, plot, view, at.x).is_some())
            });
        if state.dragging.is_some() || state.cut.is_some() || (near && self.audio.is_some()) {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        state: &SampleViewState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let size = bounds.size();
        let plot = Self::plot(size);
        let labels = size.height >= 60.0;
        let view = self.view(state);
        let drawn_for = (
            self.audio.map_or(0, |audio| Arc::as_ptr(audio) as usize),
            size.width as u32,
            th::epoch(),
            view.from.to_bits(),
            view.span.to_bits(),
        );
        if state.drawn_for.get() != drawn_for {
            state.cache.clear();
            state.drawn_for.set(drawn_for);
        }
        let accent = self.accent;
        let audio = self.audio;
        let waveform = state.cache.draw(renderer, size, |frame| {
            frame.fill(
                &canvas::Path::rounded_rectangle(Point::ORIGIN, size, 3.0.into()),
                th::bg_dark(),
            );
            let mid = plot.y + plot.height / 2.0;
            let Some(audio) = audio else {
                frame.stroke(
                    &canvas::Path::line(
                        Point::new(plot.x, mid),
                        Point::new(plot.x + plot.width, mid),
                    ),
                    canvas::Stroke::default()
                        .with_color(th::border())
                        .with_width(1.0),
                );
                return;
            };
            let Some(samples) = audio.channels.first().filter(|c| !c.is_empty()) else {
                return;
            };
            let half = plot.height / 2.0 - 1.0;
            // Each column shows its own frames, so a marker stays on its
            // sound at any zoom.
            let first = f64::from(view.from) * samples.len() as f64;
            let columns = plot.width as usize;
            let step = f64::from(view.span) * samples.len() as f64 / columns.max(1) as f64;
            for column in 0..columns {
                let begin = ((first + step * column as f64) as usize).min(samples.len() - 1);
                let end =
                    ((first + step * (column + 1) as f64) as usize).clamp(begin + 1, samples.len());
                // Stride within the column so huge files stay cheap.
                let stride = ((end - begin) / 64).max(1);
                let (min, max) = samples[begin..end]
                    .iter()
                    .step_by(stride)
                    .fold((f32::MAX, f32::MIN), |(min, max), s| {
                        (min.min(*s), max.max(*s))
                    });
                let top = mid - max.clamp(-1.0, 1.0) * half;
                let bottom = mid - min.clamp(-1.0, 1.0) * half;
                frame.fill_rectangle(
                    Point::new(plot.x + column as f32, top.min(bottom)),
                    Size::new(1.0, (bottom - top).abs().max(1.0)),
                    accent,
                );
            }
            // Zero, over the sound: where the signal crosses it, a cut is silent.
            frame.fill_rectangle(
                Point::new(plot.x, mid - 0.5),
                Size::new(plot.width, 1.0),
                Color {
                    a: 0.55,
                    ..th::text()
                },
            );
            if labels {
                let seconds = samples.len() as f32 / audio.sample_rate.max(1) as f32;
                let (left, shown) = (seconds * view.from, seconds * view.span);
                let step = [
                    0.001f32, 0.0025, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0,
                    10.0, 30.0,
                ]
                .into_iter()
                .find(|step| shown / step <= 8.0)
                .unwrap_or(60.0);
                // Counted, so a long file cannot stall on rounding.
                let first = (left / step).ceil();
                for n in 0..=10 {
                    let at = (first + n as f32) * step;
                    if at > left + shown + step * 1e-3 {
                        break;
                    }
                    let x = plot.x + plot.width * (at - left) / shown;
                    frame.stroke(
                        &canvas::Path::line(
                            Point::new(x, plot.y),
                            Point::new(x, plot.y + plot.height),
                        ),
                        canvas::Stroke::default()
                            .with_color(Color {
                                a: 0.35,
                                ..th::border()
                            })
                            .with_width(1.0),
                    );
                    frame.fill_text(canvas::Text {
                        content: if step < 0.1 {
                            format!("{at:.3}")
                        } else {
                            time_label(at)
                        },
                        position: Point::new(x + 2.0, plot.y + plot.height + LABEL_H / 2.0),
                        color: th::text_dim(),
                        size: 9.0.into(),
                        vertical_alignment: iced::alignment::Vertical::Center,
                        ..canvas::Text::default()
                    });
                }
            }
        });

        let mut frame = canvas::Frame::new(renderer, size);
        if self.audio.is_some() {
            let Markers { start, end, looped } = self.markers;
            let x_in = |position| Self::x(plot, view, position).clamp(plot.x, plot.x + plot.width);
            let inside = |position| (0.0..=1.0).contains(&view.across(position));
            // Outside the trim is dimmed, the loop is shaded.
            for (from, to) in [(0.0, start), (end, 1.0)] {
                frame.fill_rectangle(
                    Point::new(x_in(from), plot.y),
                    Size::new(x_in(to) - x_in(from), plot.height),
                    Color {
                        a: 0.6,
                        ..th::bg_dark()
                    },
                );
            }
            if let Some((loop_start, loop_end)) = looped {
                frame.fill_rectangle(
                    Point::new(x_in(loop_start), plot.y),
                    Size::new(x_in(loop_end) - x_in(loop_start), plot.height),
                    Color {
                        a: 0.16,
                        ..self.accent
                    },
                );
            }
            let frames = self.audio.map_or(0, |audio| audio.num_frames()).max(1) as f64;
            // The first slice starts at the Start marker, already drawn.
            for slice in 1..self.cuts.len() {
                let Some((from, _)) = self.cuts.get(slice) else {
                    continue;
                };
                let at = (from / frames) as f32;
                if !inside(at) {
                    continue;
                }
                let x = Self::x(plot, view, at);
                frame.stroke(
                    &canvas::Path::line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                    canvas::Stroke::default()
                        .with_color(Color {
                            a: 0.7,
                            ..th::text()
                        })
                        .with_width(1.0),
                );
            }
            if let Some((at, color)) = self.frozen.filter(|(at, _)| inside(*at)) {
                let x = Self::x(plot, view, at);
                frame.fill_rectangle(
                    Point::new(x - 1.5, plot.y),
                    Size::new(3.0, plot.height),
                    color,
                );
            }
            // Each read head, as bright and as tall as it is heard.
            let (playheads, color) = self.playheads;
            for &(at, level) in playheads.get().iter().filter(|(at, _)| inside(*at)) {
                let tall = plot.height * (0.35 + 0.65 * level);
                frame.fill_rectangle(
                    Point::new(
                        Self::x(plot, view, at) - 1.0,
                        plot.y + (plot.height - tall) / 2.0,
                    ),
                    Size::new(2.0, tall),
                    Color {
                        a: 0.25 + 0.75 * level,
                        ..color
                    },
                );
            }
            for (index, name, position) in self.markers.each() {
                if !inside(position) {
                    continue;
                }
                let x = Self::x(plot, view, position);
                let lit = state.dragging == Some(index);
                let color = if lit { th::text() } else { self.accent };
                frame.stroke(
                    &canvas::Path::line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                    canvas::Stroke::default().with_color(color).with_width(1.5),
                );
                frame.fill_rectangle(Point::new(x - 3.0, plot.y), Size::new(6.0, 6.0), color);
                if labels {
                    frame.fill_text(canvas::Text {
                        content: name.into(),
                        position: Point::new(x + 4.0, LABEL_H / 2.0),
                        color: th::text_dim(),
                        size: 9.0.into(),
                        vertical_alignment: iced::alignment::Vertical::Center,
                        ..canvas::Text::default()
                    });
                }
            }
            if !view.is_whole() {
                let button = whole_button(size);
                frame.fill_rectangle(button.position(), button.size(), th::bg_dark());
                frame.fill_text(canvas::Text {
                    content: format!("×{:.0}  show all", 1.0 / view.span),
                    position: button.center(),
                    color: th::text(),
                    size: 9.0.into(),
                    horizontal_alignment: iced::alignment::Horizontal::Center,
                    vertical_alignment: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
        } else if labels {
            frame.fill_text(canvas::Text {
                content: "Load a sample".into(),
                position: Point::new(size.width / 2.0, size.height / 2.0 - 10.0),
                color: th::text_muted(),
                size: 11.0.into(),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        vec![waveform, frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_double_click_adds_a_cut_or_takes_the_one_under_it() {
        let cuts = [0.25, 0.5, 0.75];
        assert_eq!(
            double_clicked(&cuts, None, 0.6, 0.0, 1.0),
            Some(vec![0.25, 0.5, 0.6, 0.75])
        );
        assert_eq!(
            double_clicked(&cuts, Some(1), 0.5, 0.0, 1.0),
            Some(vec![0.25, 0.75])
        );
        assert_eq!(double_clicked(&cuts, None, 0.05, 0.1, 0.9), None);
    }

    #[test]
    fn a_dragged_cut_stays_between_its_neighbours() {
        let cuts = [0.25, 0.5, 0.75];
        assert_eq!(limit_cut(&cuts, 1, 0.9, 0.0, 1.0), 0.75 - MIN_GAP);
        assert_eq!(limit_cut(&cuts, 1, 0.0, 0.0, 1.0), 0.25 + MIN_GAP);
        assert_eq!(limit_cut(&cuts, 0, -3.0, 0.1, 1.0), 0.1 + MIN_GAP);
        assert_eq!(limit_cut(&cuts, 2, 3.0, 0.0, 0.8), 0.8 - MIN_GAP);
    }

    #[test]
    fn ctrl_click_zooms_at_the_pointer_and_the_corner_shows_all_again() {
        use iced::widget::canvas::Program;
        let audio = Arc::new(DecodedAudio {
            channels: vec![vec![0.5; 48_000]],
            sample_rate: 48_000,
        });
        let widget = SampleView {
            track_id: TrackId::new(),
            slot: DeviceSlot::Instrument,
            audio: Some(&audio),
            markers: Markers {
                start: 0.0,
                end: 1.0,
                looped: None,
            },
            cuts: Cuts::NONE,
            editable: None,
            playheads: Default::default(),
            frozen: None,
            accent: Color::WHITE,
        };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(408.0, 100.0));
        let mut state = SampleViewState::default();
        let send = |state: &mut SampleViewState, event, x, y| {
            let cursor = mouse::Cursor::Available(Point::new(x, y));
            widget.update(state, event, bounds, cursor).1
        };
        let key = |modifiers| canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers));
        let press = canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let release = canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));

        send(&mut state, key(keyboard::Modifiers::COMMAND), 204.0, 50.0);
        assert!(send(&mut state, press.clone(), 204.0, 50.0).is_none());
        send(&mut state, release.clone(), 204.0, 50.0);
        let view = widget.view(&state);
        assert_eq!((view.from, view.span), (0.25, 0.5));

        // Held and moved up: closer still.
        send(&mut state, press.clone(), 204.0, 50.0);
        let position = Point::new(204.0, 10.0);
        let moved = canvas::Event::Mouse(mouse::Event::CursorMoved { position });
        send(&mut state, moved, 204.0, 10.0);
        send(&mut state, release.clone(), 204.0, 10.0);
        assert_eq!(widget.view(&state).span, 0.25);

        send(&mut state, key(keyboard::Modifiers::empty()), 380.0, 7.0);
        send(&mut state, press, 380.0, 7.0);
        assert!(widget.view(&state).is_whole());
    }

    #[test]
    fn markers_stay_in_order_and_inside_the_trim() {
        let markers = Markers {
            start: 0.1,
            end: 0.9,
            looped: Some((0.3, 0.6)),
        };
        assert_eq!(markers.limit(param::START, 0.95), 0.9 - MIN_GAP);
        assert_eq!(markers.limit(param::END, 0.05), 0.1 + MIN_GAP);
        assert_eq!(markers.limit(param::LOOP_START, 0.0), 0.1);
        assert_eq!(markers.limit(param::LOOP_START, 0.7), 0.6 - MIN_GAP);
        assert_eq!(markers.limit(param::LOOP_END, 0.2), 0.3 + MIN_GAP);
        assert_eq!(markers.limit(param::LOOP_END, 1.0), 0.9);
        assert_eq!(markers.limit(param::START, 0.2), 0.2, "free inside");
    }

    #[test]
    fn a_loop_that_fills_the_trim_is_picked_up_before_the_trim() {
        let markers = Markers {
            start: 0.0,
            end: 1.0,
            looped: Some((0.0, 1.0)),
        };
        let order: Vec<usize> = markers
            .by_grab_order()
            .iter()
            .map(|(index, _, _)| *index)
            .collect();
        assert_eq!(&order[..2], &[param::LOOP_START, param::LOOP_END]);
    }
}
