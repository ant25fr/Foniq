#![allow(clippy::expect_used)]
//! One small project per instrument and per effect, to photograph their cards
//! for the manual (`scripts/manual_shots.py`).
//! Run: cargo run -p foniq-ui --example make_manual_shots -- <folder>

use foniq_core::effect::{EffectInfo, EffectType};
use foniq_core::id::{ClipId, EffectId};
use foniq_core::midi::TrackKind;
use foniq_core::midi::{InstrumentKind, MidiNote, NoteClipInfo};
use foniq_core::track::TrackInfo;
use foniq_project::{Project, ProjectView};

fn save(folder: &std::path::Path, name: &str, track: TrackInfo) {
    let mut project = Project::default();
    project.tracks.push(track);
    project.view = Some(ProjectView::Arrange);
    foniq_project_file::project_format_v1::save_project_v1(
        &folder.join(format!("{name}.foniq")),
        None,
        project,
    )
    .expect("saved");
}

fn main() {
    let folder = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder"));
    for kind in [
        InstrumentKind::SubtractiveSynth,
        InstrumentKind::WavetableSynth,
        InstrumentKind::FmSynth,
        InstrumentKind::HybridSynth,
        InstrumentKind::GranularSynth,
        InstrumentKind::PluckedString,
        InstrumentKind::Mallets,
        InstrumentKind::AnalogDrums,
    ] {
        let name = format!("{kind:?}");
        let mut track = TrackInfo::new(name.clone());
        track.kind = TrackKind::Midi;
        track.instrument = Some(kind);
        save(&folder, &format!("inst-{name}"), track);
    }
    // Notes from soft to loud, to show the velocity colours.
    for (name, kind, pitches) in [
        (
            "notes-piano",
            InstrumentKind::SubtractiveSynth,
            [48u8, 52, 55, 60],
        ),
        ("notes-steps", InstrumentKind::AnalogDrums, [36, 38, 42, 46]),
    ] {
        let mut track = TrackInfo::new("Notes");
        track.kind = TrackKind::Midi;
        track.instrument = Some(kind);
        let id = track.id;
        let notes = (0..16u8)
            .map(|step| MidiNote {
                pitch: pitches[usize::from(step % 4)],
                velocity: 7 + step * 8,
                start_beat: f64::from(step) * 0.25,
                duration_beats: 0.25,
                play: Default::default(),
            })
            .collect();
        let mut project = Project::default();
        project.tracks.push(track);
        project.arrange.note_clips.push(NoteClipInfo {
            id: ClipId::new(),
            track_id: id,
            name: "Velocity".into(),
            position_beats: 0.0,
            duration_beats: 4.0,
            notes,
            controllers: Vec::new(),
            start_marker_beats: None,
            loop_enabled: false,
            loop_start_beats: 0.0,
            loop_end_beats: 4.0,
            groove_grid: Default::default(),
            color_index: None,
            scale: None,
            muted: false,
        });
        project.view = Some(ProjectView::Arrange);
        foniq_project_file::project_format_v1::save_project_v1(
            &folder.join(format!("{name}.foniq")),
            None,
            project,
        )
        .expect("saved");
    }
    for effect_type in [
        EffectType::Gain,
        EffectType::Filter,
        EffectType::Delay,
        EffectType::Reverb,
        EffectType::Drive,
        EffectType::Bitcrush,
        EffectType::Compressor,
        EffectType::AutoPan,
        EffectType::Gate,
        EffectType::Phaser,
        EffectType::Echo,
        EffectType::Saturator,
        EffectType::Limiter,
        EffectType::MultibandDynamics,
        EffectType::Chorus,
        EffectType::Flanger,
        EffectType::StereoWidener,
        EffectType::Imager,
        EffectType::PitchShifter,
        EffectType::RingModulator,
        EffectType::FrequencyShifter,
        EffectType::Tape,
        EffectType::Exciter,
        EffectType::Microshift,
        EffectType::Duck,
        EffectType::Maximizer,
        EffectType::Vocoder,
        EffectType::KeyFinder,
        EffectType::KeyMatch,
        EffectType::Distortion,
        EffectType::Cabinet,
        EffectType::Convolution,
        EffectType::Tremolo,
        EffectType::DeEsser,
        EffectType::TransientShaper,
        EffectType::Vinyl,
        EffectType::Spyglass,
        EffectType::ParametricEq,
    ] {
        let name = format!("{effect_type:?}");
        let device = foniq_dsp::factory::create_effect(effect_type, 48_000.0);
        let mut track = TrackInfo::new(name.clone());
        track.effects.push(EffectInfo {
            id: EffectId::new(),
            effect_type,
            bypass: false,
            params: device
                .param_descriptors()
                .iter()
                .map(|d| d.default)
                .collect(),
            plugin: None,
            sidechains: Vec::new(),
            inactive_sidechains: Vec::new(),
            rack: None,
            grid: None,
        });
        // The channel's own EQ is left out, so that the card stands alone.
        let id = track.id;
        let mut project = Project::default();
        project.removed_channel_eqs.push(id);
        project.tracks.push(track);
        project.view = Some(ProjectView::Arrange);
        foniq_project_file::project_format_v1::save_project_v1(
            &folder.join(format!("fx-{name}.foniq")),
            None,
            project,
        )
        .expect("saved");
    }
}
