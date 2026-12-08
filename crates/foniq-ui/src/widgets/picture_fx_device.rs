//! Cards for the Vocoder, the Cabinet, Vinyl and the Convolution Reverb: a
//! picture of the device above its knobs. The Vocoder shows its bands as
//! Live's does, the Cabinet a guitar amp's speaker cabinet with its
//! microphone, Vinyl a record that turns while the song plays, and the
//! Convolution Reverb its impulse response beside its wet EQ, as Cubase's
//! REVerence does.
//!
//! The Vocoder's Carrier and the Cabinet's model are picked from a list, as
//! Live's Vocoder picks its carrier, rather than turned to a notch.

use foniq_core::id::TrackId;
use iced::mouse;
use iced::widget::{canvas, column, container, row};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Size, Vector};

use crate::domains::device_params::DeviceParams;
use crate::domains::param_entry::ValueEntry;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::device_chrome::CardWidths;
use crate::widgets::device_controls::{heading, plot_band, rule, Param};
use crate::widgets::device_layout::{stack, KNOB_ROW_H};

const PAD: f32 = 10.0;
const PLOT_MIN_H: f32 = 80.0;
const KNOB: f32 = crate::widgets::device_layout::ROW_KNOB;
const COL_W: f32 = 64.0;
const GAP: f32 = 6.0;
const LINE_ITEM_W: f32 = 124.0;
const LINE_GAP: f32 = 12.0;
/// Room for the header: the whole name, a preset's name and every action.
const HEADER_W: f32 = 380.0;
/// The Vocoder's carriers, by their `carrier` value.
const CARRIERS: [&str; 3] = ["Noise", "Saw", "Sidechain"];
/// Columns a list takes in a row of knobs: its longest name needs two.
const CHOICE_COLUMNS: usize = 2;

/// Which device the card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    Vocoder,
    Cabinet,
    Vinyl,
    Convolution,
}

impl Picture {
    /// The knobs in each row of the card.
    fn rows(self) -> &'static [&'static [usize]] {
        match self {
            Self::Vocoder => {
                use foniq_dsp::vocoder::param::*;
                &[
                    &[CARRIER, PITCH, BANDS, LOW, HIGH],
                    &[FORMANT, ATTACK, RELEASE, GAIN, MIX],
                ]
            }
            Self::Cabinet => {
                use foniq_dsp::cabinet::param::*;
                &[&[MODEL, MIC, DISTANCE, OUTPUT, MIX]]
            }
            Self::Vinyl => {
                use foniq_dsp::vinyl::param::*;
                &[
                    &[TRACING, TRACING_FREQUENCY, PINCH, WOW],
                    &[CRACKLE, DENSITY, AGE, MIX],
                ]
            }
            // The space and its shape first, Mix last; the EQ and the
            // output below, as REVerence lays its sections out.
            Self::Convolution => {
                use foniq_dsp::convolution::param::*;
                &[
                    &[
                        SPACE,
                        PRE_DELAY,
                        TIME,
                        SIZE,
                        ER_TAIL_SPLIT,
                        ER_TAIL_MIX,
                        WIDTH,
                        MIX,
                    ],
                    &[
                        REVERSE, LOW_FREQ, LOW_GAIN, MID_FREQ, MID_GAIN, HIGH_FREQ, HIGH_GAIN,
                        OUTPUT,
                    ],
                ]
            }
        }
    }

    /// A parameter turned on and off rather than turned, with its label.
    fn switch(self, index: usize) -> Option<&'static str> {
        match self {
            Self::Convolution if index == foniq_dsp::convolution::param::REVERSE => Some("Reverse"),
            _ => None,
        }
    }

    /// The names of a parameter picked from a list rather than a knob.
    fn choices(self, index: usize) -> Option<&'static [&'static str]> {
        match self {
            Self::Vocoder if index == foniq_dsp::vocoder::param::CARRIER => Some(&CARRIERS),
            Self::Cabinet if index == foniq_dsp::cabinet::param::MODEL => {
                Some(&foniq_dsp::cabinet::MODELS)
            }
            Self::Convolution if index == foniq_dsp::convolution::param::SPACE => {
                Some(&foniq_dsp::convolution::SPACES)
            }
            _ => None,
        }
    }

    /// Knob columns a row takes, a list counting for [`CHOICE_COLUMNS`].
    fn columns(self, row: &[usize]) -> usize {
        row.iter()
            .map(|&index| {
                if self.choices(index).is_some() {
                    CHOICE_COLUMNS
                } else {
                    1
                }
            })
            .sum()
    }

    pub fn widths(self) -> CardWidths {
        let widest = self
            .rows()
            .iter()
            .map(|row| self.columns(row))
            .max()
            .unwrap_or(1) as f32;
        let knobs = PAD * 2.0 + widest * COL_W + (widest - 1.0) * GAP;
        CardWidths {
            compact: knobs.max(HEADER_W),
            medium: knobs.max(HEADER_W),
            expanded: HEADER_W,
            // The response and the EQ side by side read better wide.
            max: if self == Self::Convolution {
                1000.0
            } else {
                520.0
            },
        }
    }
}

pub struct PictureFxView<'a> {
    pub picture: Picture,
    pub track_id: TrackId,
    pub device: DeviceParams<'a>,
    pub accent: Color,
    pub entry: Option<&'a ValueEntry>,
    /// How far the song has played, in seconds: the record turns with it.
    pub seconds: f64,
    /// What the device has lately measured: the Vocoder's level in each band.
    pub scope: Option<foniq_core::effect::ScopeMeter>,
}

impl<'a> PictureFxView<'a> {
    fn value(&self, index: usize) -> f32 {
        self.device
            .params
            .get(index)
            .copied()
            .or_else(|| self.device.descriptors.get(index).map(|d| d.default))
            .unwrap_or(0.0)
    }

    /// The effect a drag of the picture's points edits.
    fn edit(&self) -> crate::widgets::plot_points::Edit {
        match self.device.slot {
            crate::domains::device_params::DeviceSlot::Effect(effect_id) => {
                Some((self.track_id, effect_id))
            }
            _ => None,
        }
    }

    fn param(&self, index: usize, accent: Color) -> Param<'a> {
        Param::new(self.track_id, self.device, index, accent, self.entry)
    }

    pub fn view(self, size: Size) -> Element<'a, Message> {
        let accent = if self.device.bypass {
            th::text_muted()
        } else {
            self.accent
        };
        let rows = self.picture.rows();
        let knob_rows = rows.len() as f32;
        let below = size.height.max(0.0);
        // Room for every knob row, then the picture with what is left.
        let stack = stack(
            (below - (knob_rows - 1.0) * KNOB_ROW_H).max(0.0),
            None,
            PLOT_MIN_H,
        );
        let knobs: Element<'a, Message> = if stack.knob_row < KNOB_ROW_H {
            let mut line = row![].spacing(LINE_GAP).align_y(Alignment::Center);
            let mut room = size.width - PAD * 2.0;
            for &index in rows.iter().flat_map(|row| row.iter()) {
                if LINE_ITEM_W > room {
                    break;
                }
                room -= LINE_ITEM_W + LINE_GAP;
                let param = self.param(index, accent);
                line = line.push(
                    match (self.picture.choices(index), self.picture.switch(index)) {
                        (Some(names), _) => {
                            container(param.choices(names, 0)).width(LINE_ITEM_W).into()
                        }
                        (None, Some(label)) => {
                            container(param.switch(label)).width(LINE_ITEM_W).into()
                        }
                        (None, None) => param.line_item(),
                    },
                );
            }
            container(line)
                .padding([0.0, PAD])
                .width(Length::Fill)
                .height(stack.knob_row)
                .center_y(stack.knob_row)
                .into()
        } else {
            let mut lines = column![];
            for indices in rows {
                let mut knobs = row![].spacing(GAP).align_y(Alignment::Center);
                for &index in *indices {
                    let param = self.param(index, accent);
                    knobs = knobs.push(
                        match (self.picture.choices(index), self.picture.switch(index)) {
                            (None, Some(label)) => {
                                container(param.switch(label)).width(COL_W).center_x(COL_W)
                            }
                            (Some(names), _) => container(
                                column![heading(param.name()), param.choices(names, 0)]
                                    .spacing(4)
                                    .align_x(Alignment::Center),
                            )
                            .width(
                                COL_W * CHOICE_COLUMNS as f32 + GAP * (CHOICE_COLUMNS - 1) as f32,
                            ),
                            (None, None) => container(param.column(KNOB)).width(COL_W),
                        },
                    );
                }
                lines = lines.push(
                    container(knobs)
                        .padding([4.0, PAD])
                        .width(Length::Fill)
                        .height(KNOB_ROW_H)
                        .center_x(Length::Fill)
                        .center_y(KNOB_ROW_H),
                );
            }
            lines.into()
        };
        let mut body = column![];
        if stack.plots > 0.0 {
            let drawing: Element<'a, Message> = match self.picture {
                Picture::Vocoder => {
                    use foniq_dsp::vocoder::param::*;
                    let carrier = match self.value(CARRIER).round() as usize {
                        foniq_dsp::vocoder::carrier::NOISE => "Noise",
                        foniq_dsp::vocoder::carrier::SIDECHAIN => "Sidechain",
                        _ => "Saw",
                    };
                    column![
                        heading(format!("Carrier: {carrier}")),
                        canvas(VocoderBands {
                            edit: self.edit(),
                            bands: self.value(BANDS).round() as usize,
                            low: self.value(LOW),
                            high: self.value(HIGH),
                            formant: self.value(FORMANT),
                            scope: self.scope,
                            accent,
                        })
                        .width(Length::Fill)
                        .height(Length::Fill),
                    ]
                    .spacing(2)
                    .into()
                }
                Picture::Cabinet => {
                    use foniq_dsp::cabinet::param::*;
                    let model = (self.value(MODEL).round() as usize)
                        .min(foniq_dsp::cabinet::MODELS.len() - 1);
                    canvas(Cabinet {
                        edit: self.edit(),
                        model,
                        mic: self.value(MIC),
                        distance: self.value(DISTANCE),
                        accent,
                    })
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
                }
                Picture::Convolution => {
                    use crate::widgets::convolution_display::{EqDisplay, ImpulseDisplay};
                    let params: Vec<f32> = (0..foniq_dsp::convolution::param::COUNT)
                        .map(|index| self.value(index))
                        .collect();
                    let space = foniq_dsp::convolution::SPACES[(self
                        .value(foniq_dsp::convolution::param::SPACE)
                        .round()
                        .max(0.0)
                        as usize)
                        .min(foniq_dsp::convolution::SPACES.len() - 1)];
                    let edit = self.edit();
                    row![
                        column![
                            heading(format!("{space} · Impulse response (dB)")),
                            canvas(ImpulseDisplay {
                                edit,
                                params: params.clone(),
                                accent,
                            })
                            .width(Length::Fill)
                            .height(Length::Fill),
                        ]
                        .spacing(2)
                        .width(Length::FillPortion(3)),
                        column![
                            heading("Wet EQ (dB)"),
                            canvas(EqDisplay {
                                edit,
                                params,
                                accent,
                            })
                            .width(Length::Fill)
                            .height(Length::Fill),
                        ]
                        .spacing(2)
                        .width(Length::FillPortion(2)),
                    ]
                    .spacing(GAP)
                    .into()
                }
                Picture::Vinyl => {
                    use foniq_dsp::vinyl::param::*;
                    canvas(Record {
                        turns: self.seconds * RPM / 60.0,
                        crackle: self.value(CRACKLE),
                        age: self.value(AGE),
                        wow: self.value(WOW),
                        accent,
                    })
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
                }
            };
            body = body.push(plot_band(drawing, stack.plots, PAD)).push(rule());
        }
        body.push(knobs)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// A record's speed.
const RPM: f64 = 33.333;

/// The Vocoder's filter bank, as Live draws it: each band a bump on a
/// frequency scale, the carrier's moved by Formant beside the modulator's.
pub struct VocoderBands {
    /// The device a drag of the plot's points edits.
    pub edit: crate::widgets::plot_points::Edit,
    pub bands: usize,
    pub low: f32,
    pub high: f32,
    pub formant: f32,
    /// The level of each band of the modulator, as the device measures it.
    pub scope: Option<foniq_core::effect::ScopeMeter>,
    pub accent: Color,
}

/// How full each of `bands` bands of the Vocoder is, 0 to 1, from a reading
/// made with that many bands; `None` for no reading or one made under
/// another number of bands (the knob has just moved).
fn band_fullness(
    scope: Option<&foniq_core::effect::ScopeMeter>,
    bands: usize,
) -> Option<[f32; foniq_dsp::vocoder::MAX_BANDS]> {
    let scope = scope?;
    let bands = bands.clamp(4, foniq_dsp::vocoder::MAX_BANDS);
    if usize::from(scope.head) != bands {
        return None;
    }
    let mut fullness = [0.0; foniq_dsp::vocoder::MAX_BANDS];
    for (slot, peak) in fullness.iter_mut().zip(&scope.peaks).take(bands) {
        *slot = f32::from(*peak) / 255.0;
    }
    Some(fullness)
}

/// Where `hz` falls across `width`, on a log scale from 40 Hz to 18 kHz.
fn frequency_x(hz: f32, width: f32) -> f32 {
    let (low, high) = (40f32.ln(), 18_000f32.ln());
    (hz.max(1.0).ln() - low) / (high - low) * width
}

impl VocoderBands {
    /// The bands' frequencies: lowest, highest, the step between two, and
    /// the Formant shift, as the drawing reads them.
    fn spread(&self) -> (f32, f32, f32, f32) {
        let bands = self.bands.clamp(4, foniq_dsp::vocoder::MAX_BANDS);
        let low = self.low.max(20.0);
        let high = self.high.max(low * 2.0);
        let ratio = (high / low).powf(1.0 / (bands - 1) as f32);
        (low, high, ratio, 2f32.powf(self.formant / 12.0))
    }

    /// The middle band's centre before Formant moves it.
    fn middle(&self) -> f32 {
        let (low, high, _, _) = self.spread();
        (low * high).sqrt()
    }
}

/// Where `x` falls on the drawing's frequency scale; inverse of
/// [`frequency_x`].
fn frequency_at(x: f32, width: f32) -> f32 {
    let (low, high) = (40f32.ln(), 18_000f32.ln());
    (low + (x / width.max(1.0)).clamp(0.0, 1.0) * (high - low)).exp()
}

/// Low and High at the top of their lines, Formant on the middle carrier
/// band: each moves across, as its knob turns.
impl crate::widgets::plot_points::PlotPoints for VocoderBands {
    fn edit(&self) -> crate::widgets::plot_points::Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        let floor = size.height - 12.0;
        let (low, high, _, shift) = self.spread();
        vec![
            Point::new(frequency_x(low, size.width), floor * 0.15),
            Point::new(frequency_x(high, size.width), floor * 0.15),
            Point::new(frequency_x(self.middle() * shift, size.width), floor * 0.55),
        ]
    }

    fn dragged(&self, size: Size, index: usize, at: Point) -> Vec<(usize, f32)> {
        use foniq_dsp::vocoder::{param, VOCODER_PARAMS};
        let hz = frequency_at(at.x, size.width);
        let (index, value) = match index {
            0 => (param::LOW, hz),
            1 => (param::HIGH, hz),
            _ => (param::FORMANT, 12.0 * (hz / self.middle()).log2()),
        };
        let range = &VOCODER_PARAMS[index];
        vec![(index, value.clamp(range.min, range.max))]
    }
}

impl canvas::Program<Message> for VocoderBands {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut crate::widgets::plot_points::PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        crate::widgets::plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let floor = h - 12.0;
        for hz in [100.0, 1_000.0, 10_000.0] {
            let x = frequency_x(hz, w);
            frame.stroke(
                &canvas::Path::line(Point::new(x, 0.0), Point::new(x, floor)),
                canvas::Stroke::default()
                    .with_color(th::border())
                    .with_width(1.0),
            );
            frame.fill_text(canvas::Text {
                content: if hz >= 1_000.0 {
                    format!("{}k", hz as u32 / 1_000)
                } else {
                    format!("{hz:.0}")
                },
                position: Point::new(x, h - 5.0),
                color: th::text_muted(),
                size: iced::Pixels(8.0),
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        let bands = self.bands.clamp(4, foniq_dsp::vocoder::MAX_BANDS);
        let low = self.low.max(20.0);
        let high = self.high.max(low * 2.0);
        let ratio = (high / low).powf(1.0 / (bands - 1) as f32);
        let shift = 2f32.powf(self.formant / 12.0);
        // A band's bump: a raised cosine one band wide each side.
        let bump =
            |centre: f32, color: Color, fill: bool, fullness: f32, frame: &mut canvas::Frame| {
                let x0 = frequency_x(centre / ratio, w);
                let x1 = frequency_x(centre * ratio, w);
                // A band as full as the modulator makes it reaches the top.
                let top = floor - (floor - floor * 0.15) * fullness.clamp(0.0, 1.0);
                let path = canvas::Path::new(|builder| {
                    builder.move_to(Point::new(x0, floor));
                    for step in 0..=16 {
                        let t = step as f32 / 16.0;
                        let x = x0 + (x1 - x0) * t;
                        let rise = 0.5 - 0.5 * (std::f32::consts::TAU * t).cos();
                        builder.line_to(Point::new(x, floor - (floor - top) * rise));
                    }
                    builder.line_to(Point::new(x1, floor));
                });
                if fill {
                    frame.fill(&path, th::with_alpha(color, 0.18));
                }
                frame.stroke(
                    &path,
                    canvas::Stroke::default().with_color(color).with_width(1.0),
                );
            };
        // Without a reading the bands are drawn full, as the filter bank.
        let fullness = band_fullness(self.scope.as_ref(), bands);
        for band in 0..bands {
            let centre = low * ratio.powi(band as i32);
            bump(
                centre,
                th::with_alpha(th::text_dim(), 0.7),
                false,
                1.0,
                &mut frame,
            );
            let level = fullness.map_or(1.0, |levels| levels[band]);
            bump(centre * shift, self.accent, true, level, &mut frame);
        }
        // Low and High, the range the bands fill.
        for edge in [low, high] {
            let x = frequency_x(edge, w);
            frame.stroke(
                &canvas::Path::line(Point::new(x, 0.0), Point::new(x, floor)),
                canvas::Stroke::default()
                    .with_color(th::with_alpha(self.accent, 0.8))
                    .with_width(1.5),
            );
        }
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

/// A guitar amp's speaker cabinet seen from the front, with the microphone
/// before one of its speakers. The microphone is dragged: across sets Mic
/// Position, down steps it back (Distance).
pub struct Cabinet {
    /// The device a drag of the microphone edits.
    pub edit: crate::widgets::plot_points::Edit,
    pub model: usize,
    pub mic: f32,
    pub distance: f32,
    pub accent: Color,
}

/// Speakers across and down, and their size against a 12-inch one.
fn speakers(model: usize) -> (usize, usize, f32) {
    match model {
        0 => (1, 1, 1.0),
        1 => (2, 1, 1.0),
        2 => (2, 2, 1.0),
        3 => (1, 1, 0.83),
        _ => (2, 4, 0.83),
    }
}

/// Where a cabinet of `model` sits in a plot of `size`: the box's corner
/// and size, its logo plate's height, the grille, and the first speaker's
/// centre and radius.
struct CabinetLayout {
    origin: Point,
    box_size: Size,
    plate_h: f32,
    grille: Rectangle,
    cell: Size,
    radius: f32,
    first: Point,
}

impl CabinetLayout {
    fn of(model: usize, size: Size) -> Self {
        let (across, down, scale) = speakers(model);
        // The box keeps a cabinet's proportions inside the plot.
        let aspect = (across as f32 + 0.3) / (down as f32 + 0.55);
        let box_h = (size.height - 6.0)
            .min((size.width - 20.0) / aspect)
            .max(20.0);
        let box_w = box_h * aspect;
        let origin = Point::new((size.width - box_w) / 2.0, 3.0);
        let plate_h = box_h * 0.13;
        let grille = Rectangle::new(
            Point::new(origin.x + 6.0, origin.y + plate_h + 2.0),
            Size::new(box_w - 12.0, box_h - plate_h - 8.0),
        );
        let cell = Size::new(grille.width / across as f32, grille.height / down as f32);
        Self {
            origin,
            box_size: Size::new(box_w, box_h),
            plate_h,
            grille,
            cell,
            radius: cell.width.min(cell.height) * 0.42 * scale,
            first: Point::new(grille.x + cell.width * 0.5, grille.y + cell.height * 0.5),
        }
    }

    /// The microphone's head: across the cone with Mic Position, lower as
    /// Distance steps it back.
    fn mic(&self, mic: f32, distance: f32) -> Point {
        Point::new(
            self.first.x + self.radius * 0.85 * mic.clamp(0.0, 1.0),
            self.first.y + self.radius * 0.6 * distance.clamp(0.0, 1.0),
        )
    }
}

impl crate::widgets::plot_points::PlotPoints for Cabinet {
    fn edit(&self) -> crate::widgets::plot_points::Edit {
        self.edit
    }

    fn points(&self, size: Size) -> Vec<Point> {
        vec![CabinetLayout::of(self.model, size).mic(self.mic, self.distance)]
    }

    fn dragged(&self, size: Size, _index: usize, at: Point) -> Vec<(usize, f32)> {
        use foniq_dsp::cabinet::param;
        let layout = CabinetLayout::of(self.model, size);
        let mic = (at.x - layout.first.x) / (layout.radius * 0.85).max(1.0);
        let distance = (at.y - layout.first.y) / (layout.radius * 0.6).max(1.0);
        vec![
            (param::MIC, mic.clamp(0.0, 1.0)),
            (param::DISTANCE, distance.clamp(0.0, 1.0)),
        ]
    }
}

impl canvas::Program<Message> for Cabinet {
    type State = crate::widgets::plot_points::PointDrag;

    fn update(
        &self,
        state: &mut crate::widgets::plot_points::PointDrag,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        crate::widgets::plot_points::update(self, state, event, bounds, cursor)
    }

    fn mouse_interaction(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        crate::widgets::plot_points::interaction(self, state, bounds, cursor)
    }

    fn draw(
        &self,
        state: &crate::widgets::plot_points::PointDrag,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let (across, down, _) = speakers(self.model);
        let layout = CabinetLayout::of(self.model, bounds.size());
        let (origin, box_w, box_h) = (layout.origin, layout.box_size.width, layout.box_size.height);
        let tolex = Color::from_rgb(0.08, 0.08, 0.09);
        let cabinet = canvas::Path::rounded_rectangle(origin, Size::new(box_w, box_h), 5.0.into());
        frame.fill(&cabinet, tolex);
        // The piping round the front.
        frame.stroke(
            &cabinet,
            canvas::Stroke::default()
                .with_color(Color::from_rgb(0.75, 0.72, 0.62))
                .with_width(1.5),
        );
        // The logo plate across the top.
        let plate_h = layout.plate_h;
        frame.fill_text(canvas::Text {
            content: foniq_dsp::cabinet::MODELS[self.model].to_uppercase(),
            position: Point::new(origin.x + box_w / 2.0, origin.y + plate_h * 0.6),
            color: Color::from_rgb(0.85, 0.82, 0.7),
            size: iced::Pixels((plate_h * 0.7).clamp(7.0, 11.0)),
            horizontal_alignment: iced::alignment::Horizontal::Center,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..Default::default()
        });
        // The grille cloth: a dark weave.
        let grille = layout.grille;
        frame.fill_rectangle(
            grille.position(),
            grille.size(),
            Color::from_rgb(0.16, 0.15, 0.13),
        );
        let weave = th::with_alpha(Color::from_rgb(0.32, 0.3, 0.25), 0.5);
        let mut x = -grille.height;
        while x < grille.width {
            let from = Point::new(grille.x + x.max(0.0), grille.y + (-x).max(0.0));
            let length = (grille.width - x.max(0.0)).min(grille.height - (-x).max(0.0));
            frame.stroke(
                &canvas::Path::line(from, from + Vector::new(length, length)),
                canvas::Stroke::default().with_color(weave).with_width(1.0),
            );
            x += 5.0;
        }
        // The speakers behind the cloth.
        let (cell, radius) = (layout.cell, layout.radius);
        for row in 0..down {
            for col in 0..across {
                let centre = Point::new(
                    grille.x + cell.width * (col as f32 + 0.5),
                    grille.y + cell.height * (row as f32 + 0.5),
                );
                frame.fill(
                    &canvas::Path::circle(centre, radius),
                    th::with_alpha(Color::BLACK, 0.45),
                );
                frame.stroke(
                    &canvas::Path::circle(centre, radius),
                    canvas::Stroke::default()
                        .with_color(th::with_alpha(Color::from_rgb(0.4, 0.38, 0.32), 0.8))
                        .with_width(1.0),
                );
                frame.fill(
                    &canvas::Path::circle(centre, radius * 0.28),
                    th::with_alpha(Color::from_rgb(0.3, 0.28, 0.24), 0.9),
                );
            }
        }
        // The microphone, seen from the front, before the first speaker:
        // from the cone's centre to its edge with Mic Position, smaller as
        // Distance steps it back.
        let scale = 1.0 - 0.4 * self.distance.clamp(0.0, 1.0);
        let head = (radius * 0.3).clamp(5.0, 14.0) * scale;
        let at = layout.mic(self.mic, self.distance);
        // Its body runs down from the head, as on a stand.
        let body_w = head * 0.9;
        frame.fill(
            &canvas::Path::rounded_rectangle(
                Point::new(at.x - body_w / 2.0, at.y),
                Size::new(body_w, head * 2.4),
                (body_w / 2.5).into(),
            ),
            Color::from_rgb(0.12, 0.12, 0.13),
        );
        frame.fill(
            &canvas::Path::circle(at, head + 1.5),
            th::with_alpha(Color::BLACK, 0.35),
        );
        frame.fill(
            &canvas::Path::circle(at, head),
            Color::from_rgb(0.62, 0.63, 0.66),
        );
        frame.fill(
            &canvas::Path::circle(at, head * 0.78),
            Color::from_rgb(0.3, 0.31, 0.33),
        );
        // The grille's mesh.
        let mesh = (head * 0.78 / 2.5).floor().max(1.0) as i32;
        for dx in -mesh..=mesh {
            for dy in -mesh..=mesh {
                let dot = Point::new(at.x + dx as f32 * 2.5, at.y + dy as f32 * 2.5);
                if dot.distance(at) < head * 0.7 {
                    frame.fill(
                        &canvas::Path::circle(dot, 0.6),
                        Color::from_rgb(0.55, 0.56, 0.6),
                    );
                }
            }
        }
        // A ring in the accent: where the mic points.
        frame.stroke(
            &canvas::Path::circle(at, head),
            canvas::Stroke::default()
                .with_color(self.accent)
                .with_width(1.5),
        );
        crate::widgets::plot_points::draw(self, state, &mut frame, bounds, cursor, self.accent);
        vec![frame.into_geometry()]
    }
}

/// A record on its platter, turned `turns` times, with its tone arm.
pub struct Record {
    pub turns: f64,
    pub crackle: f32,
    pub age: f32,
    pub wow: f32,
    pub accent: Color,
}

impl canvas::Program<Message> for Record {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), th::bg_dark());
        let radius = (bounds.height / 2.0 - 3.0)
            .min(bounds.width / 2.0 - 30.0)
            .max(10.0);
        let centre = Point::new(bounds.width / 2.0 - radius * 0.35, bounds.height / 2.0);
        let angle = (self.turns.fract() * std::f64::consts::TAU) as f32;
        // The platter, then the record, wobbling off true with Wow.
        frame.fill(
            &canvas::Path::circle(centre, radius + 2.0),
            Color::from_rgb(0.2, 0.2, 0.21),
        );
        let wobble = Vector::new(angle.cos(), angle.sin()) * (self.wow * radius * 0.03);
        let disc = centre + wobble;
        frame.fill(
            &canvas::Path::circle(disc, radius),
            Color::from_rgb(0.05, 0.05, 0.06),
        );
        // Grooves: fainter as the record ages.
        let groove = th::with_alpha(Color::from_rgb(0.3, 0.3, 0.32), 0.55 - 0.3 * self.age);
        let mut ring = radius * 0.38;
        while ring < radius * 0.97 {
            frame.stroke(
                &canvas::Path::circle(disc, ring),
                canvas::Stroke::default().with_color(groove).with_width(0.6),
            );
            ring += (radius * 0.045).max(2.0);
        }
        // The light catching the grooves turns with the record.
        frame.with_save(|frame| {
            frame.translate(Vector::new(disc.x, disc.y));
            frame.rotate(angle);
            // Two opposite highlights, as on a record under a lamp.
            for side in [1.0f32, -1.0] {
                let sheen = canvas::Path::new(|builder| {
                    builder.move_to(Point::new(side * radius * 0.4, -radius * 0.06));
                    builder.line_to(Point::new(side * radius * 0.96, -radius * 0.12));
                    builder.line_to(Point::new(side * radius * 0.96, radius * 0.12));
                    builder.line_to(Point::new(side * radius * 0.4, radius * 0.06));
                    builder.close();
                });
                frame.fill(&sheen, th::with_alpha(Color::WHITE, 0.08));
            }
            // The label, with a mark that shows it turning.
            frame.fill(
                &canvas::Path::circle(Point::ORIGIN, radius * 0.34),
                self.accent,
            );
            frame.fill(
                &canvas::Path::circle(Point::new(radius * 0.2, 0.0), radius * 0.05),
                th::with_alpha(Color::BLACK, 0.5),
            );
            // Dust, more of it with Crackle.
            let specks = (self.crackle * 14.0) as usize;
            for speck in 0..specks {
                let a = speck as f32 * 2.399;
                let r = radius * (0.45 + 0.5 * ((speck * 37 % 100) as f32 / 100.0));
                frame.fill(
                    &canvas::Path::circle(Point::new(r * a.cos(), r * a.sin()), 0.9),
                    th::with_alpha(Color::WHITE, 0.55),
                );
            }
        });
        frame.fill(&canvas::Path::circle(disc, 2.0), th::text_dim());
        // The tone arm, from its pivot to the groove.
        let pivot = Point::new(centre.x + radius * 1.25, centre.y - radius * 0.75);
        let stylus = Point::new(centre.x + radius * 0.55, centre.y + radius * 0.35);
        frame.fill(
            &canvas::Path::circle(pivot, 5.0),
            Color::from_rgb(0.5, 0.5, 0.52),
        );
        frame.stroke(
            &canvas::Path::line(pivot, stylus),
            canvas::Stroke::default()
                .with_color(Color::from_rgb(0.72, 0.72, 0.74))
                .with_width(2.5),
        );
        frame.fill_rectangle(
            stylus - Vector::new(4.0, 3.0),
            Size::new(8.0, 6.0),
            Color::from_rgb(0.6, 0.6, 0.62),
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_card_lays_out_its_device_s_parameters_once() {
        for (picture, count) in [
            (Picture::Vocoder, foniq_dsp::vocoder::param::COUNT),
            (Picture::Cabinet, foniq_dsp::cabinet::param::COUNT),
            (Picture::Vinyl, foniq_dsp::vinyl::param::COUNT),
            (Picture::Convolution, foniq_dsp::convolution::param::COUNT),
        ] {
            let mut indices: Vec<usize> = picture
                .rows()
                .iter()
                .flat_map(|row| row.iter().copied())
                .collect();
            indices.sort_unstable();
            assert_eq!(indices, (0..count).collect::<Vec<_>>(), "{picture:?}");
        }
    }

    #[test]
    fn the_vocoder_bands_fill_as_far_as_the_device_measures_them() {
        use foniq_core::effect::{ScopeMeter, SCOPE_SLICES};
        let mut peaks = [0u8; SCOPE_SLICES];
        peaks[0] = 255;
        peaks[1] = 51;
        let scope = ScopeMeter { peaks, head: 16 };
        let fullness = band_fullness(Some(&scope), 16).expect("a reading");
        assert_eq!(fullness[0], 1.0);
        assert!((fullness[1] - 0.2).abs() < 1e-6);
        assert_eq!(fullness[2], 0.0);
        // No reading, or one made with another number of bands: none used.
        assert!(band_fullness(None, 16).is_none());
        assert!(band_fullness(Some(&scope), 12).is_none());
        // Out-of-range band counts read as the device clamps them.
        let wide = ScopeMeter { peaks, head: 32 };
        assert!(band_fullness(Some(&wide), 99).is_some());
        let narrow = ScopeMeter { peaks, head: 4 };
        assert!(band_fullness(Some(&narrow), 1).is_some());
    }

    #[test]
    fn carrier_and_cabinet_model_are_picked_by_name_in_their_order() {
        use foniq_dsp::vocoder::carrier;
        assert_eq!(CARRIERS[carrier::NOISE], "Noise");
        assert_eq!(CARRIERS[carrier::SAW], "Saw");
        assert_eq!(CARRIERS[carrier::SIDECHAIN], "Sidechain");
        let carrier_range = &foniq_dsp::vocoder::VOCODER_PARAMS[foniq_dsp::vocoder::param::CARRIER];
        assert_eq!(carrier_range.max as usize + 1, CARRIERS.len());
        let model_range = &foniq_dsp::cabinet::CABINET_PARAMS[foniq_dsp::cabinet::param::MODEL];
        assert_eq!(
            model_range.max as usize + 1,
            foniq_dsp::cabinet::MODELS.len()
        );
        assert!(Picture::Vinyl
            .rows()
            .iter()
            .flat_map(|row| row.iter())
            .all(|&index| Picture::Vinyl.choices(index).is_none()));
        // The list's two columns widen the Vocoder's first row.
        assert_eq!(Picture::Vocoder.columns(Picture::Vocoder.rows()[0]), 6);
    }

    #[test]
    fn dragging_the_microphone_sets_its_position_and_distance() {
        use crate::widgets::plot_points::PlotPoints;
        let size = Size::new(300.0, 120.0);
        for model in 0..foniq_dsp::cabinet::MODELS.len() {
            let cabinet = Cabinet {
                edit: Some((TrackId::new(), foniq_core::id::EffectId::new())),
                model,
                mic: 0.4,
                distance: 0.7,
                accent: Color::WHITE,
            };
            let at = cabinet.points(size)[0];
            let set = cabinet.dragged(size, 0, at);
            assert!((set[0].1 - 0.4).abs() < 1e-3, "{model}: {set:?}");
            assert!((set[1].1 - 0.7).abs() < 1e-3, "{model}: {set:?}");
        }
    }

    #[test]
    fn the_frequency_scale_runs_left_to_right() {
        assert!(frequency_x(40.0, 100.0).abs() < 1e-3);
        assert!((frequency_x(18_000.0, 100.0) - 100.0).abs() < 1e-3);
        assert!(frequency_x(1_000.0, 100.0) > frequency_x(100.0, 100.0));
    }
}
