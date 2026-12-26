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
use foniq_core::track::{InstrumentStateInfo, TrackInfo};

use crate::state::DetailPanelTab;

use foniq_engine::commands::EngineCommand;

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
            controllers: Default::default(),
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

/// One track per instrument with every saved value far out of range, each
/// with every effect the same way and a Clip whose loop is next to nothing.
fn out_of_range_devices(value: f32) -> foniq_project::Project {
    let mut project = foniq_project::Project::default();
    for kind in [
        InstrumentKind::SubtractiveSynth,
        InstrumentKind::Sampler,
        InstrumentKind::WavetableSynth,
        InstrumentKind::FmSynth,
        InstrumentKind::PluckedString,
        InstrumentKind::AnalogDrums,
        InstrumentKind::Mallets,
        InstrumentKind::HybridSynth,
        InstrumentKind::GranularSynth,
    ] {
        let mut track = TrackInfo::new(kind.name());
        track.kind = TrackKind::Instrument(kind);
        track.instrument = Some(kind);
        let params = vec![value; 300];
        track.native_instrument = Some(match kind {
            InstrumentKind::SubtractiveSynth => InstrumentStateInfo::SubtractiveSynth { params },
            InstrumentKind::Sampler => InstrumentStateInfo::Sampler {
                zones: Vec::new(),
                params,
                source: None,
                cuts: None,
            },
            InstrumentKind::WavetableSynth => InstrumentStateInfo::WavetableSynth { params },
            InstrumentKind::FmSynth => InstrumentStateInfo::FmSynth { params },
            InstrumentKind::PluckedString => InstrumentStateInfo::PluckedString { params },
            InstrumentKind::AnalogDrums => InstrumentStateInfo::AnalogDrums { params },
            InstrumentKind::Mallets => InstrumentStateInfo::Mallets { params },
            InstrumentKind::HybridSynth => InstrumentStateInfo::HybridSynth {
                params,
                table: None,
            },
            _ => InstrumentStateInfo::GranularSynth { params },
        });
        project.tracks.push(track);
    }
    let mut effects = TrackInfo::new("Effects");
    effects.effects = EffectType::all()
        .iter()
        .map(|&effect_type| EffectInfo {
            grid: None,
            id: EffectId::new(),
            effect_type,
            bypass: false,
            params: vec![value; 300],
            plugin: None,
            sidechains: Vec::new(),
            inactive_sidechains: Vec::new(),
            rack: None,
        })
        .collect();
    // A rack holding every effect it can, each as far out.
    let devices: Vec<foniq_core::rack::RackDevice> = EffectType::all()
        .iter()
        .map(|&effect_type| foniq_core::rack::RackDevice {
            effect_type,
            params: vec![value; 300],
            bypass: false,
        })
        .collect();
    for chunk in devices.chunks(8) {
        let mut rack = foniq_core::rack::RackState::default();
        rack.chains[0].devices = chunk.to_vec();
        effects.effects.push(EffectInfo {
            grid: None,
            id: EffectId::new(),
            effect_type: EffectType::Rack,
            bypass: false,
            params: vec![value; 300],
            plugin: None,
            sidechains: Vec::new(),
            inactive_sidechains: Vec::new(),
            rack: Some(rack),
        });
    }
    let looped = project.tracks[0].id;
    project.tracks.push(effects);
    project.arrange.note_clips = vec![NoteClipInfo {
        controllers: Default::default(),
        muted: false,
        id: ClipId::new(),
        track_id: looped,
        name: String::new(),
        position_beats: 0.0,
        duration_beats: 16_384.0,
        start_marker_beats: None,
        loop_enabled: true,
        loop_start_beats: 0.0,
        loop_end_beats: 1.0e-9,
        groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
        scale: None,
        color_index: None,
        notes: vec![note(60, 100, 0.0, 1.0)],
    }];
    project
}

/// Draws the window as the software renderer does, which panics on a colour
/// or a point it cannot take.
pub(super) fn draw(app: &super::App) {
    let size = iced::Size::new(app.state.view.window_width, app.state.view.window_height);
    let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let mut ui = iced_runtime::user_interface::UserInterface::build(
        app.view(),
        size,
        iced_runtime::user_interface::Cache::default(),
        &mut renderer,
    );
    ui.draw(
        &mut renderer,
        &iced::Theme::Dark,
        &iced::advanced::renderer::Style {
            text_color: iced::Color::WHITE,
        },
        iced::mouse::Cursor::Unavailable,
    );
}

#[tokio::test]
async fn a_project_with_values_no_control_reaches_is_drawn_without_a_panic() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("out_of_range.json");
    for value in [-1.0e30, -1.0, 1.0e30] {
        save_project_async(path.clone(), None, out_of_range_devices(value))
            .await
            .unwrap();
        let loaded = load_project_async(path.clone(), foniq_core::constants::DEFAULT_SAMPLE_RATE)
            .await
            .unwrap();
        let mut app = app();
        app.rebuild_from_loaded_project(loaded);
        app.state.view.window_width = 1600.0;
        app.state.view.window_height = 960.0;
        let tracks: Vec<TrackId> = app
            .state
            .project_tracks
            .tracks
            .iter()
            .map(|t| t.id)
            .collect();
        for track in tracks {
            app.state.arrangement.selected_track = Some(track);
            app.state.arrangement.selected_note_clip = app
                .state
                .arrange_content(track)
                .and_then(|content| content.note_clips.first())
                .map(|clip| (track, clip.id));
            for tab in [DetailPanelTab::Devices, DetailPanelTab::Clip] {
                app.state.view.detail_panel_tab = tab;
                draw(&app);
            }
        }
    }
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

#[tokio::test]
async fn the_engine_is_sent_the_values_the_cards_show() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("loud.json");
    let mut track = TrackInfo::new("Loud");
    track.effects.push(EffectInfo {
        grid: None,
        id: EffectId::new(),
        effect_type: EffectType::Gain,
        bypass: false,
        params: vec![1.0e30],
        plugin: None,
        sidechains: Vec::new(),
        inactive_sidechains: Vec::new(),
        rack: None,
    });
    let id = track.effects[0].id;
    let mut project = foniq_project::Project::default();
    project.tracks.push(track);
    save_project_async(path.clone(), None, project)
        .await
        .unwrap();
    let loaded = load_project_async(path, foniq_core::constants::DEFAULT_SAMPLE_RATE)
        .await
        .unwrap();
    let mut app = app();
    let (commands, mut received) = rtrb::RingBuffer::new(4_096);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        foniq_engine::transport_ring::transport_ring().0,
    );
    app.rebuild_from_loaded_project(loaded);

    let shown = app
        .state
        .project_tracks
        .tracks
        .iter()
        .flat_map(|track| &track.effects)
        .find(|effect| effect.id == id)
        .map(|effect| effect.params[0])
        .unwrap();
    let sent: Vec<f32> = std::iter::from_fn(|| received.pop().ok())
        .filter_map(|command| match command {
            EngineCommand::SetEffectParam {
                effect_id, value, ..
            } if effect_id == id => Some(value),
            _ => None,
        })
        .collect();
    assert_eq!(sent, vec![shown]);
}

#[tokio::test]
async fn groups_and_sends_wired_in_a_circle_open_and_play() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("circle.json");
    let mut project = foniq_project::Project::default();
    let (a, b) = (TrackId::new(), TrackId::new());
    for (id, other) in [(a, b), (b, a)] {
        let mut group = TrackInfo::new("Group");
        group.id = id;
        group.is_group = true;
        group.output = Some(other);
        group.sends = vec![(other, 1.0)];
        project.buses.push(group);
    }
    let mut track = TrackInfo::new("Inside");
    track.output = Some(a);
    let inside = track.id;
    project.tracks.push(track);
    save_project_async(path.clone(), None, project)
        .await
        .unwrap();
    let loaded = load_project_async(path, foniq_core::constants::DEFAULT_SAMPLE_RATE)
        .await
        .unwrap();
    let mut app = app();
    app.rebuild_from_loaded_project(loaded);
    app.state.view.window_width = 1600.0;
    app.state.view.window_height = 960.0;
    app.state.arrangement.selected_track = Some(inside);
    for workspace in [
        crate::state::Workspace::Arrange,
        crate::state::Workspace::Mix,
        crate::state::Workspace::Perform,
    ] {
        app.state.view.workspace = workspace;
        draw(&app);
    }
    let request = app.offline_render_request(foniq_engine::render::BounceMode::Master, (0, 4_096));
    let rendered = foniq_engine::render::render_offline(&request);
    assert!(rendered
        .audio
        .channels
        .iter()
        .flatten()
        .all(|s| s.is_finite()));
}

#[tokio::test]
async fn a_channel_written_twice_is_opened_once() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("twice.json");
    let mut project = foniq_project::Project::default();
    let track = TrackInfo::new("Twice");
    let mut group = TrackInfo::new("Group");
    group.is_group = true;
    project.tracks = vec![track.clone(), track.clone()];
    project.buses = vec![group.clone(), group];
    save_project_async(path.clone(), None, project)
        .await
        .unwrap();
    let loaded = load_project_async(path, foniq_core::constants::DEFAULT_SAMPLE_RATE)
        .await
        .unwrap();
    let mut app = app();
    app.rebuild_from_loaded_project(loaded);

    assert_eq!(app.state.project_tracks.tracks.len(), 1);
    assert_eq!(app.state.project_tracks.buses.len(), 1);
    let request = app.offline_render_request(foniq_engine::render::BounceMode::Master, (0, 4_096));
    let rendered = foniq_engine::render::render_offline(&request);
    assert!(!rendered.audio.channels.is_empty());
}
