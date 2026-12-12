//! Opening a project whose file holds what no version of FONIQ writes: a
//! hand-edited, half-synced or damaged file. Values JSON can carry but the
//! interface never produces (pitches past 127, huge or negative lengths and
//! times, extreme gains and tempos, references to tracks that do not exist,
//! more parameters than a device has) must open, show and play without a
//! panic.

use std::panic::{catch_unwind, AssertUnwindSafe};

use foniq_core::effect::{EffectInfo, EffectType};
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo, TrackKind};
use foniq_core::track::TrackInfo;

use super::test_support::app;
use super::{load_project_async, save_project_async};

fn note(pitch: u8, velocity: u8, start_beat: f64, duration_beats: f64) -> MidiNote {
    MidiNote {
        pitch,
        velocity,
        start_beat,
        duration_beats,
        play: Default::default(),
    }
}

fn hostile_project() -> foniq_project::Project {
    let mut project = foniq_project::Project::default();
    let mut synth = TrackInfo::new("Synth");
    synth.kind = TrackKind::Instrument(InstrumentKind::SubtractiveSynth);
    synth.instrument = Some(InstrumentKind::SubtractiveSynth);
    synth.gain = f32::MAX;
    synth.pan = -1.0e30;
    synth.color_index = u8::MAX;
    let ghost = TrackId::new();
    synth.sends = vec![(ghost, 1.0e30)];
    synth.pre_fader_sends = vec![ghost];
    synth.effects = EffectType::all()
        .iter()
        .map(|&effect_type| EffectInfo {
            grid: None,
            id: EffectId::new(),
            effect_type,
            bypass: false,
            params: vec![1.0e30; 300],
            plugin: None,
            sidechains: Vec::new(),
            inactive_sidechains: Vec::new(),
            rack: None,
        })
        .collect();
    let synth_id = synth.id;
    project.tracks.push(synth);

    let mut drums = TrackInfo::new("");
    drums.kind = TrackKind::Instrument(InstrumentKind::DrumRack);
    drums.instrument = Some(InstrumentKind::DrumRack);
    drums.gain = -1.0e30;
    let drums_id = drums.id;
    project.tracks.push(drums);

    let clip =
        |track_id: TrackId, notes: Vec<MidiNote>, position: f64, duration: f64| NoteClipInfo {
            muted: false,
            id: ClipId::new(),
            track_id,
            name: String::new(),
            position_beats: position,
            duration_beats: duration,
            start_marker_beats: Some(-50.0),
            loop_enabled: true,
            loop_start_beats: 8.0,
            loop_end_beats: 2.0,
            groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
            scale: None,
            color_index: Some(u8::MAX),
            notes,
        };
    let wild = vec![
        note(128, 100, 0.0, 1.0),
        note(200, 255, 0.5, 1.0),
        note(255, 0, 1.0, -4.0),
        note(60, 100, -3.0, 1.0e12),
        note(61, 100, 1.0e15, 1.0),
        note(62, 100, 0.25, 0.0),
    ];
    project.arrange.note_clips = vec![
        clip(synth_id, wild.clone(), 0.0, 4.0),
        clip(synth_id, wild.clone(), -16.0, 1.0e9),
        clip(drums_id, wild.clone(), 2.0, 0.0),
        clip(drums_id, wild, 1.0e12, 4.0),
        clip(ghost, vec![note(60, 100, 0.0, 1.0)], 0.0, 4.0),
    ];
    project.armed_midi_track = Some(ghost);
    project.midi_mappings = vec![foniq_core::midi_map::MidiMapping {
        cc: 200,
        track_id: ghost,
        target: foniq_core::automation::AutomationTarget::TrackGain,
    }];
    project.bpm = 1.0e9;
    project
}

#[tokio::test]
async fn a_damaged_project_opens_shows_and_plays_without_a_panic() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("damaged.json");
    save_project_async(path.clone(), None, hostile_project())
        .await
        .unwrap();
    for bpm in [1.0e9, 0.0, -120.0, 1.0e-9] {
        // A tempo outside every range the interface allows, written by hand.
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        json["bpm"] = serde_json::json!(bpm);
        std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();

        let loaded = match load_project_async(
            path.clone(),
            foniq_core::constants::DEFAULT_SAMPLE_RATE,
        )
        .await
        {
            Ok(loaded) => loaded,
            // Refusing the file with a message is a fine answer too.
            Err(_) => continue,
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            let mut app = app();
            app.rebuild_from_loaded_project(loaded);
            let _ = app.view();
            let end = app
                .state
                .total_duration_samples()
                .min(u64::from(foniq_core::constants::DEFAULT_SAMPLE_RATE) * 2);
            let request = app.offline_render_request(
                foniq_engine::render::BounceMode::Master,
                (0, end.max(4_096)),
            );
            let rendered = foniq_engine::render::render_offline(&request);
            assert!(
                rendered
                    .audio
                    .channels
                    .iter()
                    .flatten()
                    .all(|s| s.is_finite()),
                "non-finite output"
            );
            let _ = app.project_for_save();
        }));
        if let Err(panic) = outcome {
            let message = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            panic!("bpm {bpm}: {message}");
        }
    }
}
