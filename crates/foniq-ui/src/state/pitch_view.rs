//! The notes the audio editor shows over a Clip's waveform while its Pitch
//! switch is on: which Clips have the switch on, and what was read from
//! their audio. None of it is part of the project.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::pitch_correction::PitchNote;

/// What was made of one Clip's audio.
#[derive(Debug, Clone)]
enum Read {
    /// A reading of this audio is under way.
    Reading,
    Notes(Arc<Vec<PitchNote>>),
    Failed(String),
}

#[derive(Debug, Clone)]
struct Entry {
    /// The audio that was read: another one makes the reading stale. Held
    /// weakly so a Clip that is gone does not keep its audio alive here, and
    /// so its address cannot be taken by another audio while this is kept.
    audio: Weak<DecodedAudio>,
    read: Read,
}

impl Entry {
    /// Whether this is the reading of `audio`.
    fn reads(&self, audio: &Arc<DecodedAudio>) -> bool {
        Weak::ptr_eq(&self.audio, &Arc::downgrade(audio))
    }
}

/// What the producer does to one note of the Pitch view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PitchEdit {
    /// The note's centre goes to this pitch (MIDI notes); its drift stays.
    MoveTo(f32),
    /// The note goes to the nearest semitone.
    Snap,
    /// The note keeps its centre and loses the drift around it.
    Straighten,
}

/// What the waveform shows for a Clip.
#[derive(Debug, Clone, PartialEq)]
pub enum PitchShown {
    /// The switch is off.
    Off,
    Reading,
    Notes(Arc<Vec<PitchNote>>),
    /// Nothing was found, or the reading failed: why.
    Nothing(String),
}

#[derive(Debug, Default)]
pub struct PitchView {
    /// The Clips whose switch is on, with the track each lives on.
    on: HashMap<ClipId, TrackId>,
    entries: HashMap<ClipId, Entry>,
}

impl PitchView {
    pub fn is_on(&self, clip: ClipId) -> bool {
        self.on.contains_key(&clip)
    }

    /// Flips the switch of `clip`; the new state.
    pub fn toggle(&mut self, track: TrackId, clip: ClipId) -> bool {
        if self.on.remove(&clip).is_some() {
            false
        } else {
            self.on.insert(clip, track);
            true
        }
    }

    /// The Clips whose switch is on.
    pub fn switched_on(&self) -> Vec<(TrackId, ClipId)> {
        self.on
            .iter()
            .map(|(clip, track)| (*track, *clip))
            .collect()
    }

    /// The same, in an order that does not change from one save to the next.
    pub fn to_save(&self) -> Vec<(TrackId, ClipId)> {
        let mut saved = self.switched_on();
        saved.sort_by_key(|(track, clip)| (track.to_string(), clip.to_string()));
        saved
    }

    /// Puts the switches as a project saved them, and forgets every reading.
    pub fn restore(&mut self, saved: &[(TrackId, ClipId)]) {
        self.on = saved.iter().map(|(track, clip)| (*clip, *track)).collect();
        self.entries.clear();
    }

    /// What to draw for `clip`, whose audio is `audio` now.
    pub fn shown(&self, clip: ClipId, audio: &Arc<DecodedAudio>) -> PitchShown {
        if !self.is_on(clip) {
            return PitchShown::Off;
        }
        match self.entries.get(&clip) {
            Some(entry) if entry.reads(audio) => match &entry.read {
                Read::Reading => PitchShown::Reading,
                Read::Notes(notes) if notes.is_empty() => {
                    PitchShown::Nothing("No sung note found".into())
                }
                Read::Notes(notes) => PitchShown::Notes(Arc::clone(notes)),
                Read::Failed(why) => PitchShown::Nothing(why.clone()),
            },
            // Not read yet, or read from audio the Clip no longer has.
            _ => PitchShown::Reading,
        }
    }

    /// Whether `clip` has its switch on and no reading of `audio`, begun or
    /// done: one is to be started.
    pub fn wants_reading(&self, clip: ClipId, audio: &Arc<DecodedAudio>) -> bool {
        self.is_on(clip)
            && !self
                .entries
                .get(&clip)
                .is_some_and(|entry| entry.reads(audio))
    }

    /// A reading of `audio` is started.
    pub fn begin(&mut self, clip: ClipId, audio: &Arc<DecodedAudio>) {
        self.entries.insert(
            clip,
            Entry {
                audio: Arc::downgrade(audio),
                read: Read::Reading,
            },
        );
    }

    /// The reading of `audio` is done. Kept only if the Clip still reads
    /// that audio: a late answer for an older one is dropped.
    pub fn finish(
        &mut self,
        clip: ClipId,
        audio: &Arc<DecodedAudio>,
        result: Result<Vec<PitchNote>, String>,
    ) {
        let Some(entry) = self.entries.get_mut(&clip) else {
            return;
        };
        if !entry.reads(audio) {
            return;
        }
        entry.read = match result {
            Ok(notes) => Read::Notes(Arc::new(notes)),
            Err(why) => Read::Failed(why),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audio() -> Arc<DecodedAudio> {
        Arc::new(DecodedAudio {
            channels: vec![vec![0.0; 10]],
            sample_rate: 48_000,
        })
    }

    fn note() -> PitchNote {
        PitchNote {
            start: 0,
            end: 10,
            hop: 5,
            curve: vec![Some(60.0), Some(60.0)],
            center: 60.0,
        }
    }

    #[test]
    fn the_switch_shows_nothing_until_a_reading_is_done() {
        let (track, clip, sound) = (TrackId::new(), ClipId::new(), audio());
        let mut view = PitchView::default();
        assert_eq!(view.shown(clip, &sound), PitchShown::Off);
        assert!(!view.wants_reading(clip, &sound));

        assert!(view.toggle(track, clip));
        assert!(view.wants_reading(clip, &sound));
        view.begin(clip, &sound);
        assert!(!view.wants_reading(clip, &sound));
        assert_eq!(view.shown(clip, &sound), PitchShown::Reading);

        view.finish(clip, &sound, Ok(vec![note()]));
        assert!(matches!(view.shown(clip, &sound), PitchShown::Notes(n) if n.len() == 1));

        assert!(!view.toggle(track, clip));
        assert_eq!(view.shown(clip, &sound), PitchShown::Off);
    }

    #[test]
    fn a_changed_clip_is_read_again_and_a_late_answer_is_dropped() {
        let (track, clip) = (TrackId::new(), ClipId::new());
        let (old, new) = (audio(), audio());
        let mut view = PitchView::default();
        view.toggle(track, clip);
        view.begin(clip, &old);
        view.finish(clip, &old, Ok(vec![note()]));

        // The Clip now plays other audio: the notes of the old are not shown.
        assert!(view.wants_reading(clip, &new));
        assert_eq!(view.shown(clip, &new), PitchShown::Reading);
        view.begin(clip, &new);
        // The answer for the old audio arrives late.
        view.finish(clip, &old, Ok(vec![note(), note()]));
        assert_eq!(view.shown(clip, &new), PitchShown::Reading);
    }

    #[test]
    fn the_switches_are_saved_in_a_fixed_order_and_come_back() {
        let pairs: Vec<_> = (0..4).map(|_| (TrackId::new(), ClipId::new())).collect();
        let mut view = PitchView::default();
        for (track, clip) in &pairs {
            view.toggle(*track, *clip);
        }
        let saved = view.to_save();
        assert_eq!(saved.len(), 4);
        assert_eq!(saved, view.to_save());

        let mut again = PitchView::default();
        again.restore(&saved);
        assert!(pairs.iter().all(|(_, clip)| again.is_on(*clip)));
        // Restoring twice does not pile the switches up.
        again.restore(&saved[..1]);
        assert_eq!(again.to_save().len(), 1);
    }

    #[test]
    fn nothing_found_and_failures_say_so() {
        let (track, clip, sound) = (TrackId::new(), ClipId::new(), audio());
        let mut view = PitchView::default();
        view.toggle(track, clip);
        view.begin(clip, &sound);
        view.finish(clip, &sound, Ok(Vec::new()));
        assert!(matches!(view.shown(clip, &sound), PitchShown::Nothing(_)));
        view.begin(clip, &sound);
        view.finish(clip, &sound, Err("boom".into()));
        assert_eq!(view.shown(clip, &sound), PitchShown::Nothing("boom".into()));
    }
}
