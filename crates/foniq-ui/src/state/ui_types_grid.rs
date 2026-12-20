//! The snap grid, its divisions and the grid configuration.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum GridDivision {
    EightBars,
    FourBars,
    TwoBars,
    Bar,
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
}

/// A musical grid division, optionally interpreted as a triplet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SnapGrid {
    division: GridDivision,
    triplet: bool,
}

impl SnapGrid {
    pub const EIGHT_BARS: Self = Self::straight(GridDivision::EightBars);
    pub const FOUR_BARS: Self = Self::straight(GridDivision::FourBars);
    pub const TWO_BARS: Self = Self::straight(GridDivision::TwoBars);
    pub const BAR: Self = Self::straight(GridDivision::Bar);
    pub const QUARTER: Self = Self::straight(GridDivision::Quarter);
    pub const EIGHTH: Self = Self::straight(GridDivision::Eighth);
    pub const SIXTEENTH: Self = Self::straight(GridDivision::Sixteenth);
    pub const THIRTY_SECOND: Self = Self::straight(GridDivision::ThirtySecond);
    const ALL: [Self; 12] = [
        Self::EIGHT_BARS,
        Self::FOUR_BARS,
        Self::TWO_BARS,
        Self::BAR,
        Self::QUARTER,
        Self::EIGHTH,
        Self::SIXTEENTH,
        Self::THIRTY_SECOND,
        Self::QUARTER.triplet(),
        Self::EIGHTH.triplet(),
        Self::SIXTEENTH.triplet(),
        Self::THIRTY_SECOND.triplet(),
    ];

    const fn straight(division: GridDivision) -> Self {
        Self {
            division,
            triplet: false,
        }
    }

    /// Duration of one grid unit in beats.
    pub fn beat_size(self) -> f64 {
        let straight = match self.division {
            GridDivision::EightBars => 32.0,
            GridDivision::FourBars => 16.0,
            GridDivision::TwoBars => 8.0,
            GridDivision::Bar => 4.0,
            GridDivision::Quarter => 1.0,
            GridDivision::Eighth => 0.5,
            GridDivision::Sixteenth => 0.25,
            GridDivision::ThirtySecond => 0.125,
        };
        if self.triplet {
            straight * 2.0 / 3.0
        } else {
            straight
        }
    }

    pub fn label(self) -> &'static str {
        match (self.division, self.triplet) {
            (GridDivision::EightBars, false) => "8 Bars",
            (GridDivision::FourBars, false) => "4 Bars",
            (GridDivision::TwoBars, false) => "2 Bars",
            (GridDivision::Bar, false) => "1 Bar",
            (GridDivision::Quarter, false) => "1/4",
            (GridDivision::Eighth, false) => "1/8",
            (GridDivision::Sixteenth, false) => "1/16",
            (GridDivision::ThirtySecond, false) => "1/32",
            (GridDivision::EightBars, true) => "8 Bars T",
            (GridDivision::FourBars, true) => "4 Bars T",
            (GridDivision::TwoBars, true) => "2 Bars T",
            (GridDivision::Bar, true) => "1 Bar T",
            (GridDivision::Quarter, true) => "1/4T",
            (GridDivision::Eighth, true) => "1/8T",
            (GridDivision::Sixteenth, true) => "1/16T",
            (GridDivision::ThirtySecond, true) => "1/32T",
        }
    }

    pub fn all() -> &'static [SnapGrid] {
        &Self::ALL
    }

    pub const fn triplet(self) -> Self {
        Self {
            triplet: true,
            ..self
        }
    }

    pub const fn toggle_triplet(self) -> Self {
        Self {
            triplet: !self.triplet,
            ..self
        }
    }

    pub const fn is_triplet(self) -> bool {
        self.triplet
    }

    pub fn narrower(self) -> Self {
        Self {
            division: match self.division {
                GridDivision::EightBars => GridDivision::FourBars,
                GridDivision::FourBars => GridDivision::TwoBars,
                GridDivision::TwoBars => GridDivision::Bar,
                GridDivision::Bar => GridDivision::Quarter,
                GridDivision::Quarter => GridDivision::Eighth,
                GridDivision::Eighth => GridDivision::Sixteenth,
                GridDivision::Sixteenth | GridDivision::ThirtySecond => GridDivision::ThirtySecond,
            },
            ..self
        }
    }

    pub fn wider(self) -> Self {
        Self {
            division: match self.division {
                GridDivision::EightBars | GridDivision::FourBars => GridDivision::EightBars,
                GridDivision::TwoBars => GridDivision::FourBars,
                GridDivision::Bar => GridDivision::TwoBars,
                GridDivision::Quarter => GridDivision::Bar,
                GridDivision::Eighth => GridDivision::Quarter,
                GridDivision::Sixteenth => GridDivision::Eighth,
                GridDivision::ThirtySecond => GridDivision::Sixteenth,
            },
            ..self
        }
    }

    /// Every straight division, coarsest first. The zoom-adaptive grid picks
    /// from these and the grid menu lists them.
    const DIVISIONS: [Self; 8] = [
        Self::EIGHT_BARS,
        Self::FOUR_BARS,
        Self::TWO_BARS,
        Self::BAR,
        Self::QUARTER,
        Self::EIGHTH,
        Self::SIXTEENTH,
        Self::THIRTY_SECOND,
    ];

    /// The furthest a bias can push the adaptive grid. Any further and every
    /// zoom lands on the same end step.
    pub const ADAPTIVE_BIAS_LIMIT: i8 = Self::DIVISIONS.len() as i8 - 1;

    pub fn adaptive(pixels_per_beat: f32, bias: i8, triplet: bool) -> Self {
        let steps = Self::DIVISIONS;
        let base = steps
            .iter()
            .rposition(|grid| grid.beat_size() * pixels_per_beat as f64 >= 12.0)
            .unwrap_or(0);
        let index = (base as i8 + bias).clamp(0, Self::ADAPTIVE_BIAS_LIMIT) as usize;
        let grid = steps[index];
        if triplet {
            grid.triplet()
        } else {
            grid
        }
    }

    /// Snap a beat value to the nearest grid position.
    pub fn snap_beat(self, beat: f64) -> f64 {
        let size = self.beat_size();
        (beat / size).round() * size
    }

    /// How many bars one step spans, for the straight bar divisions.
    fn bars(self) -> Option<u32> {
        if self.triplet {
            return None;
        }
        match self.division {
            GridDivision::EightBars => Some(8),
            GridDivision::FourBars => Some(4),
            GridDivision::TwoBars => Some(2),
            GridDivision::Bar => Some(1),
            _ => None,
        }
    }

    /// The bar-step lines around `beat` under `meter`: the one at or before
    /// it and the next. `None` for divisions finer than a bar, which stay
    /// quarter-note based as they do in Live, and for 4/4 throughout, where
    /// the plain step already lands on every bar.
    fn bar_lines(self, beat: f64, meter: &MeterMap) -> Option<(f64, f64)> {
        let bars = self.bars()?;
        if meter.is_default() || !beat.is_finite() {
            return None;
        }
        let bar = meter.position_at(beat).bar;
        let first = bar - bar % bars;
        let next = first.saturating_add(bars);
        Some((meter.bar_start(first), meter.bar_start(next)))
    }

    /// [`Self::snap_beat`] with bars as `meter` counts them, so "1 Bar"
    /// lands on every 3/4 bar line, not every fourth beat.
    pub fn snap_beat_in(self, beat: f64, meter: &MeterMap) -> f64 {
        match self.bar_lines(beat, meter) {
            Some((start, next)) if beat - start > next - beat => next,
            Some((start, _)) => start,
            None => self.snap_beat(beat),
        }
    }

    /// [`Self::snap_beat_floor`] with bars as `meter` counts them.
    pub fn snap_beat_floor_in(self, beat: f64, meter: &MeterMap) -> f64 {
        match self.bar_lines(beat, meter) {
            Some((start, _)) => start,
            None => self.snap_beat_floor(beat),
        }
    }

    /// Snap a beat value down to the start of the grid cell containing it.
    ///
    /// Creation gestures must land in the cell the pointer is actually
    /// over. `snap_beat` rounds to the nearest line, so a click in the
    /// right half of a cell would create the note one cell too far right.
    pub fn snap_beat_floor(self, beat: f64) -> f64 {
        let size = self.beat_size();
        (beat / size).floor() * size
    }
}

impl std::fmt::Display for SnapGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// The shortest an edge drag may leave a Clip or a note is the finest grid
/// step, whatever grid is showing, because a coarse adaptive grid at fit
/// zoom would otherwise forbid anything under 8 bars.
pub const SHORTEST_LENGTH_BEATS: f64 = 0.125;

/// Grid modes passed into arrangement and clip editor widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GridConfig {
    pub selected: SnapGrid,
    pub snap_enabled: bool,
    pub adaptive: bool,
    #[serde(deserialize_with = "deserialize_adaptive_bias")]
    pub adaptive_bias: i8,
    /// The signatures bar steps follow. Not saved with the settings: the
    /// app copies the project's in after every message.
    #[serde(skip)]
    pub meter: MeterMap,
}

fn deserialize_adaptive_bias<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<i8, D::Error> {
    let bias = <i8 as serde::Deserialize>::deserialize(deserializer)?;
    Ok(bias.clamp(
        -SnapGrid::ADAPTIVE_BIAS_LIMIT,
        SnapGrid::ADAPTIVE_BIAS_LIMIT,
    ))
}

/// Zoom-adaptive like Ableton, because a fixed default is under a pixel
/// per step at song zoom and over-coarse when zoomed in. `selected` is the
/// value a switch to a fixed grid starts from.
impl Default for GridConfig {
    fn default() -> Self {
        Self::new(SnapGrid::EIGHTH, true, true, 0)
    }
}

/// One edit to a [`GridConfig`], from a snap list, toggle or shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridCommand {
    Choose(GridChoice),
    Narrow,
    Widen,
    ToggleTriplet,
    ToggleSnap,
    ToggleAdaptive,
}

impl GridConfig {
    pub const fn new(
        selected: SnapGrid,
        snap_enabled: bool,
        adaptive: bool,
        adaptive_bias: i8,
    ) -> Self {
        Self {
            selected,
            snap_enabled,
            adaptive,
            adaptive_bias,
            meter: MeterMap::uniform(foniq_core::meter::TimeSignature::FOUR_FOUR),
        }
    }

    pub fn apply(&mut self, command: GridCommand) {
        match command {
            GridCommand::Choose(choice) => self.choose(choice),
            GridCommand::Narrow => self.narrow(),
            GridCommand::Widen => self.widen(),
            GridCommand::ToggleTriplet => self.toggle_triplet(),
            GridCommand::ToggleSnap => self.toggle_snap(),
            GridCommand::ToggleAdaptive => self.toggle_adaptive(),
        }
    }

    pub fn narrow(&mut self) {
        if self.adaptive {
            self.adaptive_bias = (self.adaptive_bias + 1).min(SnapGrid::ADAPTIVE_BIAS_LIMIT);
        } else {
            self.selected = self.selected.narrower();
        }
    }

    pub fn widen(&mut self) {
        if self.adaptive {
            self.adaptive_bias = (self.adaptive_bias - 1).max(-SnapGrid::ADAPTIVE_BIAS_LIMIT);
        } else {
            self.selected = self.selected.wider();
        }
    }

    pub fn toggle_triplet(&mut self) {
        self.selected = self.selected.toggle_triplet();
    }

    pub fn toggle_snap(&mut self) {
        self.snap_enabled = !self.snap_enabled;
    }

    pub fn toggle_adaptive(&mut self) {
        self.adaptive = !self.adaptive;
    }

    pub fn choose(&mut self, choice: GridChoice) {
        match choice {
            // The step Auto shows is the one this grid's bias resolves to
            // now, so keeping the bias is choosing that step.
            GridChoice::Auto(_) => self.adaptive = true,
            GridChoice::Fixed(grid) => {
                self.selected = grid;
                self.adaptive = false;
                self.adaptive_bias = 0;
            }
        }
    }

    /// The snap list entry for this grid at this zoom.
    pub fn choice(self, pixels_per_beat: f32) -> GridChoice {
        if self.adaptive {
            self.auto_choice(pixels_per_beat)
        } else {
            GridChoice::Fixed(self.selected)
        }
    }

    /// Every snap list entry, Auto first.
    pub fn choices(self, pixels_per_beat: f32) -> Vec<GridChoice> {
        std::iter::once(self.auto_choice(pixels_per_beat))
            .chain(SnapGrid::all().iter().copied().map(GridChoice::Fixed))
            .collect()
    }

    /// The grid menu's fixed entries, coarsest first. They keep the grid's
    /// triplet feel, as Ableton's Fixed Grid menu keeps Triplet Grid on.
    pub fn fixed_choices(self) -> impl Iterator<Item = GridChoice> {
        let triplet = self.selected.is_triplet();
        SnapGrid::DIVISIONS
            .into_iter()
            .map(move |grid| GridChoice::Fixed(if triplet { grid.triplet() } else { grid }))
    }

    /// The snap list's Auto entry at this zoom.
    pub fn auto_choice(self, pixels_per_beat: f32) -> GridChoice {
        GridChoice::Auto(SnapGrid::adaptive(
            pixels_per_beat,
            self.adaptive_bias,
            self.selected.is_triplet(),
        ))
    }

    pub fn effective_grid(self, pixels_per_beat: f32) -> SnapGrid {
        match self.choice(pixels_per_beat) {
            GridChoice::Auto(grid) | GridChoice::Fixed(grid) => grid,
        }
    }

    /// Spacing of the grid lines drawn from the start of a clip editor's
    /// timeline: a bar step spans bars of the editor's signature.
    pub fn line_step(self, pixels_per_beat: f32) -> f64 {
        let grid = self.effective_grid(pixels_per_beat);
        match grid.bars() {
            Some(bars) => f64::from(bars) * self.meter.signature_at_bar(0).bar_length(),
            None => grid.beat_size(),
        }
    }

    pub fn snap_beat(self, beat: f64, pixels_per_beat: f32) -> f64 {
        if self.snap_enabled {
            self.effective_grid(pixels_per_beat)
                .snap_beat_in(beat, &self.meter)
        } else {
            beat
        }
    }

    /// Cell-containing snap for creation gestures. See
    /// [`SnapGrid::snap_beat_floor`].
    pub fn snap_beat_floor(self, beat: f64, pixels_per_beat: f32) -> f64 {
        if self.snap_enabled {
            self.effective_grid(pixels_per_beat)
                .snap_beat_floor_in(beat, &self.meter)
        } else {
            beat
        }
    }
}

/// An entry in an editor's snap list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridChoice {
    /// Follows the editor's zoom; carries the step it resolves to now so
    /// the list reads what a drag will snap to.
    Auto(SnapGrid),
    Fixed(SnapGrid),
}

impl std::fmt::Display for GridChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auto(grid) => write!(f, "Auto {}", grid.label()),
            Self::Fixed(grid) => f.write_str(grid.label()),
        }
    }
}

#[cfg(test)]
#[path = "ui_types_tests.rs"]
mod snap_grid_tests;
