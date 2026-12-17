//! An export plays the zones of a multisample Sampler, as the live engine does.

use super::*;

fn request(zone_media: Vec<Option<(Arc<DecodedAudio>, String)>>) -> BounceRequest {
    let mut track = bare_track("Keys");
    track.kind = TrackKind::Midi;
    track.instrument = Some(InstrumentKind::Sampler);
    let zone = |low, high| foniq_core::track::SamplerZoneInfo {
        source: foniq_core::track::MediaSourceRef::LocalFile {
            path: "zone.wav".into(),
        },
        root: 60,
        key_low: low,
        key_high: high,
        velocity_low: 1,
        velocity_high: 127,
    };
    track.native_instrument = Some(InstrumentStateInfo::Sampler {
        params: Vec::new(),
        source: None,
        zones: vec![zone(0, 59), zone(60, 127)],
    });
    let tid = track.id;
    let mut sampler_audio = HashMap::new();
    sampler_audio.insert(
        tid,
        crate::render::SamplerMedia {
            main: None,
            zones: zone_media,
        },
    );
    BounceRequest {
        tracks: vec![track],
        master: None,
        buses: Vec::new(),
        audio_clips: Vec::new(),
        note_clips: vec![NoteClipInfo {
            controllers: Default::default(),
            muted: false,
            id: ClipId::new(),
            track_id: tid,
            name: "Hit".into(),
            position_beats: 0.0,
            duration_beats: 1.0,
            start_marker_beats: None,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 0.0,
            groove_grid: Default::default(),
            scale: None,
            color_index: None,
            notes: vec![MidiNote {
                pitch: 72,
                velocity: 100,
                start_beat: 0.0,
                duration_beats: 0.5,
                play: Default::default(),
            }],
        }],
        clip_audio: HashMap::new(),
        sampler_audio,
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Master,
        range_samples: (0, 8192),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    }
}

fn loudest(request: &BounceRequest) -> f32 {
    render_offline(request)
        .audio
        .channels
        .iter()
        .flatten()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
}

#[test]
fn an_export_plays_the_zone_the_note_falls_in() {
    // The high zone (60..=127) holds the loud sample, the low one a silent.
    let media = vec![
        Some((audio_of(44_100, 0.0), "low".to_string())),
        Some((audio_of(44_100, 0.5), "high".to_string())),
    ];
    assert!(loudest(&request(media)) > 0.05);
    // With the high zone's file unreadable, the note falls in no zone.
    let media = vec![Some((audio_of(44_100, 0.5), "low".to_string())), None];
    assert!(loudest(&request(media)) < 1e-6);
}
