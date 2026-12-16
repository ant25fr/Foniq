//! Offline render tests: clips and instruments.

use super::*;

#[test]
fn mute_silences_master_bounce() {
    let mut track = bare_track("audio");
    track.mute = true;
    let tid = track.id;
    let audio = audio_of(100, 0.7);
    let cid = ClipId::new();
    let clip = ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: cid,
        track_id: tid,
        name: "c".into(),
        position: 0,
        source_offset: 0,
        start_marker: None,
        duration: 100,
        source: None,
        file_path: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        gain_db: Default::default(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: Default::default(),
        transpose: Default::default(),
        original_bpm: None,
        warped: false,
        warped_to_bpm: None,
    };
    let mut clip_audio = HashMap::new();
    clip_audio.insert(cid, audio);

    let req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: vec![clip],
        note_clips: Vec::new(),
        clip_audio,
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Master,
        range_samples: (0, 100),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let out = render_offline(&req);
    assert!(out.audio.channels[0].iter().all(|&s| s.abs() < 1e-6));
}

#[test]
fn track_mode_ignores_mute() {
    let mut track = bare_track("audio");
    track.mute = true;
    let tid = track.id;
    let audio = audio_of(100, 0.5);
    let cid = ClipId::new();
    let clip = ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: cid,
        track_id: tid,
        name: "c".into(),
        position: 0,
        source_offset: 0,
        start_marker: None,
        duration: 100,
        source: None,
        file_path: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        gain_db: Default::default(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: Default::default(),
        transpose: Default::default(),
        original_bpm: None,
        warped: false,
        warped_to_bpm: None,
    };
    let mut clip_audio = HashMap::new();
    clip_audio.insert(cid, audio);
    let req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: vec![clip],
        note_clips: Vec::new(),
        clip_audio,
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Track(tid),
        range_samples: (0, 100),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let out = render_offline(&req);
    assert!(out.audio.channels[0].iter().any(|&s| s.abs() > 1e-4));
}

#[test]
fn clip_mode_isolates_single_clip() {
    let mut track = bare_track("audio");
    let tid = track.id;
    track.pan = DEFAULT_TRACK_PAN;
    let cid_a = ClipId::new();
    let cid_b = ClipId::new();
    let audio_a = audio_of(100, 0.3);
    let audio_b = audio_of(100, 0.9);
    let clip_a = ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: cid_a,
        track_id: tid,
        name: "a".into(),
        position: 0,
        source_offset: 0,
        start_marker: None,
        duration: 100,
        source: None,
        file_path: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        gain_db: Default::default(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: Default::default(),
        transpose: Default::default(),
        original_bpm: None,
        warped: false,
        warped_to_bpm: None,
    };
    let clip_b = ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: cid_b,
        track_id: tid,
        name: "b".into(),
        position: 0,
        source_offset: 0,
        start_marker: None,
        duration: 100,
        source: None,
        file_path: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: 0,
        gain_db: Default::default(),
        fades: Default::default(),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        warp_markers: Default::default(),
        transpose: Default::default(),
        original_bpm: None,
        warped: false,
        warped_to_bpm: None,
    };
    let mut clip_audio = HashMap::new();
    clip_audio.insert(cid_a, audio_a);
    clip_audio.insert(cid_b, audio_b);

    let req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: vec![clip_a, clip_b],
        note_clips: Vec::new(),
        clip_audio,
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Clip {
            track_id: tid,
            clip_id: cid_a,
            is_note_clip: false,
        },
        range_samples: (0, 100),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let out = render_offline(&req);
    let expected = 0.3 * std::f32::consts::FRAC_1_SQRT_2;
    assert!((out.audio.channels[0][0] - expected).abs() < 1e-4);
}

#[test]
fn synth_note_clip_produces_audio() {
    let tid = TrackId::new();
    let cid = ClipId::new();
    let track = TrackInfo {
        id: tid,
        name: "Synth".into(),
        gain: DEFAULT_TRACK_GAIN,
        pan: DEFAULT_TRACK_PAN,
        mute: false,
        solo: false,
        audio_input_route: Default::default(),
        input_monitoring: Default::default(),
        swing_offset: None,
        track_delay_ms: 0.0,
        midi_output: None,
        effects: Vec::new(),
        kind: TrackKind::Instrument(InstrumentKind::SubtractiveSynth),
        color_index: 0,
        instrument: Some(InstrumentKind::SubtractiveSynth),
        native_instrument: Some(InstrumentStateInfo::SubtractiveSynth { params: Vec::new() }),
        plugin_instrument: None,
        automation: Vec::new(),
        sends: Vec::new(),
        pre_fader_sends: Vec::new(),
        output: None,
        is_group: false,
        folded: false,
        frozen_clip: None,
        midi_effects: Default::default(),
        modulators: Vec::new(),
        midi_from: None,
    };
    let note_clip = NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: cid,
        track_id: tid,
        name: "p".into(),
        position_beats: 0.0,
        duration_beats: 1.0,
        start_marker_beats: None,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
        scale: None,
        color_index: None,
        notes: vec![MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 0.25,
            duration_beats: 0.5,
            play: Default::default(),
        }],
    };
    let mut req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: Vec::new(),
        note_clips: vec![note_clip],
        clip_audio: HashMap::new(),
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Track(tid),
        range_samples: (0, 22_050),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let straight = render_offline(&req);
    assert!(straight.audio.channels[0].iter().any(|&s| s.abs() > 1e-3));
    req.swing = foniq_core::perform::SwingAmount::new(0.75);
    let swung = render_offline(&req);
    assert_ne!(straight.audio.channels, swung.audio.channels);
}

/// A wheel written in the clip bends the notes under it, and no longer past
/// the clip's turn of its loop back to before the gesture.
#[test]
fn a_clip_s_pitch_wheel_bends_the_render() {
    use foniq_core::midi_expression::{ControllerEvent, MidiExpression};
    let tid = TrackId::new();
    let track = TrackInfo {
        id: tid,
        name: "Synth".into(),
        gain: DEFAULT_TRACK_GAIN,
        pan: DEFAULT_TRACK_PAN,
        mute: false,
        solo: false,
        audio_input_route: Default::default(),
        input_monitoring: Default::default(),
        swing_offset: None,
        track_delay_ms: 0.0,
        midi_output: None,
        effects: Vec::new(),
        kind: TrackKind::Instrument(InstrumentKind::SubtractiveSynth),
        color_index: 0,
        instrument: Some(InstrumentKind::SubtractiveSynth),
        native_instrument: Some(InstrumentStateInfo::SubtractiveSynth { params: Vec::new() }),
        plugin_instrument: None,
        automation: Vec::new(),
        sends: Vec::new(),
        pre_fader_sends: Vec::new(),
        output: None,
        is_group: false,
        folded: false,
        frozen_clip: None,
        midi_effects: Default::default(),
        modulators: Vec::new(),
        midi_from: None,
    };
    let note_clip = NoteClipInfo {
        controllers: Vec::new(),
        muted: false,
        id: ClipId::new(),
        track_id: tid,
        name: "p".into(),
        position_beats: 0.0,
        duration_beats: 2.0,
        start_marker_beats: None,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: foniq_core::perform::GrooveGrid::Off,
        scale: None,
        color_index: None,
        notes: vec![MidiNote {
            pitch: 60,
            velocity: 100,
            start_beat: 0.0,
            duration_beats: 2.0,
            play: Default::default(),
        }],
    };
    let mut req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: Vec::new(),
        note_clips: vec![note_clip],
        clip_audio: HashMap::new(),
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Track(tid),
        range_samples: (0, 44_100),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let plain = render_offline(&req);
    req.note_clips[0].controllers = vec![ControllerEvent {
        beat: 1.0,
        expression: MidiExpression::PitchBend(8191),
    }];
    let bent = render_offline(&req);
    // Beat 1 is half way: the same before it, bent after it.
    let before = ..20_000;
    assert_eq!(
        plain.audio.channels[0][before],
        bent.audio.channels[0][before]
    );
    assert_ne!(
        plain.audio.channels[0][24_000..],
        bent.audio.channels[0][24_000..]
    );
}

#[test]
fn warns_on_midi_track_with_no_native_instrument() {
    let tid = TrackId::new();
    let track = TrackInfo {
        id: tid,
        name: "Plugin Stub".into(),
        gain: DEFAULT_TRACK_GAIN,
        pan: DEFAULT_TRACK_PAN,
        mute: false,
        solo: false,
        audio_input_route: Default::default(),
        input_monitoring: Default::default(),
        swing_offset: None,
        track_delay_ms: 0.0,
        midi_output: None,
        effects: Vec::new(),
        kind: TrackKind::Midi,
        color_index: 0,
        instrument: None,
        native_instrument: None,
        plugin_instrument: None,
        automation: Vec::new(),
        sends: Vec::new(),
        pre_fader_sends: Vec::new(),
        output: None,
        is_group: false,
        folded: false,
        frozen_clip: None,
        midi_effects: Default::default(),
        modulators: Vec::new(),
        midi_from: None,
    };
    let req = BounceRequest {
        master: None,
        buses: Vec::new(),
        tracks: vec![track],
        audio_clips: Vec::new(),
        note_clips: Vec::new(),
        clip_audio: HashMap::new(),
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        mode: BounceMode::Track(tid),
        range_samples: (0, 4_410),
        bpm: 120.0,
        sample_rate: 44_100,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    };
    let out = render_offline(&req);
    assert!(!out.warnings.is_empty());
}
