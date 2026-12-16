//! Tags read back by the decoder that opens the application's files.

use foniq_core::wav_depth::{ExportFormat, ExportSettings, Mp3Rate, WavBitDepth};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardTagKey};
use symphonia::core::probe::Hint;

use super::*;
use crate::file_io::{decode_audio_file, write_audio_file_dithered, DecodedAudio};

fn second() -> DecodedAudio {
    let samples: Vec<f32> = (0..44_100).map(|i| (i as f32 * 0.02).sin() * 0.5).collect();
    DecodedAudio {
        channels: vec![samples.clone(), samples],
        sample_rate: 44_100,
    }
}

fn tags_of(path: &std::path::Path) -> Vec<(StandardTagKey, String)> {
    let source = MediaSourceStream::new(
        Box::new(std::fs::File::open(path).unwrap()),
        Default::default(),
    );
    let mut probed = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .unwrap();
    let mut found = Vec::new();
    let mut take = |revision: &symphonia::core::meta::MetadataRevision| {
        for tag in revision.tags() {
            if let Some(key) = tag.std_key {
                // A WAV text ends with a zero, which the decoder keeps.
                let text = tag.value.to_string();
                found.push((key, text.trim_end_matches('\0').to_string()));
            }
        }
    };
    if let Some(metadata) = probed.metadata.get() {
        if let Some(revision) = metadata.current() {
            take(revision);
        }
    }
    if let Some(revision) = probed.format.metadata().current() {
        take(revision);
    }
    found
}

#[test]
fn a_title_and_artist_beyond_latin_1_come_back_from_every_format() {
    let folder = tempfile::tempdir().unwrap();
    for format in [ExportFormat::Wav, ExportFormat::Flac, ExportFormat::Mp3] {
        let path = folder.path().join(format!("a.{}", format.extension()));
        let settings = ExportSettings {
            depth: WavBitDepth::Int24,
            artist: "Zoë Ōkami".into(),
            ..Default::default()
        };
        write_audio_file_dithered(&path, &second(), format, settings, "Nuit 夜").unwrap();
        let tags = tags_of(&path);
        let has = |key, text: &str| tags.contains(&(key, text.to_string()));
        assert!(
            has(StandardTagKey::TrackTitle, "Nuit 夜"),
            "{format:?}: {tags:?}"
        );
        assert!(
            has(StandardTagKey::Artist, "Zoë Ōkami"),
            "{format:?}: {tags:?}"
        );
        assert!(decode_audio_file(&path).unwrap().num_frames() >= 44_100);
    }
}

#[test]
fn nothing_to_say_leaves_a_file_untouched() {
    assert_eq!(tag_mp3(vec![1, 2], Tags::default()), [1, 2]);
    assert_eq!(tag_flac(vec![1, 2], Tags::default()), [1, 2]);
    assert_eq!(tag_wav(vec![1, 2], Tags::default()), [1, 2]);
}

#[test]
fn the_bit_rate_sets_the_size() {
    let folder = tempfile::tempdir().unwrap();
    // `Mp3Rate::ALL`, each with its kbit/s.
    let kbps = [128.0, 192.0, 256.0, 320.0];
    let sizes = Mp3Rate::ALL.map(|mp3_rate| {
        let path = folder.path().join(format!("{mp3_rate:?}.mp3"));
        let settings = ExportSettings {
            mp3_rate,
            ..Default::default()
        };
        write_audio_file_dithered(&path, &second(), ExportFormat::Mp3, settings, "").unwrap();
        std::fs::metadata(path).unwrap().len() as f64
    });
    for ((size, rate), kbps) in sizes.into_iter().zip(Mp3Rate::ALL).zip(kbps) {
        // About a second of sound, with the encoder's few frames of padding.
        let seconds = size * 8.0 / (kbps * 1_000.0);
        assert!((0.98..1.2).contains(&seconds), "{rate:?}: {seconds}");
    }
}

#[test]
fn years_turn_over_at_new_year() {
    assert_eq!(year_of(0), 1970);
    // The last second of 2026 and the first of 2027.
    assert_eq!(year_of(1_798_761_599), 2026);
    assert_eq!(year_of(1_798_761_600), 2027);
    // A leap day.
    assert_eq!(year_of(1_709_164_800), 2024);
}

#[test]
fn a_variable_rate_mp3_decodes_and_spends_less_on_a_plain_tone() {
    let folder = tempfile::tempdir().unwrap();
    let write = |mp3_rate| {
        let path = folder.path().join(format!("{mp3_rate:?}.mp3"));
        let settings = ExportSettings {
            mp3_rate,
            ..Default::default()
        };
        write_audio_file_dithered(&path, &second(), ExportFormat::Mp3, settings, "").unwrap();
        path
    };
    let constant = std::fs::metadata(write(Mp3Rate::Kbps320)).unwrap().len();
    for rate in Mp3Rate::VARIABLE {
        let path = write(rate);
        assert!(
            std::fs::metadata(&path).unwrap().len() < constant,
            "{rate:?}"
        );
        let decoded = crate::file_io::decode_audio_file(&path).unwrap();
        // About the second it holds, with the encoder's padding.
        let seconds = decoded.num_frames() as f64 / f64::from(decoded.sample_rate);
        assert!((0.98..1.1).contains(&seconds), "{rate:?}: {seconds}");
    }
}
