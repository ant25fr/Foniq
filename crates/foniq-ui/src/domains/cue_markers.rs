//! Arrange cue markers: placing, naming, removing and jumping to them.

use std::sync::Arc;

use foniq_core::cue_marker::CueMarkers;

use crate::state::ProjectTracksState;

/// When a jump to a marker leaves during playback, as Live's quantization
/// holds a locator launch to the next bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MarkerJump {
    Immediate,
    Beat,
    #[default]
    Bar,
}

impl std::fmt::Display for MarkerJump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// A boundary this close ahead is too close to reach: the one after it is
/// taken.
const TOO_SOON_BEATS: f64 = 0.05;

impl MarkerJump {
    pub const ALL: [Self; 3] = [Self::Immediate, Self::Beat, Self::Bar];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Immediate => "Immediate",
            Self::Beat => "Next beat",
            Self::Bar => "Next bar",
        }
    }

    /// The beat the jump leaves at, from `playhead`; `None` to go at once.
    pub fn boundary(self, playhead: f64, meter: &foniq_core::meter::MeterMap) -> Option<f64> {
        let soonest = playhead + TOO_SOON_BEATS;
        match self {
            Self::Immediate => None,
            Self::Beat => {
                // The beats of this bar: eighths in 7/8, counted from it.
                let at = meter.position_at(soonest);
                let beat = at.signature.beat_length();
                let passed = ((soonest - at.start_beat) / beat).floor();
                Some(at.start_beat + (passed + 1.0) * beat)
            }
            Self::Bar => {
                let bar = meter.position_at(soonest).bar;
                Some(meter.bar_start(bar + 1))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CueMarkerMsg {
    /// Place a marker here.
    Add(f64),
    /// Live's Set button: place a marker at the playhead, or remove the one
    /// standing there.
    Toggle,
    Remove(u32),
    /// Drag a marker to another place.
    Move {
        id: u32,
        beat: f64,
    },
    /// Go to a marker.
    Jump(u32),
    /// Go to the marker before or after the playhead.
    Previous,
    Next,
    NameTyped(String),
    NameEntered,
}

/// Read-only facts from the other domains.
#[derive(Debug, Clone, Copy)]
pub struct CueMarkerCtx {
    pub playhead_beats: f64,
    /// The playhead kept to the grid, where Set places a marker.
    pub set_beats: f64,
}

/// Which marker the lane shows and the name being typed. Not saved.
pub struct CueMarkerSelection<'a> {
    pub selected: &'a mut Option<u32>,
    pub typed: &'a mut Option<String>,
}

impl CueMarkerMsg {
    /// The markers after this message, when it changes them.
    pub fn edited(
        &self,
        markers: &CueMarkers,
        selected: Option<u32>,
        typed: Option<&str>,
        ctx: CueMarkerCtx,
    ) -> Option<CueMarkers> {
        let mut next = markers.clone();
        let changed = match self {
            Self::Add(beat) => next.add(*beat).is_some(),
            Self::Toggle => match standing_at(markers, ctx) {
                Some(id) => next.remove(id),
                None => next.add(ctx.set_beats).is_some(),
            },
            Self::Remove(id) => next.remove(*id),
            Self::Move { id, beat } => next.move_to(*id, *beat),
            Self::NameEntered => {
                let name = typed.map(str::trim).filter(|name| !name.is_empty());
                selected
                    .zip(name)
                    .is_some_and(|(id, name)| next.rename(id, name))
            }
            Self::Jump(_) | Self::Previous | Self::Next | Self::NameTyped(_) => false,
        };
        changed.then_some(next)
    }
}

/// The marker Set would remove.
pub fn standing_at(markers: &CueMarkers, ctx: CueMarkerCtx) -> Option<u32> {
    markers
        .at(ctx.playhead_beats)
        .or_else(|| markers.at(ctx.set_beats))
        .map(|marker| marker.id)
}

/// Applies `msg`; returns the beat the playhead should go to.
pub fn update(
    msg: CueMarkerMsg,
    tracks: &mut Arc<ProjectTracksState>,
    selection: CueMarkerSelection<'_>,
    ctx: CueMarkerCtx,
) -> Option<f64> {
    let next = msg.edited(
        &tracks.cue_markers,
        *selection.selected,
        selection.typed.as_deref(),
        ctx,
    );
    let markers = &tracks.cue_markers;
    // The marker being dragged is the one the lane names.
    if let CueMarkerMsg::Move { id, .. } = msg {
        if *selection.selected != Some(id) {
            *selection.selected = Some(id);
            *selection.typed = None;
        }
    }
    let jump = match &msg {
        CueMarkerMsg::Jump(id) => markers.get(*id),
        CueMarkerMsg::Previous => markers.previous_before(ctx.playhead_beats),
        CueMarkerMsg::Next => markers.next_after(ctx.playhead_beats),
        _ => None,
    }
    .map(|marker| (marker.id, marker.beat));
    match msg {
        CueMarkerMsg::NameTyped(text) => *selection.typed = Some(text),
        CueMarkerMsg::NameEntered => *selection.typed = None,
        _ => {}
    }
    if let Some((id, _)) = jump {
        *selection.selected = Some(id);
        *selection.typed = None;
    }
    if let Some(next) = next {
        // A new marker is the one to name.
        let added = next
            .as_slice()
            .iter()
            .find(|marker| tracks.cue_markers.get(marker.id).is_none())
            .map(|marker| marker.id);
        if added.is_some() {
            *selection.selected = added;
            *selection.typed = None;
        } else if selection.selected.is_some_and(|id| next.get(id).is_none()) {
            *selection.selected = None;
            *selection.typed = None;
        }
        Arc::make_mut(tracks).cue_markers = next;
    }
    jump.map(|(_, beat)| beat)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(playhead_beats: f64) -> CueMarkerCtx {
        CueMarkerCtx {
            playhead_beats,
            set_beats: playhead_beats.round(),
        }
    }

    #[derive(Default)]
    struct Fixture {
        tracks: Arc<ProjectTracksState>,
        selected: Option<u32>,
        typed: Option<String>,
    }

    impl Fixture {
        fn send(&mut self, msg: CueMarkerMsg, at: f64) -> Option<f64> {
            let selection = CueMarkerSelection {
                selected: &mut self.selected,
                typed: &mut self.typed,
            };
            update(msg, &mut self.tracks, selection, ctx(at))
        }
    }

    #[test]
    fn a_quantized_jump_leaves_on_the_next_boundary() {
        let meter = foniq_core::meter::MeterMap::default();
        assert_eq!(MarkerJump::Immediate.boundary(1.5, &meter), None);
        assert_eq!(MarkerJump::Beat.boundary(1.5, &meter), Some(2.0));
        assert_eq!(MarkerJump::Beat.boundary(1.99, &meter), Some(3.0));
        assert_eq!(MarkerJump::Bar.boundary(1.5, &meter), Some(4.0));
        assert_eq!(MarkerJump::Bar.boundary(4.0, &meter), Some(8.0));
        let seven_eight = foniq_core::meter::MeterMap::uniform(
            foniq_core::meter::TimeSignature::new(7, 8).unwrap(),
        );
        assert_eq!(MarkerJump::Beat.boundary(3.6, &seven_eight), Some(4.0));
        assert_eq!(MarkerJump::Beat.boundary(1.2, &seven_eight), Some(1.5));
    }

    #[test]
    fn set_places_a_marker_and_removes_the_one_standing_there() {
        let mut f = Fixture::default();
        assert_eq!(f.send(CueMarkerMsg::Toggle, 3.9), None);
        assert_eq!(f.tracks.cue_markers.as_slice()[0].beat, 4.0);
        assert!(f.selected.is_some());
        f.send(CueMarkerMsg::Toggle, 4.0);
        assert!(f.tracks.cue_markers.is_empty());
        assert_eq!(f.selected, None);
    }

    #[test]
    fn a_dragged_marker_moves_and_becomes_the_selected_one() {
        let mut f = Fixture::default();
        f.send(CueMarkerMsg::Add(0.0), 0.0);
        f.send(CueMarkerMsg::Add(16.0), 0.0);
        let first = f.tracks.cue_markers.as_slice()[0].id;
        let jump = f.send(
            CueMarkerMsg::Move {
                id: first,
                beat: 8.0,
            },
            0.0,
        );
        assert_eq!(jump, None, "dragging never moves the playhead");
        assert_eq!(f.tracks.cue_markers.get(first).map(|m| m.beat), Some(8.0));
        assert_eq!(f.selected, Some(first));
    }

    #[test]
    fn previous_and_next_jump_and_a_typed_name_is_kept_when_entered() {
        let mut f = Fixture::default();
        f.send(CueMarkerMsg::Add(0.0), 0.0);
        f.send(CueMarkerMsg::Add(16.0), 0.0);
        assert_eq!(f.send(CueMarkerMsg::Next, 4.0), Some(16.0));
        assert_eq!(f.send(CueMarkerMsg::Next, 16.0), None);
        assert_eq!(f.send(CueMarkerMsg::Previous, 16.0), Some(0.0));
        f.send(CueMarkerMsg::NameTyped("  Intro ".into()), 0.0);
        f.send(CueMarkerMsg::NameEntered, 0.0);
        assert_eq!(f.tracks.cue_markers.as_slice()[0].name, "Intro");
        assert_eq!(f.typed, None);
    }
}
