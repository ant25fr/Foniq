//! Note insertion tests: constructor and home.

use super::*;

#[test]
fn prepared_note_constructor_preserves_complete_schedules_and_grows_live_and_staging_at_boundaries()
{
    for count in [1, 2, 20, 21, 128, 129, 257] {
        let clips: Vec<_> = (0..count)
            .map(|index| resident_clip(index, ClipId::new()))
            .collect();
        let snapshots: Vec<_> = clips.iter().map(ResidentSchedule::observe).collect();
        let source = PreparedPlaybackSource::new(Vec::new(), clips, Vec::new());
        for (snapshot, clip) in snapshots.iter().zip(&source.note_clips) {
            snapshot.assert_unchanged(clip);
        }
        verify_prepared_note_storage_growth(source, count);
    }
}


#[test]
fn pending_note_storage_keeps_arrange_distinct_through_reachable_launcher_boundaries() {
    use crate::clip_insertion::{ClipInsertionOutcome, PreparedNoteClipInsertion};
    use crate::events::EngineEvent;

    for home in [PendingHome::LauncherReplacement, PendingHome::LauncherStop] {
        let PendingHomeFixture {
            mut engine,
            mut commands,
            mut events,
            track_id,
            calls,
            arrange,
            inactive,
            old_home,
            next_home,
        } = prepare_pending_home(home);
        let mut output = [0.0; 16];
        let inserted_id = ClipId::new();
        let insertion = PreparedNoteClipInsertion::new(
            inserted_id,
            32.0,
            4.0,
            0.0,
            false,
            0.0,
            4.0,
            GrooveGrid::Off,
        );
        let operation = insertion.id();
        commands
            .push(EngineCommand::AddNoteClip {
                track_id,
                insertion,
            })
            .unwrap();
        commands
            .push(EngineCommand::SetTrackGain(track_id, 0.5))
            .unwrap();
        measured_callback(&mut engine, &mut []);
        let mut request = None;
        while let Ok(event) = events.pop() {
            if let EngineEvent::ClipInsertionStorageRequested(value) = event {
                assert_eq!(value.id, operation);
                assert!(request.replace(value).is_none());
            }
        }
        let request =
            request.expect("queued boundary must leave one real pending Arrange insertion");
        let mut displaced = 0;
        for step in 0..4 {
            measured_callback(&mut engine, &mut output);
            let expected = if matches!(home, PendingHome::LauncherStop) && step >= 1 {
                0.0
            } else {
                0.25
            };
            for &[left, right] in output.as_chunks::<2>().0 {
                assert_eq!((left, right), (expected, 0.0), "{home:?} block {step}");
            }
            arrange.assert_unchanged(&engine.tracks()[0].playback_source);
            assert_eq!(engine.tracks()[0].gain, 1.0);
            assert_eq!(
                commands.slots(),
                foniq_core::constants::RING_BUFFER_CAPACITY - 1
            );
            while let Ok(event) = events.pop() {
                match event {
                    EngineEvent::ClipTransitioned {
                        request_id,
                        effective_at_samples,
                        retired,
                        ..
                    } => {
                        assert_eq!(request_id, 2);
                        assert_eq!(effective_at_samples, 16);
                        old_home.assert_unchanged(&retired.unwrap().source);
                        displaced += 1;
                    }
                    EngineEvent::ClipInsertionStorageRequested(_)
                    | EngineEvent::ClipInsertionCompleted(_) => {
                        panic!("pending reply must not duplicate or complete early");
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(displaced, 1, "{home:?}");
        let channel = &engine.tracks()[0];
        inactive.assert_unchanged(&channel.empty_launcher_source);
        next_home.assert_unchanged(&channel.launcher_source);
        let before = calls.observed();
        request.fulfill();
        measured_callback(&mut engine, &mut []);
        let EngineEvent::ClipInsertionCompleted(completed) = events.pop().unwrap() else {
            panic!("Arrange growth must complete first");
        };
        assert_eq!(completed.id(), operation);
        assert_eq!(completed.outcome, ClipInsertionOutcome::Applied);
        assert_eq!(
            (completed.track_id, completed.target),
            (
                track_id,
                crate::clip_insertion::ClipInsertionTarget::Clip(inserted_id)
            )
        );
        assert_eq!(
            crate::retirement::tests::allocations(|| drop(completed)),
            (0, 7)
        );
        assert_eq!(
            commands.slots(),
            foniq_core::constants::RING_BUFFER_CAPACITY
        );
        let channel = &engine.tracks()[0];
        assert_eq!(channel.gain, 0.5);
        assert_eq!(
            std::ptr::from_ref(channel.playback_source.as_ref()),
            arrange.source
        );
        assert_eq!(channel.playback_source.note_clips.len(), 2);
        arrange.clips[0].assert_unchanged(&channel.playback_source.note_clips[0]);
        assert_eq!(channel.playback_source.note_clips[1].id, inserted_id);
        assert!(channel.playback_source.note_clips[1].notes.is_empty());
        assert!(channel.playback_source.note_clips.capacity() >= 2);
        assert!(channel.playback_source.removed_note_clips.capacity() >= 2);
        inactive.assert_unchanged(&channel.empty_launcher_source);
        next_home.assert_unchanged(&channel.launcher_source);
        assert_eq!(
            calls.observed(),
            before,
            "insertion cannot flush or retrigger a performance voice"
        );
        measured_callback(&mut engine, &mut output);
        let expected = if matches!(home, PendingHome::LauncherStop) {
            0.0
        } else {
            0.125
        };
        for &[left, right] in output.as_chunks::<2>().0 {
            assert_eq!((left, right), (expected, 0.0));
        }
        assert_eq!(calls.observed(), before);
    }
}
