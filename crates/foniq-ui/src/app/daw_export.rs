//! The audio a DAWproject export takes from the open project: Clips written
//! as they are heard, and the format of media that is not a WAV.

use foniq_audio_io::file_io::{decode_audio_cursor, encode_wav_as};
use foniq_core::wav_depth::WavBitDepth;
use foniq_project::dawproject::{ExportMedia, MediaFormat};

use crate::played_audio::{differs_from_its_source, heard_audio};
use crate::state::UiClip;

use super::*;

impl App {
    /// The Arrange's Audio Clips that their source file alone cannot say.
    pub(super) fn processed_arrange_clips(&self) -> Vec<UiClip> {
        self.state
            .arrangement
            .timeline
            .by_track
            .values()
            .flat_map(|content| &content.clips)
            .filter(|clip| differs_from_its_source(clip))
            .cloned()
            .collect()
    }
}

/// Renders `processed`; run off the interface thread.
pub(super) fn export_media(processed: &[UiClip]) -> ExportMedia {
    ExportMedia {
        rendered: processed
            .iter()
            .map(|clip| {
                // Float keeps what a gain pushes above full scale.
                let bytes = encode_wav_as(&heard_audio(clip), WavBitDepth::Float32);
                (clip.id, bytes)
            })
            .collect(),
        probe: Some(media_format),
    }
}

fn media_format(bytes: &[u8], extension: &str) -> Option<MediaFormat> {
    let audio = decode_audio_cursor(std::io::Cursor::new(bytes.to_vec()), Some(extension)).ok()?;
    Some((
        audio.sample_rate,
        u16::try_from(audio.num_channels()).ok()?,
        audio.num_frames() as u64,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_processed_clips_are_rendered() {
        let mut app = super::super::test_support::app();
        let track = foniq_core::id::TrackId::new();
        let plain = UiClip::test_clip(0, 64);
        let mut stretched = UiClip::test_clip(64, 64);
        stretched.stretch = foniq_core::clip_stretch::ClipStretch::new(2.0);
        let expected = stretched.id;
        app.state
            .arrange_content_mut(track)
            .clips
            .extend([plain, stretched]);

        let media = export_media(&app.processed_arrange_clips());

        assert_eq!(media.rendered.keys().collect::<Vec<_>>(), [&expected]);
        let format = media_format(&media.rendered[&expected], "wav").unwrap();
        assert_eq!(format, (48_000, 1, 64));
    }
}
