//! Native Spyglass body: the spectrum in third-octave bands beside the
//! loudness and the balance, over Speed, Tilt and Reset. Short of room the
//! controls fold onto a line, then leave the readings the whole body.

use std::time::Instant;

use iced::mouse;
use iced::widget::{canvas, column, container, row, text, Space};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use vibez_core::effect::{AnalyzerMeter, ANALYZER_BANDS, ANALYZER_FLOOR_DB};
use vibez_core::id::TrackId;
use vibez_dsp::spyglass::{band_centre, param, view, SPYGLASS_PARAMS, VIEW_NAMES};

use crate::domains::device_card::{CardPanelState, Spectrum as Bands, SPECTRUM_HISTORY};
use crate::domains::device_levels::ReadingHistory;
use crate::domains::device_params::DeviceSlot;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::state::UiEffect;
use crate::theme as th;
use crate::widgets::device_controls::{
    heading, plot_band, rule, toggle, vertical_rule, Param, LABEL_SIZE,
};
use crate::widgets::device_layout::{KNOB_ROW_H, LINE_H};

const PAD: f32 = 10.0;
const KNOB: f32 = crate::widgets::device_layout::ROW_KNOB;
const HEADING_H: f32 = 14.0;
/// The plot's room under which the knobs fold onto a line.
const PLOT_MIN_H: f32 = 96.0;
/// The plot's room under which the controls leave the card.
const PLOT_SHORT_H: f32 = 72.0;
const READOUT_W: f32 = 92.0;
const LINE_ITEM_W: f32 = 124.0;
const CHOICE_W: f32 = 104.0;
/// The levels the spectrum spans, in decibels.
const TOP_DB: f32 = 0.0;
const BOTTOM_DB: f32 = -72.0;
/// Loudness under this reads as silence.
const SILENT_LUFS: f32 = -70.0;
/// Where the low and the high parts of the balance end and begin, in hertz.
const LOW_BELOW: f64 = 250.0;
const HIGH_FROM: f64 = 4_000.0;

pub const COMPACT_W: f32 = 460.0;
pub const MAX_W: f32 = 960.0;

pub const WIDTHS: crate::widgets::device_chrome::CardWidths =
    crate::widgets::device_chrome::CardWidths {
        compact: COMPACT_W,
        medium: COMPACT_W,
        expanded: COMPACT_W + 160.0,
        max: MAX_W,
    };

/// The heights of the plots and of the controls, none when they have left.
pub fn arrange(height: f32) -> (f32, Option<f32>) {
    for (controls, plot_min) in [(KNOB_ROW_H, PLOT_MIN_H), (LINE_H, PLOT_SHORT_H)] {
        let plots = height - controls - 1.0;
        if plots >= plot_min {
            return (plots, Some(controls));
        }
    }
    (height.max(0.0), None)
}

/// The level of the bands whose centres `wanted` keeps, summed as powers.
pub fn part_db(bands: &[f32; ANALYZER_BANDS], wanted: impl Fn(f64) -> bool) -> f32 {
    let power: f32 = bands
        .iter()
        .enumerate()
        .filter(|(index, level)| wanted(band_centre(*index)) && **level > ANALYZER_FLOOR_DB)
        .map(|(_, level)| 10f32.powf(level / 10.0))
        .sum();
    if power > 0.0 {
        (10.0 * power.log10()).max(ANALYZER_FLOOR_DB)
    } else {
        ANALYZER_FLOOR_DB
    }
}

fn lufs_text(lufs: f32) -> String {
    if lufs > SILENT_LUFS {
        format!("{lufs:.1}")
    } else {
        "-inf".into()
    }
}

fn db_text(db: f32) -> String {
    if db > ANALYZER_FLOOR_DB {
        format!("{db:.1}")
    } else {
        "-inf".into()
    }
}

fn balance_text(db: f32) -> String {
    match db {
        db if db >= 0.05 => format!("R {db:.1}"),
        db if db <= -0.05 => format!("L {:.1}", -db),
        _ => "C".into(),
    }
}

/// How long the spectrogram's span is cut into, one column each.
const COLUMNS: usize = 96;
/// Rows the spectrogram draws between two bands, so that pitches blend.
const ROWS_PER_BAND: usize = 2;
/// The quietest level the spectrogram tells from silence.
const SPECTROGRAM_FLOOR_DB: f32 = -80.0;
/// The room of the colour scale beside the spectrogram.
const SCALE_W: f32 = 30.0;
const SCALE_BAR_W: f32 = 7.0;
/// The spectrogram's colours from silence to full scale, evenly spaced: the
/// "magma" scale, whose brightness rises steadily with the level.
const HEAT: [(u8, u8, u8); 9] = [
    (0, 0, 4),
    (28, 16, 68),
    (79, 18, 123),
    (129, 37, 129),
    (181, 54, 122),
    (229, 80, 100),
    (251, 135, 97),
    (254, 194, 135),
    (252, 253, 191),
];
const LABEL_H: f32 = 10.0;
/// The first band of each of the ten octaves, 31.5 Hz to 16 kHz; each holds
/// three.
const OCTAVE_STARTS: [usize; 10] = [1, 4, 7, 10, 13, 16, 19, 22, 25, 28];

/// Where `level` stands on the spectrogram's colour scale, from 0 to 1.
fn warmth(level: f32) -> f32 {
    ((level - SPECTROGRAM_FLOOR_DB) / (TOP_DB - SPECTROGRAM_FLOOR_DB)).clamp(0.0, 1.0)
}

/// The spectrogram's colour for `share` of its range, from 0 to 1.
pub fn heat(share: f32) -> Color {
    let at = share.clamp(0.0, 1.0) * (HEAT.len() - 1) as f32;
    let below = (at as usize).min(HEAT.len() - 2);
    let t = at - below as f32;
    let (a, b) = (HEAT[below], HEAT[below + 1]);
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) / 255.0;
    Color::from_rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

/// The ten octave levels of `bands`, each the sum of its three as powers.
pub fn octaves(bands: &Bands) -> [f32; 10] {
    OCTAVE_STARTS.map(|start| {
        let (low, high) = (band_centre(start), band_centre(start + 2));
        part_db(bands, |hz| hz >= low * 0.99 && hz <= high * 1.01)
    })
}

/// The highest level each band reached among `spectra`.
pub fn held<'a>(spectra: impl Iterator<Item = &'a Bands>) -> Bands {
    spectra.fold([ANALYZER_FLOOR_DB; ANALYZER_BANDS], |mut held, bands| {
        for (held, &level) in held.iter_mut().zip(bands) {
            *held = held.max(level);
        }
        held
    })
}

/// `history` cut into [`COLUMNS`] stretches of its span ending at `now`,
/// oldest first, each the loudest of its readings, `None` without any.
fn columns(history: &ReadingHistory<Bands>, now: Instant) -> Vec<Option<Bands>> {
    let mut columns: Vec<Option<Bands>> = vec![None; COLUMNS];
    for (at, bands) in history.iter() {
        let age = now.saturating_duration_since(*at).as_secs_f32();
        let share = age / SPECTRUM_HISTORY.as_secs_f32();
        if share >= 1.0 {
            continue;
        }
        let column = &mut columns[COLUMNS - 1 - (share * COLUMNS as f32) as usize];
        *column = Some(held(column.iter().chain(std::iter::once(bands))));
    }
    columns
}

struct SpectrumPlot<'a> {
    view: usize,
    bands_db: Bands,
    history: &'a ReadingHistory<Bands>,
    now: Instant,
    tilt: f32,
    accent: Color,
}

impl SpectrumPlot<'_> {
    /// Where `level` of band `centre` stands, from 1 at the top of the plot
    /// to 0 at its bottom, tilted as shown.
    fn share(&self, level: f32, centre: f64) -> f32 {
        if level <= ANALYZER_FLOOR_DB {
            return 0.0;
        }
        let tilted = level + self.tilt * (centre / 1_000.0).log2() as f32;
        ((tilted - BOTTOM_DB) / (TOP_DB - BOTTOM_DB)).clamp(0.0, 1.0)
    }

    /// Bars side by side filling `width`, from `levels` and their centres.
    fn bars(&self, frame: &mut canvas::Frame, size: Size, levels: &[(f32, f64)]) {
        let step = size.width / levels.len() as f32;
        for (index, &(level, centre)) in levels.iter().enumerate() {
            let tall = size.height * self.share(level, centre);
            if tall > 0.0 {
                frame.fill_rectangle(
                    Point::new(index as f32 * step + 0.5, size.height - tall),
                    Size::new((step - 1.0).max(1.0), tall),
                    self.accent,
                );
            }
        }
    }

    fn thirds(&self) -> Vec<(f32, f64)> {
        self.bands_db
            .iter()
            .enumerate()
            .map(|(index, &level)| (level, band_centre(index)))
            .collect()
    }

    fn curve(&self, frame: &mut canvas::Frame, size: Size) {
        let step = size.width / ANALYZER_BANDS as f32;
        let points: Vec<Point> = self
            .thirds()
            .into_iter()
            .enumerate()
            .map(|(index, (level, centre))| {
                Point::new(
                    (index as f32 + 0.5) * step,
                    size.height * (1.0 - self.share(level, centre)),
                )
            })
            .collect();
        let (first, last) = (points[0], points[points.len() - 1]);
        let trace = |builder: &mut canvas::path::Builder| {
            for &point in &points[1..] {
                builder.line_to(point);
            }
        };
        let area = canvas::Path::new(|builder| {
            builder.move_to(Point::new(first.x, size.height));
            builder.line_to(first);
            trace(builder);
            builder.line_to(Point::new(last.x, size.height));
            builder.close();
        });
        frame.fill(&area, th::with_alpha(self.accent, 0.25));
        let line = canvas::Path::new(|builder| {
            builder.move_to(first);
            trace(builder);
        });
        frame.stroke(
            &line,
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(1.5),
        );
    }

    /// The bars now, and a mark where each band peaked over the history.
    fn peaks(&self, frame: &mut canvas::Frame, size: Size) {
        self.bars(frame, size, &self.thirds());
        let held = held(self.history.iter().map(|(_, bands)| bands));
        let step = size.width / ANALYZER_BANDS as f32;
        for (index, &level) in held.iter().enumerate() {
            let tall = size.height * self.share(level, band_centre(index));
            if tall > 0.0 {
                frame.fill_rectangle(
                    Point::new(index as f32 * step + 0.5, (size.height - tall).max(0.0)),
                    Size::new((step - 1.0).max(1.0), 2.0),
                    th::text(),
                );
            }
        }
    }

    /// Time runs left to right, pitch bottom to top, level from dark to
    /// light through the colours of [`HEAT`].
    fn spectrogram(&self, frame: &mut canvas::Frame, size: Size) {
        let rows = (ANALYZER_BANDS - 1) * ROWS_PER_BAND + 1;
        let column_w = size.width / COLUMNS as f32;
        let row_h = size.height / rows as f32;
        frame.fill_rectangle(Point::ORIGIN, size, heat(0.0));
        for (x, bands) in columns(self.history, self.now).iter().enumerate() {
            let Some(bands) = bands else {
                continue;
            };
            // Untilted, so each colour reads as the scale beside it says.
            let warmth = bands.map(warmth);
            for row in 0..rows {
                let (band, step) = (row / ROWS_PER_BAND, row % ROWS_PER_BAND);
                let above = warmth[(band + 1).min(ANALYZER_BANDS - 1)];
                let share =
                    warmth[band] + (above - warmth[band]) * step as f32 / ROWS_PER_BAND as f32;
                if share > 0.0 {
                    frame.fill_rectangle(
                        Point::new(
                            x as f32 * column_w,
                            size.height - (row as f32 + 1.0) * row_h,
                        ),
                        Size::new(column_w + 0.5, row_h + 0.5),
                        heat(share),
                    );
                }
            }
        }
    }

    /// What each colour stands for, in decibels, in the room from `left`.
    fn colour_scale(&self, frame: &mut canvas::Frame, left: f32, height: f32) {
        const STEPS: usize = 40;
        let step_h = height / STEPS as f32;
        for step in 0..STEPS {
            frame.fill_rectangle(
                Point::new(left, height - (step as f32 + 1.0) * step_h),
                Size::new(SCALE_BAR_W, step_h + 0.5),
                heat(step as f32 / (STEPS - 1) as f32),
            );
        }
        for db in [0.0, -40.0, SPECTROGRAM_FLOOR_DB] {
            let share = (db - SPECTROGRAM_FLOOR_DB) / (TOP_DB - SPECTROGRAM_FLOOR_DB);
            frame.fill_text(canvas::Text {
                content: format!("{db:.0}"),
                position: Point::new(left + SCALE_BAR_W + 3.0, height * (1.0 - share)),
                color: th::text_dim(),
                size: 8.0.into(),
                vertical_alignment: if db == 0.0 {
                    iced::alignment::Vertical::Top
                } else if db == SPECTROGRAM_FLOOR_DB {
                    iced::alignment::Vertical::Bottom
                } else {
                    iced::alignment::Vertical::Center
                },
                ..canvas::Text::default()
            });
        }
    }
}

impl canvas::Program<Message> for SpectrumPlot<'_> {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let size = Size::new(bounds.width, (bounds.height - LABEL_H).max(1.0));
        frame.fill_rectangle(Point::ORIGIN, size, th::fader_track());
        let label = |frame: &mut canvas::Frame, content: &str, position, align, vertical| {
            frame.fill_text(canvas::Text {
                content: content.into(),
                position,
                color: th::text_dim(),
                size: 8.0.into(),
                horizontal_alignment: align,
                vertical_alignment: vertical,
                ..canvas::Text::default()
            });
        };
        use iced::alignment::{Horizontal, Vertical};
        if self.view == view::SPECTROGRAM {
            const NAMES_W: f32 = 20.0;
            let plot = Size::new((size.width - NAMES_W - SCALE_W).max(1.0), size.height);
            frame.fill_rectangle(Point::ORIGIN, size, th::bg_surface());
            frame.with_save(|frame| {
                frame.translate(iced::Vector::new(NAMES_W, 0.0));
                self.spectrogram(frame, plot);
            });
            self.colour_scale(&mut frame, NAMES_W + plot.width + 5.0, plot.height);
            let band_h = plot.height / ANALYZER_BANDS as f32;
            for (index, name) in [
                (2, "31"),
                (7, "100"),
                (12, "315"),
                (17, "1k"),
                (22, "3k"),
                (27, "10k"),
            ] {
                let y = plot.height - (index as f32 + 0.5) * band_h;
                label(
                    &mut frame,
                    name,
                    Point::new(NAMES_W - 3.0, y),
                    Horizontal::Right,
                    Vertical::Center,
                );
            }
            let seconds = format!("-{} s", SPECTRUM_HISTORY.as_secs());
            for (name, x, align) in [
                (seconds.as_str(), NAMES_W, Horizontal::Left),
                ("0 s", NAMES_W + plot.width, Horizontal::Right),
            ] {
                label(
                    &mut frame,
                    name,
                    Point::new(x, bounds.height),
                    align,
                    Vertical::Bottom,
                );
            }
            return vec![frame.into_geometry()];
        }
        for line in 1..6 {
            let db = -12.0 * line as f32;
            frame.fill_rectangle(
                Point::new(0.0, size.height * (TOP_DB - db) / (TOP_DB - BOTTOM_DB)),
                Size::new(size.width, 1.0),
                th::blend(th::fader_track(), th::text_dim(), 0.18),
            );
        }
        // Where 100 Hz, 1 kHz and 10 kHz stand across the plot, in bars.
        let (count, marks) = match self.view {
            view::OCTAVES => (10.0, [(2.2, "125"), (5.5, "1k"), (8.5, "8k")]),
            _ => (
                ANALYZER_BANDS as f32,
                [(7.5, "100"), (17.5, "1k"), (27.5, "10k")],
            ),
        };
        match self.view {
            view::OCTAVES => {
                let levels: Vec<(f32, f64)> = octaves(&self.bands_db)
                    .into_iter()
                    .zip(OCTAVE_STARTS.map(|start| band_centre(start + 1)))
                    .collect();
                self.bars(&mut frame, size, &levels);
            }
            view::CURVE => self.curve(&mut frame, size),
            view::PEAKS => self.peaks(&mut frame, size),
            _ => self.bars(&mut frame, size, &self.thirds()),
        }
        for (at, name) in marks {
            let at = if self.view == view::OCTAVES {
                // The octave bars' own middles.
                f32::floor(at) + 0.5
            } else {
                at
            };
            label(
                &mut frame,
                name,
                Point::new(at / count * size.width, bounds.height),
                Horizontal::Center,
                Vertical::Bottom,
            );
        }
        vec![frame.into_geometry()]
    }
}

pub struct SpyglassView<'a> {
    pub track_id: TrackId,
    pub effect: &'a UiEffect,
    pub accent: Color,
    pub panel: &'a CardPanelState,
    pub entry: Option<&'a ValueEntry>,
    pub now: Instant,
}

impl<'a> SpyglassView<'a> {
    fn accent(&self) -> Color {
        if self.effect.bypass {
            th::text_muted()
        } else {
            self.accent
        }
    }

    fn param(&self, index: usize) -> Param<'a> {
        Param::new(self.track_id, self.effect, index, self.accent(), self.entry)
    }

    fn value(&self, index: usize) -> f32 {
        self.effect
            .params
            .get(index)
            .copied()
            .unwrap_or(SPYGLASS_PARAMS[index].default)
    }

    fn view_choice(&self) -> usize {
        (self.value(param::VIEW).round().max(0.0) as usize).min(VIEW_NAMES.len() - 1)
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let (plots, controls) = arrange(size.height);
        let mut body = column![self.plots(plots)];
        if let Some(height) = controls {
            body = body.push(rule()).push(self.controls(height));
        }
        body.width(Length::Fill).height(Length::Fill).into()
    }

    fn plots(&self, height: f32) -> Element<'a, Message> {
        let meter = self.panel.analysis;
        let spectrum = column![
            container(heading(format!(
                "Spectrum · {}",
                VIEW_NAMES[self.view_choice()]
            )))
            .height(HEADING_H),
            canvas(SpectrumPlot {
                view: self.view_choice(),
                history: &self.panel.spectra,
                now: self.now,
                bands_db: meter.map_or([ANALYZER_FLOOR_DB; ANALYZER_BANDS], |m| m.bands_db),
                tilt: self.value(param::TILT),
                accent: self.accent(),
            })
            .width(Length::Fill)
            .height(Length::Fill),
        ]
        .spacing(4)
        .width(Length::Fill);
        let read = |of: fn(&AnalyzerMeter) -> String| {
            meter.map_or_else(|| "-".to_string(), |meter| of(&meter))
        };
        let loudness = readouts(
            "LUFS",
            [
                ("M", read(|m| lufs_text(m.momentary_lufs))),
                ("S", read(|m| lufs_text(m.short_term_lufs))),
                ("I", read(|m| lufs_text(m.integrated_lufs))),
                ("Peak", read(|m| db_text(m.peak_db))),
            ]
            .into(),
        );
        let balance = readouts(
            "Balance",
            [
                (
                    "Low",
                    read(|m| db_text(part_db(&m.bands_db, |hz| hz < LOW_BELOW))),
                ),
                (
                    "Mid",
                    read(|m| {
                        db_text(part_db(&m.bands_db, |hz| {
                            (LOW_BELOW..HIGH_FROM).contains(&hz)
                        }))
                    }),
                ),
                (
                    "High",
                    read(|m| db_text(part_db(&m.bands_db, |hz| hz >= HIGH_FROM))),
                ),
                ("L/R", read(|m| balance_text(m.balance_db))),
                ("Corr", read(|m| format!("{:+.2}", m.correlation))),
            ]
            .into(),
        );
        plot_band(
            row![spectrum, vertical_rule(), loudness, balance].spacing(8),
            height,
            PAD,
        )
    }

    fn controls(&self, height: f32) -> Element<'a, Message> {
        let short = height < KNOB_ROW_H;
        let choice = container(self.param(param::VIEW).choices(&VIEW_NAMES, 0)).width(CHOICE_W);
        let choice: Element<'a, Message> = if short {
            choice.into()
        } else {
            column![heading("View"), choice].spacing(4).into()
        };
        let mut line = row![choice].spacing(8).align_y(Alignment::Center);
        for index in [param::SPEED, param::TILT] {
            let knob = if short {
                self.param(index).line_item()
            } else {
                self.param(index).column(KNOB)
            };
            line = line.push(
                container(knob)
                    .width(Length::Fill)
                    .max_width(LINE_ITEM_W)
                    .align_x(Alignment::Center),
            );
        }
        let again = if self.value(param::RESET) >= 0.5 {
            0.0
        } else {
            1.0
        };
        let reset = toggle(
            text("Reset").size(LABEL_SIZE).into(),
            false,
            DeviceSlot::Effect(self.effect.id).set(self.track_id, param::RESET, again),
            self.accent(),
        );
        line = line.push(Space::with_width(Length::Fill)).push(reset);
        container(line)
            .padding([if short { 0.0 } else { 4.0 }, PAD])
            .height(height)
            .center_y(height)
            .into()
    }
}

/// A heading over names and their values.
fn readouts<'a>(title: &'a str, lines: Vec<(&'a str, String)>) -> Element<'a, Message> {
    let mut list = column![container(heading(title)).height(HEADING_H)].spacing(1);
    for (name, value) in lines {
        list = list.push(row![
            text(name).size(9).color(th::text_dim()),
            Space::with_width(Length::Fill),
            text(value).size(9).color(th::text()),
        ]);
    }
    list.width(READOUT_W).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_supported_height_fits_the_card() {
        for height in (56..=420).step_by(2).map(|height| height as f32) {
            let (plots, controls) = arrange(height);
            let used = plots + controls.map_or(0.0, |controls| controls + 1.0);
            assert!(used <= height + 0.01, "{height}: {plots} {controls:?}");
            assert!(controls.is_none_or(|controls| controls >= LINE_H && plots >= PLOT_SHORT_H));
        }
        assert_eq!(arrange(300.0).1, Some(KNOB_ROW_H));
    }

    #[test]
    fn the_parts_of_the_balance_add_their_bands_as_powers() {
        let mut bands = [ANALYZER_FLOOR_DB; ANALYZER_BANDS];
        assert_eq!(part_db(&bands, |_| true), ANALYZER_FLOOR_DB);
        // Two equal bands are 3 dB above one.
        bands[2] = -20.0;
        bands[3] = -20.0;
        let low = part_db(&bands, |hz| hz < LOW_BELOW);
        assert!((low - -16.99).abs() < 0.01, "{low}");
        assert_eq!(part_db(&bands, |hz| hz >= HIGH_FROM), ANALYZER_FLOOR_DB);
    }

    #[test]
    fn an_octave_adds_its_three_bands_and_peaks_keep_the_highest() {
        let mut bands = [ANALYZER_FLOOR_DB; ANALYZER_BANDS];
        // The 1 kHz octave holds bands 16 to 18, and no neighbour.
        bands[15..=19].fill(-20.0);
        let levels = octaves(&bands);
        assert!((levels[5] - -15.23).abs() < 0.01, "{levels:?}");
        assert!((levels[4] - -20.0).abs() < 0.01 && (levels[6] - -20.0).abs() < 0.01);
        assert_eq!(levels[0], ANALYZER_FLOOR_DB);

        let mut louder = bands;
        louder[17] = -6.0;
        let held = held([bands, louder, bands].iter());
        assert_eq!(
            (held[17], held[16], held[0]),
            (-6.0, -20.0, ANALYZER_FLOOR_DB)
        );
    }

    #[test]
    fn the_spectrogram_places_readings_by_their_age() {
        let start = Instant::now();
        let now = start + SPECTRUM_HISTORY * 2;
        let history: ReadingHistory<Bands> = [
            (start, [-3.0; ANALYZER_BANDS]),
            (now - SPECTRUM_HISTORY / 2, [-12.0; ANALYZER_BANDS]),
            (now, [-24.0; ANALYZER_BANDS]),
        ]
        .into_iter()
        .collect();
        let columns = columns(&history, now);
        assert_eq!(columns.len(), COLUMNS);
        assert_eq!(columns[COLUMNS - 1].unwrap()[0], -24.0);
        assert_eq!(columns[COLUMNS / 2 - 1].unwrap()[0], -12.0);
        // The reading older than the span is not drawn.
        assert_eq!(columns.iter().flatten().count(), 2);
    }

    #[test]
    fn the_spectrogram_s_colours_rise_from_dark_to_light() {
        assert_eq!(heat(0.0), Color::from_rgb8(0, 0, 4));
        assert_eq!(heat(1.0), Color::from_rgb8(252, 253, 191));
        assert_eq!(heat(2.0), heat(1.0));
        let luminance = |c: Color| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
        let mut previous = -1.0;
        for step in 0..=100 {
            let now = luminance(heat(step as f32 / 100.0));
            assert!(now >= previous, "{step}");
            previous = now;
        }
    }

    #[test]
    fn readings_are_named_by_their_side_and_silence() {
        assert_eq!(balance_text(-3.0), "L 3.0");
        assert_eq!(balance_text(1.25), "R 1.2");
        assert_eq!(balance_text(0.0), "C");
        assert_eq!(lufs_text(f32::NEG_INFINITY), "-inf");
        assert_eq!(db_text(ANALYZER_FLOOR_DB), "-inf");
    }
}
