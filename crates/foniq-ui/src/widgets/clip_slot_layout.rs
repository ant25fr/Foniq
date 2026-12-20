//! Where the parts of a launcher slot lie, and the little shapes it draws.

use super::*;

/// How far a press travels before it drags rather than clicks.
pub(super) const DRAG_START: f32 = 6.0;

pub(super) fn label(
    frame: &mut canvas::Frame,
    content: &str,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
    technical: bool,
) {
    frame.fill_text(canvas::Text {
        content: content.into(),
        position: Point::new(x, y),
        size: iced::Pixels(size),
        color,
        font: if technical {
            PERFORM_TECH
        } else {
            PERFORM_LABEL
        },
        shaping: if technical {
            iced::widget::text::Shaping::Basic
        } else {
            crate::typography::USER_TEXT_SHAPING
        },
        ..Default::default()
    });
}

/// Each slot is a tile keeping half the gap on every side of its cell, so
/// neighbouring tiles sit an even gap apart on the card.
pub(crate) const TILE_GAP: f32 = 2.0;
pub(super) const TILE_INSET: f32 = TILE_GAP / 2.0;
pub(super) const TILE_RADIUS: f32 = 2.0;
/// The height of a slot's cell.
pub(crate) const SLOT_HEIGHT: f32 = 24.0;
/// The width of the launch button at the left of a slot.
pub(super) const LAUNCH_W: f32 = 20.0;
/// The width of each action at the right of a hovered slot.
pub(super) const ACTION_W: f32 = 18.0;
pub(super) const TITLE_SIZE: f32 = 11.0;

/// The slot's own shape inside the cell.
pub(super) fn tile(size: Size) -> Rectangle {
    Rectangle::new(
        Point::new(TILE_INSET, TILE_INSET),
        Size::new(
            (size.width - TILE_GAP).max(1.0),
            (size.height - TILE_GAP).max(1.0),
        ),
    )
}

/// What a press on part of a slot does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Control {
    Launch,
    Record,
    Loop,
    Delete,
}

/// The actions at the right of a hovered slot, left to right.
pub(super) fn actions(has_clip: bool) -> &'static [Control] {
    if has_clip {
        &[Control::Record, Control::Loop, Control::Delete]
    } else {
        &[Control::Record]
    }
}

impl Control {
    /// What the help at the bottom left says over it; `has_clip` tells a
    /// launch from a stop.
    pub(super) fn help(self, has_clip: bool) -> &'static str {
        match (self, has_clip) {
            (Control::Launch, true) => "Launch · click to play this clip, again to stop it",
            (Control::Launch, false) => "Stop · click to stop the clip playing on this track",
            (Control::Record, _) => "Record · click to record a new clip into this slot",
            (Control::Loop, _) => "Loop · click to turn the clip's loop on or off",
            (Control::Delete, _) => "Delete · click to remove this clip",
        }
    }
}

/// The control under `x` in a slot `width` wide; the rest of it selects.
pub(super) fn control_at(x: f32, width: f32, has_clip: bool) -> Option<Control> {
    if x < LAUNCH_W {
        return Some(Control::Launch);
    }
    let actions = actions(has_clip);
    let from = width - TILE_INSET - actions.len() as f32 * ACTION_W;
    if x < from {
        return None;
    }
    actions.get(((x - from) / ACTION_W) as usize).copied()
}

/// Where the Clip is drawn, beside its launch button.
pub(super) fn body(size: Size) -> Rectangle {
    let tile = tile(size);
    Rectangle::new(
        Point::new(LAUNCH_W, tile.y),
        Size::new((tile.x + tile.width - LAUNCH_W).max(1.0), tile.height),
    )
}

/// How much of the pointer's and the selection's attention a slot has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Attention {
    Idle,
    Hovered,
    Selected,
}

/// The colour ringing a slot with `attention`, if any.
pub(super) fn ring(attention: Attention, has_clip: bool) -> Option<Color> {
    match attention {
        Attention::Selected => Some(th::accent()),
        Attention::Hovered if !has_clip => Some(th::blend(th::field(), th::text(), 0.16)),
        Attention::Hovered | Attention::Idle => None,
    }
}

/// A ring of `width` drawn just inside the edge of `area`.
pub(super) fn ring_path(area: Rectangle, width: f32) -> canvas::Path {
    let half = width / 2.0;
    rounded(
        Rectangle::new(
            Point::new(area.x + half, area.y + half),
            Size::new(area.width - width, area.height - width),
        ),
        TILE_RADIUS - half,
    )
}

/// The line marking how far through `film` a playing clip is.
pub(super) fn progress_line(film: Rectangle, progress: f32) -> Rectangle {
    let x = film.x + (film.width - 2.0) * progress.clamp(0.0, 1.0);
    Rectangle::new(Point::new(x, film.y), Size::new(2.0, film.height))
}

pub(super) fn rounded(area: Rectangle, radius: impl Into<iced::border::Radius>) -> canvas::Path {
    canvas::Path::rounded_rectangle(area.position(), area.size(), radius.into())
}

/// A Clip's own fill, brighter under the pointer.
pub(super) fn clip_fill(ink: Color, hovered: bool) -> Color {
    th::blend(th::field(), ink, if hovered { 0.92 } else { 0.80 })
}

/// The share of a Clip, from its left, kept clear for the name.
pub(super) const NAME_SHARE: f32 = 0.6;

/// The thumbnail's room at the end of the Clip, beside the name.
pub(super) fn thumbnail_plot(size: Size) -> Rectangle {
    let body = body(size);
    let from = body.width * NAME_SHARE;
    Rectangle::new(
        Point::new(body.x + from, body.y + 2.0),
        Size::new(
            (body.width - from - 2.0).max(1.0),
            (body.height - 4.0).max(3.0),
        ),
    )
}

/// One of the Lucide glyphs, centred on `at`.
pub(super) fn glyph(frame: &mut canvas::Frame, icon: char, at: Point, size: f32, color: Color) {
    frame.fill_text(canvas::Text {
        content: icon.to_string(),
        position: at,
        size: iced::Pixels(size),
        color,
        font: icons::ICON_FONT,
        horizontal_alignment: iced::alignment::Horizontal::Center,
        vertical_alignment: iced::alignment::Vertical::Center,
        shaping: iced::widget::text::Shaping::Basic,
        ..Default::default()
    });
}

/// The launch button: a triangle for a Clip, a square for an empty slot,
/// which stops its track, or for a Clip that a press would stop.
pub(super) fn launch_mark(frame: &mut canvas::Frame, centre: Point, play: bool, color: Color) {
    if play {
        let triangle = canvas::Path::new(|path| {
            path.move_to(Point::new(centre.x - 3.0, centre.y - 4.5));
            path.line_to(Point::new(centre.x + 4.5, centre.y));
            path.line_to(Point::new(centre.x - 3.0, centre.y + 4.5));
            path.close();
        });
        frame.fill(&triangle, color);
    } else {
        frame.fill_rectangle(
            Point::new(centre.x - 3.0, centre.y - 3.0),
            Size::new(6.0, 6.0),
            color,
        );
    }
}

pub(super) fn preview_onsets(
    timeline: foniq_core::clip_timeline::BeatClipTimeline,
    source: f64,
    columns: usize,
) -> Vec<f64> {
    let mut occurrences = timeline.occurrences_of(source);
    let mut visible = Vec::new();
    let step = timeline.duration / columns.max(1) as f64;
    for _ in 0..columns {
        let Some(start) = occurrences.next() else {
            break;
        };
        visible.push(start);
        let boundary = ((start / step).floor() + 1.0) * step;
        occurrences = occurrences.starting_after(boundary - timeline.duration * f64::EPSILON);
    }
    visible
}
