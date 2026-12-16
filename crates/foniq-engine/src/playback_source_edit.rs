//! Adding, removing and swapping the resident clips of a prepared source.

use super::*;

impl PreparedPlaybackSource {
    pub(crate) fn push_audio_clip(&mut self, clip: EngineClip) {
        // Off-callback construction prepares the matching future removal owner.
        let required = self.clips.len() + 1;
        if self.removed_audio_clips.capacity() < required {
            self.removed_audio_clips
                .reserve(required - self.removed_audio_clips.len());
        }
        self.clips.push(clip);
    }

    pub(crate) fn remove_audio_clips(&mut self, id: ClipId) {
        debug_assert!(self.removed_audio_clips.is_empty());
        debug_assert!(self.removed_audio_clips.capacity() >= self.clips.len());
        for clip in self.clips.extract_if(.., |clip| clip.id == id) {
            self.removed_audio_clips.push(clip);
        }
    }

    pub(crate) fn push_note_clip(&mut self, clip: EngineNoteClip) {
        let required = self.note_clips.len() + 1;
        if self.removed_note_clips.capacity() < required {
            self.removed_note_clips
                .reserve(required - self.removed_note_clips.len());
        }
        self.note_clips.push(clip);
    }

    pub(crate) fn remove_note_clips(&mut self, id: ClipId) {
        debug_assert!(self.removed_note_clips.is_empty());
        debug_assert!(self.removed_note_clips.capacity() >= self.note_clips.len());
        for clip in self.note_clips.extract_if(.., |clip| clip.id == id) {
            self.removed_note_clips.push(clip);
        }
    }

    pub(crate) fn pop_removed_note_clip(&mut self) -> Option<EngineNoteClip> {
        self.removed_note_clips.pop()
    }

    pub(crate) fn has_removed_note_clips(&self) -> bool {
        !self.removed_note_clips.is_empty()
    }

    pub(crate) fn pop_removed_audio_clip(&mut self) -> Option<EngineClip> {
        self.removed_audio_clips.pop()
    }

    pub(crate) fn has_removed_audio_clips(&self) -> bool {
        !self.removed_audio_clips.is_empty()
    }

    pub fn set_clip_playback_direction(
        &mut self,
        clip_id: ClipId,
        direction: ClipPlaybackDirection,
    ) {
        if let Some(clip) = self.clips.iter_mut().find(|clip| clip.id == clip_id) {
            clip.playback_direction = direction;
        }
    }

    #[must_use = "retire the displaced or rejected marker owner outside the audio callback"]
    pub fn set_clip_warp_markers(
        &mut self,
        clip_id: ClipId,
        mut warp_markers: WarpMarkers,
    ) -> WarpMarkers {
        if let Some(clip) = self.clips.iter_mut().find(|clip| clip.id == clip_id) {
            std::mem::swap(&mut clip.warp_markers, &mut warp_markers);
        }
        warp_markers
    }
}
