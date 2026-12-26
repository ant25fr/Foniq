//! Save and reopen, undo and track removal. The ignored tests show open bugs.

use foniq_core::effect::EffectType;
use foniq_core::id::TrackId;
use foniq_core::midi::InstrumentKind;
use foniq_core::track::{InstrumentStateInfo, MediaSourceRef, SamplerZoneInfo, TrackInfo};

use super::test_support::{app, run_until_idle};
use super::{load_project_async, save_project_async, App};
use crate::domains::arrangement::ArrangementMsg;
use crate::domains::devices::DevicesMsg;
use crate::domains::project::ProjectMsg;
use crate::message::Message;

async fn reopen(app: &App) -> App {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("probe.foniq");
    save_project_async(path.clone(), None, app.project_for_save())
        .await
        .unwrap();
    let loaded = load_project_async(path, app.state.transport.sample_rate)
        .await
        .unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let mut reopened = super::test_support::app();
    reopened.rebuild_from_loaded_project(loaded);
    reopened
}

fn snapshot(app: &App) -> Vec<String> {
    let project = app.project_from_state();
    project
        .tracks
        .iter()
        .chain(&project.buses)
        .chain(&project.master)
        .map(|track| serde_json::to_string_pretty(track).unwrap())
        .collect()
}

#[tokio::test]
async fn a_multisample_zone_whose_file_is_missing_is_kept_by_the_next_save() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("zones.json");
    let mut track = TrackInfo::new("Keys");
    track.instrument = Some(InstrumentKind::Sampler);
    track.native_instrument = Some(InstrumentStateInfo::Sampler {
        params: Vec::new(),
        source: None,
        zones: vec![SamplerZoneInfo {
            source: MediaSourceRef::LocalFile {
                path: directory.path().join("unplugged-drive.wav"),
            },
            root: 60,
            key_low: 0,
            key_high: 127,
            velocity_low: 1,
            velocity_high: 127,
        }],
        cuts: None,
    });
    let project = foniq_project::Project {
        tracks: vec![track],
        ..Default::default()
    };
    project.save_to_file(&path).unwrap();
    let loaded = load_project_async(path, 44_100).await.unwrap();
    assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
    let mut reopened = app();
    reopened.rebuild_from_loaded_project(loaded);
    let saved = reopened.project_for_save();
    let Some(InstrumentStateInfo::Sampler { zones, .. }) = &saved.tracks[0].native_instrument
    else {
        panic!("the Sampler is gone");
    };
    assert_eq!(zones.len(), 1, "saving drops the zone of the missing file");
}

#[tokio::test]
async fn every_instrument_and_effect_survives_save_and_reopen() {
    let instruments = [
        InstrumentKind::SubtractiveSynth,
        InstrumentKind::Sampler,
        InstrumentKind::DrumRack,
        InstrumentKind::WavetableSynth,
        InstrumentKind::FmSynth,
        InstrumentKind::PluckedString,
        InstrumentKind::AnalogDrums,
        InstrumentKind::Mallets,
        InstrumentKind::HybridSynth,
        InstrumentKind::GranularSynth,
        InstrumentKind::Grid,
    ];
    use EffectType as E;
    let effects = [
        E::Gain,
        E::Filter,
        E::Delay,
        E::Reverb,
        E::Drive,
        E::Bitcrush,
        E::Compressor,
        E::AutoPan,
        E::Gate,
        E::Phaser,
        E::Eq,
        E::Echo,
        E::Saturator,
        E::Limiter,
        E::MultibandDynamics,
        E::Chorus,
        E::Flanger,
        E::StereoWidener,
        E::Imager,
        E::PitchShifter,
        E::RingModulator,
        E::FrequencyShifter,
        E::Tape,
        E::Exciter,
        E::Microshift,
        E::Duck,
        E::Maximizer,
        E::Vocoder,
        E::KeyFinder,
        E::Cabinet,
        E::Convolution,
        E::Tremolo,
        E::DeEsser,
        E::TransientShaper,
        E::Vinyl,
        E::Spyglass,
        E::Rack,
        E::ParametricEq,
        E::Grid,
    ];
    let mut app = app();
    let mut tracks = Vec::new();
    for kind in instruments {
        run_until_idle(&mut app, Message::Arrangement(ArrangementMsg::AddMidiTrack)).await;
        let id = app.state.project_tracks.tracks.last().unwrap().id;
        run_until_idle(
            &mut app,
            Message::Devices(DevicesMsg::SetTrackInstrument(id, kind)),
        )
        .await;
        let count = app.state.find_track(id).unwrap().instrument_params.len();
        for index in 0..count {
            // Deliberately coarse values: the setter clamps them.
            let value = (index % 3) as f32 * 0.5;
            run_until_idle(
                &mut app,
                Message::Devices(DevicesMsg::SetInstrumentParam(id, index, value)),
            )
            .await;
        }
        tracks.push(id);
    }
    for (chunk, track) in effects.chunks(4).zip(tracks.iter().copied()) {
        for effect in chunk {
            run_until_idle(
                &mut app,
                Message::Devices(DevicesMsg::AddEffect(track, *effect)),
            )
            .await;
        }
        let devices: Vec<_> = app
            .state
            .find_track(track)
            .unwrap()
            .effects
            .iter()
            .map(|effect| (effect.id, effect.params.len()))
            .collect();
        for (effect, count) in devices {
            for index in 0..count {
                let value = (index % 4) as f32 * 0.33;
                run_until_idle(
                    &mut app,
                    Message::Devices(DevicesMsg::SetEffectParam(track, effect, index, value)),
                )
                .await;
            }
        }
    }
    let before = snapshot(&app);
    let reopened = reopen(&app).await;
    let after = snapshot(&reopened);
    let differences: Vec<String> = before
        .iter()
        .zip(&after)
        .filter(|(a, b)| a != b)
        .map(|(a, b)| {
            let (a, b): (Vec<_>, Vec<_>) = (a.lines().collect(), b.lines().collect());
            let at = a
                .iter()
                .zip(&b)
                .position(|(x, y)| x != y)
                .unwrap_or(a.len().min(b.len()));
            let from = at.saturating_sub(12);
            format!(
                "before:\n{}\nafter:\n{}",
                a[from..(at + 4).min(a.len())].join("\n"),
                b[from..(at + 4).min(b.len())].join("\n")
            )
        })
        .collect();
    assert_eq!(before.len(), after.len());
    assert!(differences.is_empty(), "{}", differences.join("\n----\n"));
}

#[tokio::test]
async fn every_removed_track_leaves_the_others_as_undo_found_them() {
    let mut app = app();
    for _ in 0..3 {
        run_until_idle(&mut app, Message::Arrangement(ArrangementMsg::AddMidiTrack)).await;
    }
    let ids: Vec<TrackId> = app
        .state
        .project_tracks
        .tracks
        .iter()
        .map(|t| t.id)
        .collect();
    run_until_idle(
        &mut app,
        Message::Devices(DevicesMsg::SetTrackInstrument(
            ids[0],
            InstrumentKind::Sampler,
        )),
    )
    .await;
    let before = snapshot(&app);
    run_until_idle(
        &mut app,
        Message::Arrangement(ArrangementMsg::RemoveTrack(ids[0])),
    )
    .await;
    let removed = snapshot(&app);
    run_until_idle(&mut app, Message::Project(ProjectMsg::Undo)).await;
    assert_eq!(snapshot(&app), before);
    run_until_idle(&mut app, Message::Project(ProjectMsg::Redo)).await;
    assert_eq!(snapshot(&app), removed);
}

/// A project with one track whose only Clip points at a file that is not there.
async fn app_with_a_missing_clip(directory: &std::path::Path) -> (App, TrackId) {
    let path = directory.join("missing-clip.json");
    let track = TrackInfo::new("Audio");
    let id = track.id;
    let clip = serde_json::from_value(serde_json::json!({
        "id": foniq_core::id::ClipId::new(),
        "track_id": id,
        "name": "lost",
        "position": 0,
        "source_offset": 0,
        "duration": 1000,
        "source": MediaSourceRef::LocalFile { path: directory.join("lost.wav") },
    }))
    .unwrap();
    let mut project = foniq_project::Project {
        tracks: vec![track],
        ..Default::default()
    };
    project.arrange.clips.push(clip);
    project.save_to_file(&path).unwrap();
    let loaded = load_project_async(path, 44_100).await.unwrap();
    assert_eq!(loaded.unresolved_clips.len(), 1, "{:?}", loaded.warnings);
    let mut reopened = app();
    reopened.rebuild_from_loaded_project(loaded);
    (reopened, id)
}

#[tokio::test]
async fn a_project_still_saves_and_reopens_after_removing_a_track_with_a_missing_clip() {
    let directory = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_a_missing_clip(directory.path()).await;
    run_until_idle(
        &mut app,
        Message::Arrangement(ArrangementMsg::RemoveTrack(id)),
    )
    .await;
    let saved = app.project_for_save();
    assert!(saved.tracks.is_empty());
    let orphans = saved.arrange.clips.len();
    let path = directory.path().join("after.foniq");
    let result = save_project_async(path.clone(), None, saved).await;
    let reopened = match &result {
        Ok(_) => load_project_async(path, 44_100)
            .await
            .map(|loaded| loaded.warnings)
            .map_err(|error| format!("{error:?}")),
        Err(error) => Err(error.clone()),
    };
    assert_eq!(
        orphans, 0,
        "removed track's Clip is still saved: {reopened:?}"
    );
}

#[tokio::test]
async fn undo_gives_a_hybrid_its_imported_wavetable_back() {
    use foniq_engine::commands::EngineCommand;

    let mut app = app();
    let (producer, mut commands) = rtrb::RingBuffer::new(1 << 16);
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        producer,
        foniq_engine::transport_ring::transport_ring().0,
    );
    run_until_idle(&mut app, Message::Arrangement(ArrangementMsg::AddMidiTrack)).await;
    let id = app.state.project_tracks.tracks[0].id;
    run_until_idle(
        &mut app,
        Message::Devices(DevicesMsg::SetTrackInstrument(
            id,
            InstrumentKind::HybridSynth,
        )),
    )
    .await;
    let table = foniq_core::audio_buffer::DecodedAudio {
        channels: vec![(0..2048).map(|i| (i as f32 / 100.0).sin()).collect()],
        sample_rate: 44_100,
    };
    run_until_idle(
        &mut app,
        Message::Wavetables(super::wavetable_library::WavetableMsg::Loaded(
            id,
            "/imported.wav".into(),
            Ok(std::sync::Arc::new(table)),
        )),
    )
    .await;
    // A change of the channel layout, then its undo: the engine is rebuilt.
    run_until_idle(
        &mut app,
        Message::Devices(DevicesMsg::AddEffect(id, EffectType::Gain)),
    )
    .await;
    while commands.pop().is_ok() {}
    run_until_idle(&mut app, Message::Project(ProjectMsg::Undo)).await;

    let (mut rebuilt, mut reloaded) = (false, false);
    while let Ok(command) = commands.pop() {
        match command {
            EngineCommand::RemoveTrack(track) if track == id => rebuilt = true,
            EngineCommand::LoadSamplerSample { track_id, .. } if track_id == id => reloaded = true,
            _ => {}
        }
    }
    assert!(app.state.find_track(id).unwrap().sample_audio.is_some());
    assert!(
        !rebuilt || reloaded,
        "the new Hybrid instance in the engine never gets the imported wavetable"
    );
    assert!(rebuilt, "the probe no longer exercises a rebuild");
}

#[tokio::test]
async fn an_imported_wavetable_is_the_same_after_reopen_at_another_rate() {
    use foniq_core::audio_buffer::DecodedAudio;

    let directory = tempfile::tempdir().unwrap();
    let wav = directory.path().join("cycles.wav");
    // Two 2048-sample cycles in a 48 kHz file, in a 44.1 kHz project.
    let samples = (0..4096)
        .map(|i| {
            let harmonic = if i < 2048 { 1.0 } else { 5.0 };
            (std::f32::consts::TAU * harmonic * (i % 2048) as f32 / 2048.0).sin()
        })
        .collect();
    let file = DecodedAudio {
        channels: vec![samples],
        sample_rate: 48_000,
    };
    foniq_audio_io::file_io::write_wav_file(&wav, &file).unwrap();

    let mut app = app();
    assert_eq!(app.state.transport.sample_rate, 44_100);
    run_until_idle(&mut app, Message::Arrangement(ArrangementMsg::AddMidiTrack)).await;
    let id = app.state.project_tracks.tracks[0].id;
    run_until_idle(
        &mut app,
        Message::Devices(DevicesMsg::SetTrackInstrument(
            id,
            InstrumentKind::HybridSynth,
        )),
    )
    .await;
    run_until_idle(
        &mut app,
        Message::Wavetables(super::wavetable_library::WavetableMsg::ChooseFile(id, wav)),
    )
    .await;
    let played = app
        .state
        .find_track(id)
        .unwrap()
        .sample_audio
        .clone()
        .unwrap();

    let reopened = reopen(&app).await;
    let again = reopened
        .state
        .find_track(id)
        .unwrap()
        .sample_audio
        .clone()
        .unwrap();

    let worst = played.channels[0]
        .iter()
        .zip(&again.channels[0])
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert_eq!(
        played.channels[0].len(),
        again.channels[0].len(),
        "table size"
    );
    assert!(worst < 0.01, "the reopened wavetable differs by {worst}");
}
