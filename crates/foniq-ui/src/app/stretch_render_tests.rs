//! A Clip's new length renders in the background: what Undo and Save do
//! meanwhile.

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::clip_stretch::ClipStretch;
use foniq_core::id::{ClipId, TrackId};

use super::test_support::{app_with_two_break_clips, run_until_idle};
use super::App;
use crate::domains::arrangement::ArrangementMsg;
use crate::domains::project::ProjectMsg;
use crate::message::Message;

fn tone(sample_rate: u32) -> DecodedAudio {
    let frames = sample_rate as usize / 2;
    let samples: Vec<f32> = (0..frames).map(|i| (i as f32 * 0.03).sin() * 0.4).collect();
    DecodedAudio {
        channels: vec![samples.clone(), samples],
        sample_rate,
    }
}

fn first_clip(app: &App, track_id: TrackId) -> (ClipId, u64, ClipStretch) {
    let clip = app
        .state
        .arrange_content(track_id)
        .unwrap()
        .clips
        .iter()
        .min_by_key(|clip| clip.position)
        .unwrap();
    (clip.id, clip.duration, clip.stretch)
}

/// Delivers what `task` gives, and all that follows, as the runtime would.
async fn finish(app: &mut App, task: iced::Task<Message>) {
    use iced_runtime::futures::futures::StreamExt;
    let mut produced = Vec::new();
    if let Some(mut actions) = iced_runtime::task::into_stream(task) {
        while let Some(action) = actions.next().await {
            if let iced_runtime::Action::Output(message) = action {
                produced.push(message);
            }
        }
    }
    for message in produced {
        run_until_idle(app, message).await;
    }
}

#[tokio::test]
async fn undo_during_a_stretch_leaves_the_length_and_the_percentage_together() {
    let folder = tempfile::tempdir().unwrap();
    let rate = super::test_support::app().state.transport.sample_rate;
    let (mut app, track_id) = app_with_two_break_clips(folder.path(), &tone(rate));
    let (clip_id, natural, _) = first_clip(&app, track_id);

    let render = app.update(Message::Arrangement(ArrangementMsg::SetClipStretch {
        track_id,
        clip_id,
        stretch: ClipStretch::new(1.5),
    }));
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    finish(&mut app, render).await;

    let (_, duration, stretch) = first_clip(&app, track_id);
    assert!(stretch.is_neutral());
    assert_eq!(duration, natural);
    assert!(
        !app.state.arrangement.editor.renders_stretch(),
        "nothing waits"
    );
}

#[tokio::test]
async fn a_save_during_a_stretch_is_written_with_the_new_length() {
    let folder = tempfile::tempdir().unwrap();
    let rate = super::test_support::app().state.transport.sample_rate;
    let (mut app, track_id) = app_with_two_break_clips(folder.path(), &tone(rate));
    let path = folder.path().join("song.foniq");
    app.state.project.current_path = Some(path.clone());
    let (clip_id, natural, _) = first_clip(&app, track_id);

    let render = app.update(Message::Arrangement(ArrangementMsg::SetClipStretch {
        track_id,
        clip_id,
        stretch: ClipStretch::new(1.5),
    }));
    let _ = app.update(Message::SaveProject);
    assert!(!path.exists(), "the save waits for the length");
    finish(&mut app, render).await;

    assert!(path.is_file(), "{}", app.state.status_text);
    let loaded = super::load_project_async(path, rate).await.unwrap();
    let clip = loaded
        .project
        .arrange
        .clips
        .iter()
        .find(|clip| clip.id == clip_id)
        .unwrap();
    assert_eq!(clip.stretch.ratio(), 1.5);
    assert_eq!(
        clip.duration,
        ClipStretch::new(1.5).frames(natural as usize) as u64
    );
}
