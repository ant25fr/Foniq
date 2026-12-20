//! Renders of what a corrupt project file or a broken controller recorded into
//! a clip could hold: pitches past MIDI's range, non-finite times and lengths,
//! inverted loops, extreme tempos. None may panic the renderer (the same
//! `process` the audio thread runs), and the output must stay finite.

use std::panic::{catch_unwind, AssertUnwindSafe};

use super::*;
use foniq_core::constants::{DEFAULT_TRACK_GAIN, DEFAULT_TRACK_PAN};
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo, TrackKind};

fn synth_track(kind: InstrumentKind) -> TrackInfo {
    let mut track = bare_track("Synth");
    track.kind = TrackKind::Instrument(kind);
    track.instrument = Some(kind);
    track.native_instrument = None;
    track.gain = DEFAULT_TRACK_GAIN;
    track.pan = DEFAULT_TRACK_PAN;
    track
}

fn clip(track: TrackId, notes: Vec<MidiNote>) -> NoteClipInfo {
    NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        track_id: track,
        name: "hostile".into(),
        position_beats: 0.0,
        duration_beats: 4.0,
        start_marker_beats: None,
        loop_enabled: false,
        loop_start_beats: 0.0,
        loop_end_beats: 0.0,
        groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
        scale: None,
        color_index: None,
        notes,
    }
}

fn note(pitch: u8, velocity: u8, start_beat: f64, duration_beats: f64) -> MidiNote {
    MidiNote {
        pitch,
        velocity,
        start_beat,
        duration_beats,
        play: Default::default(),
    }
}

fn request(track: TrackInfo, note_clip: NoteClipInfo, bpm: f64) -> BounceRequest {
    BounceRequest {
        mode: BounceMode::Track(track.id),
        tracks: vec![track],
        master: None,
        buses: Vec::new(),
        audio_clips: Vec::new(),
        note_clips: vec![note_clip],
        clip_audio: HashMap::new(),
        sampler_audio: HashMap::new(),
        drum_pad_audio: HashMap::new(),
        range_samples: (0, 16_000),
        bpm,
        sample_rate: 8_000,
        swing: foniq_core::perform::SwingAmount::STRAIGHT,
    }
}

/// A case: its name, the clip's notes, a change to the clip, the tempo.
type HostileCase = (
    &'static str,
    Vec<MidiNote>,
    Box<dyn Fn(&mut NoteClipInfo)>,
    f64,
);

fn hostile_cases() -> Vec<HostileCase> {
    let keep = || -> Box<dyn Fn(&mut NoteClipInfo)> { Box::new(|_| {}) };
    vec![
        (
            "pitches past 127",
            vec![
                note(128, 100, 0.0, 1.0),
                note(200, 100, 0.5, 1.0),
                note(255, 255, 1.0, 0.5),
            ],
            keep(),
            120.0,
        ),
        (
            "non-finite note times",
            vec![
                note(60, 100, f64::NAN, 1.0),
                note(62, 100, 0.0, f64::NAN),
                note(64, 100, f64::INFINITY, 1.0),
                note(65, 100, 0.0, f64::INFINITY),
                note(67, 100, -5.0, 1.0),
                note(69, 100, 0.0, -1.0),
                note(71, 0, 0.0, 1.0),
            ],
            keep(),
            120.0,
        ),
        (
            "inverted and empty loops",
            vec![note(60, 100, 0.0, 1.0)],
            Box::new(|clip: &mut NoteClipInfo| {
                clip.loop_enabled = true;
                clip.loop_start_beats = 3.0;
                clip.loop_end_beats = 1.0;
            }),
            120.0,
        ),
        (
            "zero-length loop",
            vec![note(60, 100, 0.0, 1.0)],
            Box::new(|clip: &mut NoteClipInfo| {
                clip.loop_enabled = true;
                clip.loop_start_beats = 1.0;
                clip.loop_end_beats = 1.0;
            }),
            120.0,
        ),
        (
            "non-finite clip bounds",
            vec![note(60, 100, 0.0, 1.0)],
            Box::new(|clip: &mut NoteClipInfo| {
                clip.position_beats = f64::NAN;
                clip.duration_beats = f64::INFINITY;
                clip.start_marker_beats = Some(f64::NAN);
                clip.loop_enabled = true;
                clip.loop_start_beats = f64::NAN;
                clip.loop_end_beats = f64::INFINITY;
            }),
            120.0,
        ),
        (
            "zero-length clip",
            vec![note(60, 100, 0.0, 1.0)],
            Box::new(|clip: &mut NoteClipInfo| clip.duration_beats = 0.0),
            120.0,
        ),
        (
            "very slow tempo",
            vec![note(60, 100, 0.0, 1.0)],
            keep(),
            1.0,
        ),
        (
            "very fast tempo",
            vec![note(60, 100, 0.0, 1.0)],
            keep(),
            999.0,
        ),
        (
            "thousands of notes on one beat",
            (0..4_000)
                .map(|i| note((i % 128) as u8, 100, 0.0, 0.01))
                .collect(),
            keep(),
            120.0,
        ),
    ]
}

#[test]
fn hostile_note_clips_render_without_panicking() {
    let mut failures = Vec::new();
    for kind in [
        InstrumentKind::SubtractiveSynth,
        InstrumentKind::DrumRack,
        InstrumentKind::AnalogDrums,
    ] {
        for (name, notes, shape, bpm) in hostile_cases() {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let track = synth_track(kind);
                let mut note_clip = clip(track.id, notes.clone());
                shape(&mut note_clip);
                let result = render_offline(&request(track, note_clip, bpm));
                result
                    .audio
                    .channels
                    .iter()
                    .flatten()
                    .all(|sample| sample.is_finite())
            }));
            match outcome {
                Ok(true) => {}
                Ok(false) => failures.push(format!("{kind:?}, {name}: non-finite output")),
                Err(panic) => failures.push(format!(
                    "{kind:?}, {name}: {}",
                    panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default()
                )),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
