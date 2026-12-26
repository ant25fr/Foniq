//! Project file tests: saving, loading and the shape of what is written.

use super::*;
use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::{MidiNote, NoteClipInfo};
use foniq_core::track::{InstrumentStateInfo, MediaSourceRef};
use std::error::Error;
use std::path::PathBuf;

fn audio_clip_at(position: u64) -> ClipInfo {
    ClipInfo {
        gain_envelope: Default::default(),
        muted: false,
        stretch: Default::default(),
        take_lane: None,
        color_index: None,
        id: ClipId::new(),
        track_id: TrackId::new(),
        name: "percs.wav".into(),
        position,
        source_offset: 0,
        start_marker: None,
        duration: 44_100,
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
    }
}

#[test]
fn every_timeline_s_audio_clips_convert_to_another_sample_rate() {
    let timeline_at = |position| TimelineInfo {
        take_lanes: Vec::new(),
        clips: vec![audio_clip_at(position)],
        ..TimelineInfo::default()
    };
    let mut project = Project {
        sample_rate: 44_100,
        arrange: timeline_at(88_200),
        sections: vec![SectionInfo {
            id: SectionId::new(),
            slot: 0,
            name: "Drop".into(),
            length_beats: 16.0,
            launch_quantization: SectionLaunchQuantization::default(),
            looping: true,
            timeline: timeline_at(44_100),
        }],
        launcher_clips: vec![LauncherClipInfo {
            id: ClipId::new(),
            track_id: TrackId::new(),
            row: 0,
            timeline: timeline_at(22_050),
            launch: Default::default(),
        }],
        ..Project::default()
    };

    project.convert_sample_rate(48_000);

    assert_eq!(project.sample_rate, 48_000);
    let positions: Vec<_> = project
        .timelines()
        .map(|(_, timeline)| timeline.clips[0].position)
        .collect();
    assert_eq!(positions, [96_000, 48_000, 24_000]);
}

#[test]
fn a_project_holds_audio_through_a_clip_or_a_sampled_device() {
    let mut project = Project::default();
    assert!(!project.holds_audio());

    let mut sampler = TrackInfo::new("Keys");
    sampler.native_instrument = Some(InstrumentStateInfo::Sampler {
        zones: Vec::new(),
        params: Vec::new(),
        source: Some(MediaSourceRef::LocalFile {
            path: PathBuf::from("keys.wav"),
        }),
        cuts: None,
    });
    project.tracks.push(sampler);
    assert!(project.holds_audio());

    let mut clip_only = Project::default();
    clip_only.arrange.clips.push(audio_clip_at(0));
    assert!(clip_only.holds_audio());
}

#[test]
fn missing_source_identity_is_reserved_after_reopen() {
    use foniq_core::{
        effect::{EffectInfo, EffectType},
        id::{EffectId, TrackId},
        routing::{ExternalInputId, SidechainAssignment, SourceTap},
    };
    let mut project = Project::default();
    let mut receiver = TrackInfo::new("Bass");
    let deleted_source = serde_json::from_str::<TrackId>("999999").unwrap();
    receiver.effects.push(EffectInfo {
        grid: None,
        rack: None,
        id: EffectId::new(),
        effect_type: EffectType::Compressor,
        bypass: false,
        params: vec![],
        plugin: None,
        inactive_sidechains: Default::default(),
        sidechains: vec![SidechainAssignment {
            input_id: ExternalInputId(0),
            input_name: "Sidechain".into(),
            source: deleted_source,
            source_name: "Deleted kick".into(),
            tap: SourceTap::AfterEffects,
        }],
    });
    project.tracks.push(receiver);
    let reopened: Project =
        serde_json::from_str(&serde_json::to_string(&project).unwrap()).unwrap();
    assert!(reopened.max_persisted_id() >= deleted_source.raw());
    assert_eq!(
        reopened.tracks[0].effects[0].sidechains[0].source,
        deleted_source
    );
}

#[test]
fn legacy_clip_save_is_rejected_without_overwriting_the_file() {
    let path = std::env::temp_dir().join(format!("foniq-clip-legacy-{}.json", ClipId::new().raw()));
    std::fs::write(&path, "existing project").unwrap();
    let project = Project {
        reduced_latency_monitoring: false,
        midi_mappings: Vec::new(),
        cue_markers: Default::default(),
        key: None,
        perform_layout: PerformLayout::Clips,
        view: None,
        ..Default::default()
    };
    let result = project.save_to_file(&path);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "existing project");
    std::fs::remove_file(path).unwrap();
    assert!(result.is_err());
}

#[test]
fn mpc2000xl_profile_and_swing_roundtrip_and_old_documents_default() {
    let mut project = Project {
        reduced_latency_monitoring: false,
        midi_mappings: Vec::new(),
        cue_markers: Default::default(),
        key: None,
        groove_profile: GrooveProfile::Mpc2000XlV1,
        swing: SwingAmount::new(0.56),
        ..Project::default()
    };
    let mut track = TrackInfo::new("Hats");
    track.swing_offset = Some(foniq_core::perform::SwingOffset::new(-0.04));
    project.tracks.push(track);

    let json = serde_json::to_value(&project).unwrap();
    assert_eq!(json["groove_profile"], "mpc_2000xl_v1");
    let loaded: Project = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(loaded.groove_profile, GrooveProfile::Mpc2000XlV1);
    assert_eq!(loaded.swing, SwingAmount::new(0.56));
    assert_eq!(
        loaded.tracks[0].swing_offset,
        Some(foniq_core::perform::SwingOffset::new(-0.04))
    );

    let mut legacy = json;
    legacy.as_object_mut().unwrap().remove("groove_profile");
    legacy.as_object_mut().unwrap().remove("swing");
    legacy["tracks"][0]
        .as_object_mut()
        .unwrap()
        .remove("swing_offset");
    let loaded: Project = serde_json::from_value(legacy).unwrap();
    assert_eq!(loaded.groove_profile, GrooveProfile::Mpc2000XlV1);
    assert_eq!(loaded.swing, SwingAmount::STRAIGHT);
    assert_eq!(loaded.tracks[0].swing_offset, None);
}

#[test]
fn the_track_delay_roundtrips_and_old_documents_have_none() {
    let mut project = Project::default();
    let mut late = TrackInfo::new("Late");
    late.track_delay_ms = 37.5;
    project.tracks.push(late);
    project.tracks.push(TrackInfo::new("On time"));

    let json = serde_json::to_value(&project).unwrap();
    assert_eq!(json["tracks"][0]["track_delay_ms"], 37.5);
    assert!(
        json["tracks"][1].get("track_delay_ms").is_none(),
        "a track without delay writes nothing, so old readers see the same file"
    );
    let loaded: Project = serde_json::from_value(json).unwrap();
    assert_eq!(loaded.tracks[0].track_delay_ms, 37.5);
    assert_eq!(loaded.tracks[1].track_delay_ms, 0.0);
}

#[test]
fn plugin_devices_roundtrip() {
    use foniq_core::effect::{EffectInfo, EffectType, PluginDeviceInfo};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plugins.json");

    let dev = PluginDeviceInfo {
        format: "vst3".to_string(),
        uid: "ABCD1234-0000-0000-0000-000000000000".to_string(),
        path: PathBuf::from("/plugins/ZL Equalizer 2.vst3"),
        name: "ZL Equalizer 2".to_string(),
        state_b64: Some("dmliZXogc3RhdGU=".to_string()),
    };
    let mut track = TrackInfo::new("FX");
    track.effects.push(EffectInfo {
        grid: None,
        rack: None,
        inactive_sidechains: Default::default(),
        sidechains: Default::default(),
        id: foniq_core::id::EffectId::new(),
        effect_type: EffectType::Gain,
        bypass: false,
        params: Vec::new(),
        plugin: Some(dev.clone()),
    });
    track.plugin_instrument = Some(PluginDeviceInfo {
        format: "clap".to_string(),
        uid: "com.surge-synth-team.surge-xt".to_string(),
        path: PathBuf::from("/plugins/Surge XT.clap"),
        name: "Surge XT".to_string(),
        state_b64: None,
    });

    let mut project = Project::default();
    project.tracks.push(track);
    project.save_to_file(&path).unwrap();
    let loaded = Project::load_from_file(&path).unwrap();

    assert_eq!(loaded.tracks[0].effects[0].plugin.as_ref(), Some(&dev));
    assert_eq!(
        loaded.tracks[0]
            .plugin_instrument
            .as_ref()
            .map(|d| d.name.as_str()),
        Some("Surge XT")
    );
}

#[test]
fn pre_plugin_schema_still_loads() {
    // A track serialized before the plugin fields existed must
    // deserialize with them defaulted.
    let json = r#"{
        "id": 7, "name": "Old", "gain": 1.0, "pan": 0.0,
        "mute": false, "solo": false,
        "effects": [{ "id": 9, "effect_type": "Delay",
                      "bypass": false, "params": [1.0] }]
    }"#;
    let track: TrackInfo = serde_json::from_str(json).unwrap();
    assert!(track.effects[0].plugin.is_none());
    assert!(track.plugin_instrument.is_none());
}

#[test]
fn buses_and_sends_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("buses.foniq");

    let bus = TrackInfo::new("A Return");
    let mut track = TrackInfo::new("Drums");
    track.sends.push((bus.id, 0.65));

    let mut project = Project::default();
    let bus_id = bus.id;
    project.tracks.push(track);
    project.buses.push(bus);
    project.save_to_file(&path).unwrap();

    let loaded = Project::load_from_file(&path).unwrap();
    assert_eq!(loaded.buses.len(), 1);
    assert_eq!(loaded.buses[0].name, "A Return");
    assert_eq!(loaded.tracks[0].sends, vec![(bus_id, 0.65)]);
}

#[test]
fn pre_bus_schema_still_loads() {
    // Files saved before buses existed must load with empty
    // buses and sends.
    let json = r#"{
        "name": "Old", "bpm": 120.0, "sample_rate": 44100,
        "tracks": [{ "id": 1, "name": "T", "gain": 1.0,
                     "pan": 0.5, "mute": false, "solo": false }],
        "clips": []
    }"#;
    let project: Project = serde_json::from_str(json).unwrap();
    assert!(project.buses.is_empty());
    assert!(project.sections.is_empty());
    assert!(project.arrange.clips.is_empty());
    assert!(project.tracks[0].sends.is_empty());
}

#[test]
fn project_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.json");
    let crossfade_peer = ClipId::new();

    let project = Project {
        removed_channel_eqs: Default::default(),
        armed_midi_track: None,
        pitch_view: Vec::new(),
        demonstration: false,
        time_signatures: Default::default(),
        reduced_latency_monitoring: false,
        midi_mappings: Vec::new(),
        folded_devices: Vec::new(),
        cue_markers: Default::default(),
        key: None,
        master: None,
        buses: Vec::new(),
        name: "Test Project".into(),
        bpm: 140.0,
        groove_profile: GrooveProfile::default(),
        swing: SwingAmount::default(),
        sample_rate: 48_000,
        tracks: vec![TrackInfo::new("Synth"), TrackInfo::new("Bass")],
        arrange: TimelineInfo {
            take_lanes: Vec::new(),
            clips: vec![ClipInfo {
                gain_envelope: Default::default(),
                muted: false,
                stretch: Default::default(),
                take_lane: None,
                color_index: None,
                id: ClipId::new(),
                track_id: TrackId::new(),
                name: "loop.wav".into(),
                position: 0,
                source_offset: 0,
                start_marker: None,
                duration: 44100,
                source: Some(MediaSourceRef::LocalFile {
                    path: PathBuf::from("audio/loop.wav"),
                }),
                file_path: Some(PathBuf::from("audio/loop.wav")),
                loop_enabled: false,
                loop_start: 0,
                loop_end: 0,
                gain_db: Default::default(),
                fades: foniq_core::track::ClipFades::default().linked_fade_out(
                    4_410,
                    crossfade_peer,
                    44_100,
                ),
                playback_direction: Default::default(),
                transient_markers: Default::default(),
                warp_markers: Default::default(),
                transpose: Default::default(),
                original_bpm: None,
                warped: false,
                warped_to_bpm: None,
            }],
            ..TimelineInfo::default()
        },
        sections: Vec::new(),
        perform_layout: Default::default(),
        view: None,
        launcher_clips: Vec::new(),
        launcher_tracks: Vec::new(),
        launcher_scenes: Vec::new(),
        track_heights: Vec::new(),
    };

    project.save_to_file(&path).unwrap();
    let loaded = Project::load_from_file(&path).unwrap();

    assert_eq!(loaded.name, "Test Project");
    assert!((loaded.bpm - 140.0).abs() < f64::EPSILON);
    assert_eq!(loaded.sample_rate, 48_000);
    assert_eq!(loaded.tracks.len(), 2);
    assert_eq!(loaded.tracks[0].name, "Synth");
    assert_eq!(loaded.arrange.clips.len(), 1);
    assert_eq!(loaded.arrange.clips[0].name, "loop.wav");
    assert_eq!(
        loaded.arrange.clips[0].fades.crossfade_out_to(),
        Some(crossfade_peer)
    );
}

#[test]
fn empty_project_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.json");

    let project = Project::default();
    project.save_to_file(&path).unwrap();
    let loaded = Project::load_from_file(&path).unwrap();

    assert_eq!(loaded.name, "Untitled");
    assert!(loaded.tracks.is_empty());
    assert!(loaded.arrange.clips.is_empty());
}

#[test]
fn the_pitch_view_switches_roundtrip_and_older_projects_have_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pitch.json");
    let pair = (TrackId::new(), foniq_core::id::ClipId::new());

    let project = Project {
        pitch_view: vec![pair],
        ..Default::default()
    };
    project.save_to_file(&path).unwrap();
    assert_eq!(
        Project::load_from_file(&path).unwrap().pitch_view,
        vec![pair]
    );

    // With none switched on, the document does not carry the field.
    let none = dir.path().join("none.json");
    Project::default().save_to_file(&none).unwrap();
    assert!(!std::fs::read_to_string(&none)
        .unwrap()
        .contains("pitch_view"));
    assert!(Project::load_from_file(&none)
        .unwrap()
        .pitch_view
        .is_empty());
}

#[test]
fn existing_project_document_roundtrips_semantically_unchanged() {
    let track = TrackInfo::new("Legacy Track");
    let project = Project {
        removed_channel_eqs: Default::default(),
        armed_midi_track: None,
        pitch_view: Vec::new(),
        demonstration: false,
        time_signatures: Default::default(),
        reduced_latency_monitoring: false,
        midi_mappings: Vec::new(),
        folded_devices: Vec::new(),
        cue_markers: Default::default(),
        key: None,
        name: "Legacy Layout".into(),
        bpm: 123.0,
        groove_profile: GrooveProfile::default(),
        swing: SwingAmount::default(),
        sample_rate: 44_100,
        tracks: vec![track.clone()],
        arrange: TimelineInfo {
            take_lanes: Vec::new(),
            clips: vec![ClipInfo {
                gain_envelope: Default::default(),
                muted: false,
                stretch: Default::default(),
                take_lane: None,
                color_index: None,
                id: ClipId::new(),
                track_id: track.id,
                name: "legacy.wav".into(),
                position: 128,
                source_offset: 32,
                start_marker: None,
                duration: 2_048,
                source: Some(MediaSourceRef::LocalFile {
                    path: PathBuf::from("audio/legacy.wav"),
                }),
                file_path: Some(PathBuf::from("audio/legacy.wav")),
                loop_enabled: true,
                loop_start: 32,
                loop_end: 2_080,
                gain_db: Default::default(),
                fades: Default::default(),
                playback_direction: Default::default(),
                transient_markers: Default::default(),
                warp_markers: Default::default(),
                transpose: Default::default(),
                original_bpm: Some(123.0),
                warped: false,
                warped_to_bpm: None,
            }],
            ..TimelineInfo::default()
        },
        master: None,
        buses: Vec::new(),
        sections: Vec::new(),
        perform_layout: Default::default(),
        view: None,
        launcher_clips: Vec::new(),
        launcher_tracks: Vec::new(),
        launcher_scenes: Vec::new(),
        track_heights: Vec::new(),
    };
    let legacy_bytes = serde_json::to_vec_pretty(&project).unwrap();

    let loaded: Project = serde_json::from_slice(&legacy_bytes).unwrap();
    let rewritten = serde_json::to_vec_pretty(&loaded).unwrap();

    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&legacy_bytes).unwrap(),
        serde_json::from_slice::<serde_json::Value>(&rewritten).unwrap()
    );
}

#[test]
fn load_bad_path() {
    let result = Project::load_from_file(Path::new("/nonexistent/path.json"));
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(matches!(err, ProjectError::Io(_)));
    assert!(err.to_string().contains("I/O error"));
}

#[test]
fn load_corrupt_json() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.json");
    std::fs::write(&path, "not valid json {{{").unwrap();

    let result = Project::load_from_file(&path);
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err(), ProjectError::Json(_)));
}

#[test]
fn error_implements_display_and_error() {
    let io_err = ProjectError::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "test"));
    assert!(io_err.to_string().contains("I/O error"));
    assert!(io_err.source().is_some());

    let json_str = "not json";
    let json_err: Result<Project, _> = serde_json::from_str(json_str);
    let project_err = ProjectError::Json(json_err.unwrap_err());
    assert!(project_err.to_string().contains("JSON error"));
}

#[test]
fn backward_compat_no_note_clips() {
    // Simulate a project saved before note_clips existed
    let json = r#"{
        "name": "Old Project",
        "bpm": 120.0,
        "sample_rate": 44100,
        "tracks": [],
        "clips": []
    }"#;
    let project: Project = serde_json::from_str(json).unwrap();
    assert_eq!(project.name, "Old Project");
    assert!(project.arrange.note_clips.is_empty());
}

#[test]
fn note_clips_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.json");

    let tid = TrackId::new();
    let project = Project {
        removed_channel_eqs: Default::default(),
        armed_midi_track: None,
        pitch_view: Vec::new(),
        demonstration: false,
        time_signatures: Default::default(),
        reduced_latency_monitoring: false,
        midi_mappings: Vec::new(),
        folded_devices: Vec::new(),
        cue_markers: Default::default(),
        key: None,
        master: None,
        buses: Vec::new(),
        name: "Note Test".into(),
        bpm: 128.0,
        groove_profile: GrooveProfile::default(),
        swing: SwingAmount::default(),
        sample_rate: 44_100,
        tracks: vec![],
        arrange: TimelineInfo {
            note_clips: vec![NoteClipInfo {
                controllers: Default::default(),
                muted: false,
                id: ClipId::new(),
                track_id: tid,
                name: "Pattern 1".into(),
                position_beats: 0.0,
                duration_beats: 4.0,
                start_marker_beats: None,
                loop_enabled: false,
                loop_start_beats: 0.0,
                loop_end_beats: 0.0,
                groove_grid: foniq_core::perform::GrooveGrid::Sixteenth,
                scale: None,
                color_index: None,
                notes: vec![
                    MidiNote {
                        pitch: 60,
                        velocity: 100,
                        start_beat: 0.0,
                        duration_beats: 1.0,
                        play: Default::default(),
                    },
                    MidiNote {
                        pitch: 64,
                        velocity: 80,
                        start_beat: 1.0,
                        duration_beats: 0.5,
                        play: Default::default(),
                    },
                ],
            }],
            ..TimelineInfo::default()
        },
        sections: Vec::new(),
        perform_layout: Default::default(),
        view: None,
        launcher_clips: Vec::new(),
        launcher_tracks: Vec::new(),
        launcher_scenes: Vec::new(),
        track_heights: Vec::new(),
    };

    project.save_to_file(&path).unwrap();
    let loaded = Project::load_from_file(&path).unwrap();

    assert_eq!(loaded.arrange.note_clips.len(), 1);
    assert_eq!(loaded.arrange.note_clips[0].name, "Pattern 1");
    assert_eq!(loaded.arrange.note_clips[0].notes.len(), 2);
    assert_eq!(loaded.arrange.note_clips[0].notes[0].pitch, 60);
    assert_eq!(loaded.arrange.note_clips[0].notes[1].pitch, 64);
    assert_eq!(
        loaded.arrange.note_clips[0].groove_grid,
        foniq_core::perform::GrooveGrid::Sixteenth
    );
}

#[test]
fn track_effects_roundtrip() {
    use foniq_core::effect::{EffectInfo, EffectType};
    use foniq_core::id::EffectId;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fx.json");

    let mut track = TrackInfo::new("FX Track");
    track.effects.push(EffectInfo {
        grid: None,
        rack: None,
        inactive_sidechains: Default::default(),
        sidechains: Default::default(),
        id: EffectId::new(),
        effect_type: EffectType::Delay,
        bypass: false,
        params: vec![500.0, 0.5, 0.3],
        plugin: None,
    });
    track.native_instrument = Some(InstrumentStateInfo::SubtractiveSynth {
        params: vec![0.05, 0.2, 0.8, 0.4],
    });

    let project = Project {
        removed_channel_eqs: Default::default(),
        armed_midi_track: None,
        pitch_view: Vec::new(),
        demonstration: false,
        time_signatures: Default::default(),
        reduced_latency_monitoring: false,
        midi_mappings: Vec::new(),
        folded_devices: Vec::new(),
        cue_markers: Default::default(),
        key: None,
        master: None,
        buses: Vec::new(),
        name: "FX Test".into(),
        bpm: 120.0,
        groove_profile: GrooveProfile::default(),
        swing: SwingAmount::default(),
        sample_rate: 44_100,
        tracks: vec![track],
        arrange: TimelineInfo::default(),
        sections: Vec::new(),
        perform_layout: Default::default(),
        view: None,
        launcher_clips: Vec::new(),
        launcher_tracks: Vec::new(),
        launcher_scenes: Vec::new(),
        track_heights: Vec::new(),
    };

    project.save_to_file(&path).unwrap();
    let loaded = Project::load_from_file(&path).unwrap();

    assert_eq!(loaded.tracks.len(), 1);
    assert_eq!(loaded.tracks[0].effects.len(), 1);
    assert_eq!(loaded.tracks[0].effects[0].effect_type, EffectType::Delay);
    assert_eq!(loaded.tracks[0].effects[0].params.len(), 3);
    assert!(matches!(
        loaded.tracks[0].native_instrument,
        Some(InstrumentStateInfo::SubtractiveSynth { .. })
    ));
}
