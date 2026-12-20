//! The Parametric EQ's card: the response of its bands over the spectrum,
//! the bands it holds in a row, and the controls of the one chosen.

use foniq_core::id::TrackId;
use foniq_dsp::parametric_eq::{
    band_param, band_response_db, field, response_db, spectral_param, BANDS, CHANNELS, KINDS,
    MODES, OUTPUT,
};
use iced::alignment::Horizontal;
use iced::mouse;
use iced::widget::{canvas, column, container, row, text};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::domains::device_card::{CardMsg, CardPanelState};
use crate::domains::eq::{EqMsg, EqPanelState, SpectrumSide};
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::state::UiEffect;
use crate::theme as th;
use crate::widgets::device_controls::{
    heading, level_column, rule, segmented, toggle, vertical_rule, Param,
};
use crate::widgets::hint::with_hint;
use crate::widgets::phaser_display::{area, grid, label, panel};

const PAD: f32 = 10.0;
const KNOB: f32 = crate::widgets::device_layout::ROW_KNOB;
/// The band table under the plot: number and type, frequency, gain, Q and
/// what the band hears.
const TABLE_H: f32 = 78.0;
const CONTROLS_H: f32 = 82.0;
const PLOT_MIN_H: f32 = 60.0;
const CHOICE_W: f32 = 96.0;
/// The bands the row offers at first.
const SHOWN_BANDS: usize = 10;

pub const COMPACT_W: f32 = 640.0;
pub const MAX_W: f32 = 960.0;

pub const WIDTHS: crate::widgets::device_chrome::CardWidths =
    crate::widgets::device_chrome::CardWidths {
        compact: COMPACT_W,
        medium: COMPACT_W,
        expanded: COMPACT_W + 160.0,
        max: MAX_W,
    };

const MIN_HZ: f32 = 20.0;
const MAX_HZ: f32 = 20_000.0;
const RANGE_DB: f32 = 24.0;

fn value(params: &[f32], band: usize, field: usize) -> f32 {
    params
        .get(band_param(band, field))
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(foniq_dsp::parametric_eq::params()[band_param(band, field)].default)
}

/// How many bands the row offers: ten, and one spare past the last one in
/// use, up to all of them.
pub fn shown_bands(params: &[f32]) -> usize {
    let last = (0..BANDS)
        .rev()
        .find(|band| value(params, *band, field::ENABLED) >= 0.5);
    last.map_or(SHOWN_BANDS, |last| (last + 2).max(SHOWN_BANDS))
        .min(BANDS)
}

/// The colour of a band: the one exception to the single hue of a device, so
/// that a band is told apart in the table, on the curve and by its node.
/// Hues are spread so that neighbouring bands never share a tint.
pub fn band_color(band: usize) -> Color {
    const HUES: usize = 24;
    let hue = ((band * 7) % HUES) as f32 * (360.0 / HUES as f32);
    let (saturation, lightness) = (0.65_f32, 0.62_f32);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue / 60.0;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let base = lightness - chroma / 2.0;
    Color::from_rgb(r + base, g + base, b + base)
}

fn x_of(plot: Rectangle, hz: f32) -> f32 {
    let position = (hz.clamp(MIN_HZ, MAX_HZ) / MIN_HZ).ln() / (MAX_HZ / MIN_HZ).ln();
    plot.x + plot.width * position
}

fn hz_at(plot: Rectangle, x: f32) -> f32 {
    let position = ((x - plot.x) / plot.width.max(1.0)).clamp(0.0, 1.0);
    MIN_HZ * (MAX_HZ / MIN_HZ).powf(position)
}

fn y_of(plot: Rectangle, db: f32) -> f32 {
    plot.y + plot.height * (0.5 - db.clamp(-RANGE_DB, RANGE_DB) / (2.0 * RANGE_DB))
}

fn db_at(plot: Rectangle, y: f32) -> f32 {
    ((0.5 - (y - plot.y) / plot.height.max(1.0)) * 2.0 * RANGE_DB).clamp(-RANGE_DB, RANGE_DB)
}

pub struct ParametricEqView<'a> {
    pub track_id: TrackId,
    pub effect: &'a UiEffect,
    pub accent: Color,
    pub panel: &'a CardPanelState,
    pub entry: Option<&'a ValueEntry>,
    /// The meters, the analyser's side and its freeze, shared with the other EQ.
    pub eq: &'a EqPanelState,
    /// What the device's input or output sounds like, drawn under the curve.
    pub spectrum: Option<&'a crate::spectrum::SpectrumState>,
}

impl<'a> ParametricEqView<'a> {
    fn accent(&self) -> Color {
        if self.effect.bypass {
            th::text_muted()
        } else {
            self.accent
        }
    }

    /// A band's colour, greyed with the device when it is bypassed.
    fn band_color(&self, band: usize) -> Color {
        if self.effect.bypass {
            th::text_muted()
        } else {
            band_color(band)
        }
    }

    fn param(&self, index: usize) -> Param<'a> {
        Param::new(self.track_id, self.effect, index, self.accent(), self.entry)
    }

    /// The band the controls show.
    fn selected(&self) -> usize {
        self.panel.plot.min(BANDS - 1)
    }

    /// The plot of the bands over the spectrum, as a canvas that fills its space.
    fn plot(&self) -> canvas::Canvas<EqPlot<'a>, Message> {
        canvas(EqPlot {
            edit: Some((self.track_id, self.effect.id)),
            effect_id: self.effect.id,
            params: &self.effect.params,
            accent: self.accent(),
            bypass: self.effect.bypass,
            selected: self.selected(),
            spectrum: self
                .spectrum
                .filter(|spectrum| spectrum.active)
                .map(|spectrum| spectrum.bins.as_slice())
                .unwrap_or_default(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
    }

    /// Only the plot, for the scope sent over the arrangement: its points are
    /// dragged as on the card, whose table and controls follow the band taken.
    pub fn scope(self) -> Element<'a, Message> {
        self.plot().into()
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let selected = self.selected();
        let controls_h = CONTROLS_H.min((size.height - TABLE_H - PLOT_MIN_H).max(0.0));
        let plot = self.plot();
        let meters = row![
            level_column("In", self.eq.input),
            level_column("Out", self.eq.output),
        ]
        .spacing(6)
        .height(Length::Fill);
        let upper = row![
            container(plot).width(Length::Fill).height(Length::Fill),
            meters
        ]
        .spacing(8)
        .height(Length::Fill);
        let mut body = column![
            container(upper).padding([4.0, PAD]).height(Length::Fill),
            rule(),
            self.table(),
        ];
        if controls_h >= 56.0 {
            body = body.push(rule()).push(self.controls(selected, controls_h));
        }
        body.width(Length::Fill).height(Length::Fill).into()
    }

    /// One column per band, as the other EQs show them: its number, type,
    /// frequency, gain, Q and what it hears. A press chooses the band, whose
    /// controls are under the table.
    fn table(&self) -> Element<'a, Message> {
        let params = &self.effect.params;
        let mut line = row![].spacing(2);
        for band in 0..shown_bands(params).max(self.selected() + 1) {
            let on = value(params, band, field::ENABLED) >= 0.5;
            let kind = value(params, band, field::KIND).round() as usize;
            let has_gain = kind <= 2;
            let ink = if on { th::text() } else { th::text_muted() };
            let dim = if on { th::text_dim() } else { th::text_muted() };
            let accent = self.band_color(band);
            let badge = container(text(format!("{}", band + 1)).size(10).color(if on {
                th::bg_dark()
            } else {
                th::text_muted()
            }))
            .width(16.0)
            .height(16.0)
            .center_x(16.0)
            .center_y(16.0)
            .style(move |_| container::Style {
                background: on.then(|| accent.into()),
                border: iced::Border {
                    color: if on { accent } else { th::text_muted() },
                    width: 1.0,
                    radius: 8.0.into(),
                },
                ..Default::default()
            });
            let kind_name = KINDS.get(kind).copied().unwrap_or("");
            let hz = value(params, band, field::FREQUENCY);
            let frequency = if hz >= 1_000.0 {
                format!("{:.1} K", hz / 1_000.0)
            } else {
                format!("{hz:.0}")
            };
            let gain = if has_gain {
                format!("{:+.1}", value(params, band, field::GAIN))
            } else {
                "-".to_owned()
            };
            let channel = value(params, band, field::CHANNEL).round() as usize;
            let mut tags = CHANNELS.get(channel).copied().unwrap_or("").to_owned();
            if params
                .get(spectral_param(band))
                .is_some_and(|spectral| *spectral >= 0.5)
            {
                tags.push_str(" Lin");
            } else if has_gain && value(params, band, field::MODE) >= 0.5 {
                tags.push_str(" Dyn");
            }
            let cell = column![
                row![badge, text(kind_name).size(9).color(dim)]
                    .spacing(3)
                    .align_y(Alignment::Center),
                text(frequency).size(11).color(ink),
                text(gain).size(11).color(ink),
                text(format!("{:.1}", value(params, band, field::Q)))
                    .size(10)
                    .color(dim),
                text(tags).size(8).color(th::text_muted()),
            ]
            .spacing(1)
            .width(Length::Fill);
            let chosen = band == self.selected();
            let button = iced::widget::button(cell)
                .on_press(Message::Card(CardMsg::ShowPlot(self.effect.id, band)))
                .padding([3, 4])
                .width(Length::FillPortion(1))
                .style(move |_, status| iced::widget::button::Style {
                    background: match (chosen, status) {
                        (true, _) => Some(th::bg_elevated().into()),
                        (_, iced::widget::button::Status::Hovered) => Some(th::bg_hover().into()),
                        _ => None,
                    },
                    text_color: th::text(),
                    border: iced::Border {
                        color: if chosen { accent } else { Color::TRANSPARENT },
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..Default::default()
                });
            line = line.push(
                container(with_hint(
                    button,
                    format!(
                        "Band {}: choose it; its controls are under the table",
                        band + 1
                    ),
                ))
                .width(Length::FillPortion(1)),
            );
        }
        container(line).padding([2.0, PAD]).height(TABLE_H).into()
    }

    /// What the analyser listens to, and its freeze, as the other EQ has them.
    fn analyser_controls(&self) -> Element<'a, Message> {
        let effect_id = self.effect.id;
        column![
            heading("Spectrum"),
            row![
                with_hint(
                    segmented(
                        &[(SpectrumSide::Pre, "Pre"), (SpectrumSide::Post, "Post")],
                        self.eq.side,
                        move |side| Message::Eq(EqMsg::SetSpectrumSide(effect_id, side)),
                        self.accent(),
                    ),
                    "Spectrum before or after the EQ",
                ),
                with_hint(
                    toggle(
                        crate::icons::icon(crate::icons::SNOWFLAKE).size(10).into(),
                        self.eq.frozen,
                        Message::Eq(EqMsg::ToggleFreeze(effect_id)),
                        self.accent(),
                    ),
                    "Freeze the spectrum",
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(4)
        .into()
    }

    fn controls(&self, band: usize, height: f32) -> Element<'a, Message> {
        let tint = self.band_color(band);
        let p = |field| {
            Param::new(
                self.track_id,
                self.effect,
                band_param(band, field),
                tint,
                self.entry,
            )
        };
        let spectral = self
            .effect
            .params
            .get(spectral_param(band))
            .is_some_and(|on| *on >= 0.5);
        // A spectral band is not dynamic: it keeps its set gain.
        let dynamic = value(&self.effect.params, band, field::MODE) >= 0.5 && !spectral;
        let kind = value(&self.effect.params, band, field::KIND).round() as usize;
        let has_gain = kind <= 2;
        let choice = |name: &'static str, field, names: &'static [&'static str]| {
            column![
                heading(name),
                container(p(field).choices(names, 0)).width(CHOICE_W - 12.0)
            ]
            .spacing(4)
        };
        let mut line = row![
            column![heading("On"), p(field::ENABLED).switch("On")].spacing(4),
            choice("Type", field::KIND, &KINDS),
            choice("Hears", field::CHANNEL, &CHANNELS),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if has_gain && !spectral {
            line = line.push(choice("Mode", field::MODE, &MODES));
        }
        line = line.push(
            column![
                heading("Linear phase"),
                self.param(spectral_param(band)).switch("Spectral")
            ]
            .spacing(4),
        );
        line = line.push(p(field::FREQUENCY).column(KNOB));
        if has_gain {
            line = line.push(p(field::GAIN).column(KNOB));
        }
        line = line.push(p(field::Q).column(KNOB));
        if has_gain && dynamic {
            line = line
                .push(p(field::THRESHOLD).column(KNOB))
                .push(p(field::RANGE).column(KNOB))
                .push(p(field::ATTACK).column(KNOB))
                .push(p(field::RELEASE).column(KNOB));
        }
        line = line.push(self.param(OUTPUT).column(KNOB));
        line = line.push(vertical_rule()).push(self.analyser_controls());
        container(line)
            .padding([4.0, PAD])
            .height(height)
            .center_y(height)
            .into()
    }
}

struct EqPlot<'a> {
    edit: crate::widgets::plot_points::Edit,
    effect_id: foniq_core::id::EffectId,
    params: &'a [f32],
    accent: Color,
    bypass: bool,
    selected: usize,
    /// The analyser's bins in dB, none while it listens to nothing.
    spectrum: &'a [f32],
}

impl EqPlot<'_> {
    /// The spectrum under the curve, in the device's accent.
    fn draw_spectrum(&self, frame: &mut canvas::Frame, plot: Rectangle) {
        use crate::spectrum::{DISPLAY_BINS, FLOOR_DB};
        if self.spectrum.len() != DISPLAY_BINS {
            return;
        }
        let bottom = plot.y + plot.height;
        let height_of =
            |db: f32| bottom - ((db.clamp(FLOOR_DB, 0.0) - FLOOR_DB) / -FLOOR_DB) * plot.height;
        let path = canvas::Path::new(|builder| {
            builder.move_to(Point::new(plot.x, bottom));
            for (index, db) in self.spectrum.iter().enumerate() {
                let x = plot.x + (index as f32 + 0.5) / DISPLAY_BINS as f32 * plot.width;
                builder.line_to(Point::new(x, height_of(*db)));
            }
            builder.line_to(Point::new(plot.x + plot.width, bottom));
            builder.close();
        });
        frame.fill(
            &path,
            Color {
                a: 0.22,
                ..self.accent
            },
        );
        frame.stroke(
            &path,
            canvas::Stroke::default()
                .with_color(Color {
                    a: 0.55,
                    ..self.accent
                })
                .with_width(1.0),
        );
    }

    /// A band's colour, greyed with the device when it is bypassed.
    fn band_color(&self, band: usize) -> Color {
        if self.bypass {
            th::text_muted()
        } else {
            band_color(band)
        }
    }

    /// The bands a point is drawn for, in order.
    fn enabled(&self) -> Vec<usize> {
        (0..BANDS)
            .filter(|band| value(self.params, *band, field::ENABLED) >= 0.5)
            .collect()
    }
}

impl crate::widgets::plot_points::PlotPoints for EqPlot<'_> {
    fn edit(&self) -> crate::widgets::plot_points::Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let (plot, _) = area(size);
        self.enabled()
            .into_iter()
            .map(|band| {
                let kind = value(self.params, band, field::KIND).round() as usize;
                let gain = if kind <= 2 {
                    value(self.params, band, field::GAIN)
                } else {
                    0.0
                };
                Point::new(
                    x_of(plot, value(self.params, band, field::FREQUENCY)),
                    y_of(plot, gain),
                )
            })
            .collect()
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        let (plot, _) = area(size);
        let Some(band) = self.enabled().get(index).copied() else {
            return Vec::new();
        };
        let kind = value(self.params, band, field::KIND).round() as usize;
        let mut changes = vec![(band_param(band, field::FREQUENCY), hz_at(plot, at.x))];
        if kind <= 2 {
            changes.push((band_param(band, field::GAIN), db_at(plot, at.y)));
        }
        changes
    }
}

impl canvas::Program<Message> for EqPlot<'_> {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        let pressed = matches!(
            event,
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        );
        let (status, message) =
            crate::widgets::plot_points::update(self, state, event, bounds, cursor);
        // Taking a point also chooses its band, whose controls show below.
        if pressed && message.is_none() {
            if let Some(band) = state
                .dragging()
                .and_then(|index| self.enabled().get(index).copied())
            {
                return (
                    status,
                    Some(Message::Card(CardMsg::ShowPlot(self.effect_id, band))),
                );
            }
        }
        (status, message)
    }

    fn mouse_interaction(
        &self,
        state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        panel(&mut frame, bounds.size());
        let (plot, labels) = area(bounds.size());
        for db in [-18.0, -12.0, -6.0, 0.0, 6.0, 12.0, 18.0] {
            let y = y_of(plot, db);
            frame.stroke(
                &canvas::Path::line(Point::new(plot.x, y), Point::new(plot.x + plot.width, y)),
                canvas::Stroke::default()
                    .with_color(grid())
                    .with_width(if db == 0.0 { 1.5 } else { 1.0 }),
            );
            if labels && db != 0.0 {
                label(
                    &mut frame,
                    format!("{db:+}"),
                    Point::new(plot.x - 4.0, y),
                    Horizontal::Right,
                );
            }
        }
        for hz in [
            50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0,
        ] {
            let x = x_of(plot, hz);
            frame.stroke(
                &canvas::Path::line(Point::new(x, plot.y), Point::new(x, plot.y + plot.height)),
                canvas::Stroke::default().with_color(grid()).with_width(1.0),
            );
        }
        self.draw_spectrum(&mut frame, plot);
        const STEPS: usize = 240;
        let curve = |step: usize| {
            let hz = hz_at(plot, plot.x + plot.width * step as f32 / STEPS as f32);
            Point::new(
                plot.x + plot.width * step as f32 / STEPS as f32,
                y_of(plot, response_db(self.params, hz)),
            )
        };
        // Each band's own response, between its curve and the 0 dB line:
        // faint, the chosen band's stronger.
        let zero = y_of(plot, 0.0);
        for band in self.enabled() {
            let at = |step: usize| {
                let x = plot.x + plot.width * step as f32 / STEPS as f32;
                Point::new(
                    x,
                    y_of(plot, band_response_db(self.params, band, hz_at(plot, x))),
                )
            };
            let shape = canvas::Path::new(|builder| {
                builder.move_to(Point::new(plot.x, zero));
                for step in 0..=STEPS {
                    builder.line_to(at(step));
                }
                builder.line_to(Point::new(plot.x + plot.width, zero));
                builder.close();
            });
            let chosen = band == self.selected;
            let tint = self.band_color(band);
            frame.fill(
                &shape,
                Color {
                    a: if chosen { 0.28 } else { 0.10 },
                    ..tint
                },
            );
            if chosen {
                frame.stroke(
                    &shape,
                    canvas::Stroke::default()
                        .with_color(Color { a: 0.7, ..tint })
                        .with_width(1.0),
                );
            }
        }
        // The sum of them, in the neutral ink.
        frame.stroke(
            &canvas::Path::new(|builder| {
                builder.move_to(curve(0));
                for step in 1..=STEPS {
                    builder.line_to(curve(step));
                }
            }),
            canvas::Stroke::default()
                .with_color(th::text())
                .with_width(1.8),
        );
        // A numbered node on each enabled band, the chosen one ringed.
        let points = crate::widgets::plot_points::points_for(self, bounds.size());
        let hovered = state.dragging().or_else(|| {
            cursor
                .position_in(bounds)
                .and_then(|at| crate::widgets::plot_points::nearest(&points, at))
        });
        for (index, (band, point)) in self.enabled().into_iter().zip(points).enumerate() {
            if !point.x.is_finite() || !point.y.is_finite() {
                continue;
            }
            let radius = if hovered == Some(index) { 9.5 } else { 8.5 };
            frame.fill(&canvas::Path::circle(point, radius), self.band_color(band));
            frame.stroke(
                &canvas::Path::circle(point, radius),
                canvas::Stroke::default()
                    .with_color(if band == self.selected {
                        th::text()
                    } else {
                        th::bg_dark()
                    })
                    .with_width(if band == self.selected { 1.8 } else { 1.0 }),
            );
            frame.fill_text(canvas::Text {
                content: format!("{}", band + 1),
                position: point,
                color: th::bg_dark(),
                size: 10.0.into(),
                horizontal_alignment: Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_offers_ten_bands_and_one_spare_past_the_last_in_use() {
        let mut params: Vec<f32> = foniq_dsp::parametric_eq::params()
            .iter()
            .map(|d| d.default)
            .collect();
        assert_eq!(shown_bands(&params), 10);
        params[band_param(9, field::ENABLED)] = 1.0;
        assert_eq!(shown_bands(&params), 11);
        params[band_param(23, field::ENABLED)] = 1.0;
        assert_eq!(shown_bands(&params), BANDS);
    }

    #[test]
    fn every_band_has_its_own_valid_colour() {
        let colours: Vec<Color> = (0..BANDS).map(band_color).collect();
        for (band, colour) in colours.iter().enumerate() {
            assert!(
                [colour.r, colour.g, colour.b]
                    .iter()
                    .all(|c| (0.0..=1.0).contains(c)),
                "band {band} is out of range"
            );
            assert!(
                colours[..band].iter().all(|other| other != colour),
                "band {band} repeats a colour"
            );
        }
    }

    #[test]
    fn the_frequency_and_level_scales_invert() {
        let plot = Rectangle::new(Point::new(10.0, 4.0), Size::new(400.0, 200.0));
        for hz in [20.0, 100.0, 1_000.0, 20_000.0] {
            assert!((hz_at(plot, x_of(plot, hz)) / hz - 1.0).abs() < 1e-3);
        }
        for db in [-24.0, -6.0, 0.0, 12.0, 24.0] {
            assert!((db_at(plot, y_of(plot, db)) - db).abs() < 1e-3);
        }
    }

    #[test]
    fn a_point_stands_for_each_enabled_band_and_a_drag_sets_its_frequency_and_gain() {
        use crate::widgets::plot_points::PlotPoints;
        let mut params: Vec<f32> = foniq_dsp::parametric_eq::params()
            .iter()
            .map(|d| d.default)
            .collect();
        params[band_param(4, field::ENABLED)] = 1.0;
        params[band_param(9, field::ENABLED)] = 1.0;
        params[band_param(9, field::KIND)] = 3.0; // a low cut has no gain
        let plot = EqPlot {
            edit: None,
            effect_id: foniq_core::id::EffectId::new(),
            params: &params,
            accent: Color::WHITE,
            bypass: false,
            selected: 4,
            spectrum: &[],
        };
        let size = Size::new(500.0, 240.0);
        assert_eq!(plot.points(size).len(), 2);
        let changes = plot.dragged(size, 0, Point::new(200.0, 100.0));
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].0, band_param(4, field::FREQUENCY));
        assert_eq!(plot.dragged(size, 1, Point::new(200.0, 100.0)).len(), 1);
        assert!(plot.dragged(size, 7, Point::new(0.0, 0.0)).is_empty());
    }
}
