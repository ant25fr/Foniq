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
        cuts: None,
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

#[test]
fn an_export_cuts_a_sample_at_its_attacks_as_the_live_engine_does() {
    use foniq_instruments::sampler::{default_params, param};
    let mut hit = vec![0.0; 44_100];
    for (i, sample) in hit.iter_mut().skip(8_000).take(4_000).enumerate() {
        *sample = 0.8 * (-(i as f32) / 800.0).exp() * (i as f32 * 0.7).cos();
    }
    let audio = Arc::new(DecodedAudio {
        channels: vec![hit],
        sample_rate: 44_100,
    });
    let mut export = request(Vec::new());
    let tid = export.tracks[0].id;
    let mut params = default_params().to_vec();
    params[param::SLICE_MODE] = 1.0;
    // The note, 72, is then the second slice: the first attack. Without the
    // analysis there is one slice, and the note is silent.
    params[param::ROOT_NOTE] = 71.0;
    export.tracks[0].native_instrument = Some(InstrumentStateInfo::Sampler {
        params,
        source: None,
        zones: Vec::new(),
        cuts: None,
    });
    export.sampler_audio.insert(
        tid,
        crate::render::SamplerMedia::of_main(audio, "hit".into()),
    );
    assert!(loudest(&export) > 0.2);
}
