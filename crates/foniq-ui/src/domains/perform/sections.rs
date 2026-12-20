//! Sections of a project made before Perform played Clips only. They are read
//! to open it as Clips, and saved back untouched.

use std::sync::Arc;

use foniq_core::id::{SectionId, TrackId};
use foniq_project::SectionLaunchQuantization;

use crate::state::ArrangementTimeline;

#[derive(Debug, Clone)]
pub struct Section {
    pub id: SectionId,
    pub slot: u16,
    pub name: String,
    pub length_beats: f64,
    pub launch_quantization: SectionLaunchQuantization,
    pub looping: bool,
    pub timeline: Arc<ArrangementTimeline>,
}

#[derive(Debug, Clone, Default)]
pub struct SectionStore {
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineContentLocation {
    Arrange,
    Section { slot: u16, name: String },
}

impl SectionStore {
    pub fn by_id(&self, id: SectionId) -> Option<&Section> {
        self.sections.iter().find(|section| section.id == id)
    }

    pub fn by_id_mut(&mut self, id: SectionId) -> Option<&mut Section> {
        self.sections.iter_mut().find(|section| section.id == id)
    }

    pub fn insert(&mut self, section: Section) {
        self.sections.push(section);
        self.sections.sort_by_key(|section| section.slot);
    }

    pub fn remove_track(&mut self, track_id: TrackId) {
        for section in &mut self.sections {
            Arc::make_mut(&mut section.timeline).remove(track_id);
        }
    }

    pub fn track_content_locations(
        &self,
        arrangement: &ArrangementTimeline,
        track_id: TrackId,
    ) -> Vec<TimelineContentLocation> {
        let has_content = |timeline: &ArrangementTimeline| {
            timeline.get(track_id).is_some_and(|content| {
                !content.clips.is_empty()
                    || !content.note_clips.is_empty()
                    || !content.automation.is_empty()
            })
        };
        let mut locations = Vec::new();
        if has_content(arrangement) {
            locations.push(TimelineContentLocation::Arrange);
        }
        locations.extend(
            self.sections
                .iter()
                .filter(|section| has_content(&section.timeline))
                .map(|section| TimelineContentLocation::Section {
                    slot: section.slot,
                    name: section.name.clone(),
                }),
        );
        locations
    }
}
