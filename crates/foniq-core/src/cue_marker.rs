//! Arrange cue markers: named places in the song to jump to.

use serde::{Deserialize, Serialize};

/// One named place in Arrange.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CueMarker {
    pub id: u32,
    pub beat: f64,
    pub name: String,
}

/// Two markers closer than this stand on the same place.
const SAME_PLACE_BEATS: f64 = 1e-6;

/// A project's markers, in song order with one to a place.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<CueMarker>", into = "Vec<CueMarker>")]
pub struct CueMarkers(Vec<CueMarker>);

impl From<Vec<CueMarker>> for CueMarkers {
    /// Drops what a broken file could hold: places that are not on the song,
    /// two markers on one place and repeated ids.
    fn from(mut markers: Vec<CueMarker>) -> Self {
        markers.retain(|marker| marker.beat.is_finite() && marker.beat >= 0.0);
        markers.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        markers.dedup_by(|a, b| (a.beat - b.beat).abs() < SAME_PLACE_BEATS);
        let mut seen = Vec::with_capacity(markers.len());
        markers.retain(|marker| {
            let fresh = !seen.contains(&marker.id);
            seen.push(marker.id);
            fresh
        });
        Self(markers)
    }
}

impl From<CueMarkers> for Vec<CueMarker> {
    fn from(markers: CueMarkers) -> Self {
        markers.0
    }
}

impl CueMarkers {
    pub fn as_slice(&self) -> &[CueMarker] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&CueMarker> {
        self.0.iter().find(|marker| marker.id == id)
    }

    /// The marker standing at `beat`.
    pub fn at(&self, beat: f64) -> Option<&CueMarker> {
        self.0
            .iter()
            .find(|marker| (marker.beat - beat).abs() < SAME_PLACE_BEATS)
    }

    /// Places a marker at `beat` under the next number; `None` when one is
    /// already there or `beat` is not on the song.
    pub fn add(&mut self, beat: f64) -> Option<u32> {
        if !beat.is_finite() || beat < 0.0 || self.at(beat).is_some() {
            return None;
        }
        let highest = self.0.iter().map(|marker| marker.id).max().unwrap_or(0);
        // A file may hold the last number there is: take the first free one.
        let id = highest
            .checked_add(1)
            .or_else(|| (1..=u32::MAX).find(|id| self.get(*id).is_none()))?;
        let index = self.0.partition_point(|marker| marker.beat < beat);
        self.0.insert(
            index,
            CueMarker {
                id,
                beat,
                name: id.to_string(),
            },
        );
        Some(id)
    }

    /// Moves a marker; whether it went. It stays put when another stands
    /// there or `beat` is not on the song.
    pub fn move_to(&mut self, id: u32, beat: f64) -> bool {
        if !beat.is_finite() || beat < 0.0 || self.at(beat).is_some() {
            return false;
        }
        let Some(index) = self.0.iter().position(|marker| marker.id == id) else {
            return false;
        };
        let mut marker = self.0.remove(index);
        marker.beat = beat;
        let index = self.0.partition_point(|other| other.beat < beat);
        self.0.insert(index, marker);
        true
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.0.len();
        self.0.retain(|marker| marker.id != id);
        self.0.len() != before
    }

    /// Whether the name changed.
    pub fn rename(&mut self, id: u32, name: &str) -> bool {
        match self.0.iter_mut().find(|marker| marker.id == id) {
            Some(marker) if marker.name != name => {
                marker.name = name.to_string();
                true
            }
            _ => false,
        }
    }

    /// The first marker after `beat`.
    pub fn next_after(&self, beat: f64) -> Option<&CueMarker> {
        self.0
            .iter()
            .find(|marker| marker.beat > beat + SAME_PLACE_BEATS)
    }

    /// The last marker before `beat`.
    pub fn previous_before(&self, beat: f64) -> Option<&CueMarker> {
        self.0
            .iter()
            .rev()
            .find(|marker| marker.beat < beat - SAME_PLACE_BEATS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_stay_in_song_order_one_to_a_place() {
        let mut markers = CueMarkers::default();
        let second = markers.add(8.0).unwrap();
        let first = markers.add(0.0).unwrap();
        assert_eq!(markers.add(8.0), None);
        assert_eq!(markers.add(f64::NAN), None);
        assert_eq!(markers.add(-1.0), None);
        let ids: Vec<_> = markers.as_slice().iter().map(|m| m.id).collect();
        assert_eq!(ids, [first, second]);
        assert_eq!(markers.next_after(0.0).map(|m| m.id), Some(second));
        assert_eq!(markers.previous_before(8.0).map(|m| m.id), Some(first));
        assert_eq!(markers.previous_before(0.0), None);
        assert!(markers.rename(first, "Intro"));
        assert!(!markers.rename(first, "Intro"));
        assert!(markers.remove(second));
        assert!(!markers.remove(second));
    }

    #[test]
    fn a_moved_marker_keeps_the_song_order_and_never_lands_on_another() {
        let mut markers = CueMarkers::default();
        let first = markers.add(0.0).unwrap();
        let second = markers.add(8.0).unwrap();
        assert!(markers.move_to(first, 12.0));
        let ids: Vec<_> = markers.as_slice().iter().map(|m| m.id).collect();
        assert_eq!(ids, [second, first]);
        assert!(!markers.move_to(first, 8.0), "taken");
        assert!(!markers.move_to(first, 12.0), "already there");
        assert!(!markers.move_to(first, -1.0));
        assert!(!markers.move_to(99, 4.0));
        assert_eq!(markers.get(first).map(|m| m.beat), Some(12.0));
    }

    #[test]
    fn a_broken_file_s_markers_are_put_in_order() {
        let marker = |id, beat| CueMarker {
            id,
            beat,
            name: String::new(),
        };
        let markers = CueMarkers::from(vec![
            marker(1, 4.0),
            marker(2, f64::INFINITY),
            marker(3, 0.0),
            marker(1, 12.0),
            marker(4, 4.0),
        ]);
        let ids: Vec<_> = markers.as_slice().iter().map(|m| m.id).collect();
        assert_eq!(ids, [3, 1]);
    }
}
