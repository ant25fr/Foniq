//! The tempo changing while Clips play.

use super::*;
use crate::playback_source::{PreparedClipPlayback, PreparedPlaybackSource};
use foniq_core::{id::ClipId, perform::MusicalBoundary};

/// A looping Clip one beat long at 60 BPM and 100 samples a second.
fn clip(track_id: TrackId, request_id: u64) -> Box<PreparedClipPlayback> {
    Box::new(PreparedClipPlayback {
        track_id,
        clip_id: Some(ClipId::new()),
        request_id,
        length_samples: 100,
        looping: true,
        launch_mode: Default::default(),
        start_position: 0,
        source: Box::new(PreparedPlaybackSource::default()),
    })
}

struct Playing {
    engine: AudioEngine,
    commands: Producer<EngineCommand>,
    events: rtrb::Consumer<EngineEvent>,
    track: TrackId,
}

impl Playing {
    /// One Clip playing at 60 BPM.
    fn new() -> Self {
        let (engine, mut commands, events) = AudioEngine::new();
        let track = TrackId::new();
        commands.push(EngineCommand::SetSampleRate(100)).unwrap();
        commands.push(EngineCommand::SetBpm(60.0)).unwrap();
        commands.push(EngineCommand::add_track(track)).unwrap();
        commands
            .push(EngineCommand::QueueClips {
                clips: vec![clip(track, 1)],
                quantization: MusicalBoundary::Immediate,
            })
            .unwrap();
        let mut playing = Self {
            engine,
            commands,
            events,
            track,
        };
        playing.block();
        playing
    }

    /// Renders ten frames, and returns where Clips took over.
    fn block(&mut self) -> Vec<u64> {
        let mut output = [0.0; 20];
        self.engine.process(&mut output, 2);
        let mut taken = Vec::new();
        while let Ok(event) = self.events.pop() {
            if let EngineEvent::ClipTransitioned {
                effective_at_samples,
                ..
            } = event
            {
                taken.push(effective_at_samples);
            }
        }
        taken
    }

    fn active(&self) -> (u64, u64) {
        let active = self
            .engine
            .tracks
            .iter()
            .find(|track| track.id == self.track)
            .and_then(|track| track.active_clip)
            .expect("a playing Clip");
        (active.position, active.length)
    }
}

#[test]
fn a_playing_clip_keeps_its_musical_position_when_the_tempo_changes() {
    let mut playing = Playing::new();
    for _ in 0..4 {
        playing.block();
    }
    assert_eq!(
        (playing.engine.performance_position, playing.active()),
        (50, (50, 100))
    );

    playing.commands.push(EngineCommand::SetBpm(120.0)).unwrap();
    playing.block();

    // Half a beat in stays half a beat in: 25 samples of 50, then ten more.
    assert_eq!(playing.engine.transport.bpm(), 120.0);
    assert_eq!(
        (playing.engine.performance_position, playing.active()),
        (35, (35, 50))
    );
}

#[test]
fn a_scene_takes_its_tempo_where_its_clips_start() {
    let mut playing = Playing::new();
    playing
        .commands
        .push(EngineCommand::QueueScene {
            clips: vec![clip(playing.track, 2)],
            quantization: MusicalBoundary::OneBar,
            tempo: Some(120.0),
            signature: None,
        })
        .unwrap();

    // The bar ends at 400 at 60 BPM: until its block the tempo holds.
    for _ in 0..30 {
        assert!(playing.block().is_empty());
        assert_eq!(playing.engine.transport.bpm(), 60.0);
    }
    let mut taken = Vec::new();
    for _ in 0..12 {
        taken.extend(playing.block());
    }

    // The same bar line, counted at 120 BPM.
    assert_eq!(playing.engine.transport.bpm(), 120.0);
    assert_eq!(taken, [200]);
    assert_eq!(playing.active().1, 50);
}

#[test]
fn a_scene_without_a_tempo_drops_the_one_still_waiting() {
    let mut playing = Playing::new();
    for (request, tempo) in [(2, Some(120.0)), (3, None)] {
        playing
            .commands
            .push(EngineCommand::QueueScene {
                clips: vec![clip(playing.track, request)],
                quantization: MusicalBoundary::OneBar,
                tempo,
                signature: None,
            })
            .unwrap();
        playing.block();
    }

    for _ in 0..50 {
        playing.block();
    }

    assert_eq!(playing.engine.transport.bpm(), 60.0);
}

#[test]
fn a_clip_take_keeps_the_tempo_it_started_at() {
    let mut playing = Playing::new();
    playing
        .commands
        .push(EngineCommand::ArmClipRecord {
            free_length: false,
            prepared: clip(playing.track, 2),
            count_in_bars: 1,
        })
        .unwrap();
    playing.block();

    playing.commands.push(EngineCommand::SetBpm(120.0)).unwrap();
    playing.block();

    assert_eq!(playing.engine.transport.bpm(), 60.0);
}

#[test]
fn a_scene_signature_counts_bars_from_its_boundary() {
    use foniq_core::meter::TimeSignature;
    let waltz = TimeSignature::new(3, 4).unwrap();
    let mut playing = Playing::new();
    playing
        .commands
        .push(EngineCommand::QueueScene {
            clips: vec![clip(playing.track, 2)],
            quantization: MusicalBoundary::OneBar,
            tempo: None,
            signature: Some(waltz),
        })
        .unwrap();
    for _ in 0..42 {
        playing.block();
    }
    let meter = playing.engine.perform_meter;
    assert_eq!((meter.signature, meter.anchor, meter.bar), (waltz, 400, 1));

    // The next bar is three beats on from there.
    playing
        .commands
        .push(EngineCommand::QueueClips {
            clips: vec![clip(playing.track, 3)],
            quantization: MusicalBoundary::OneBar,
        })
        .unwrap();
    let mut taken = Vec::new();
    for _ in 0..40 {
        taken.extend(playing.block());
    }
    assert_eq!(taken, [700]);

    playing
        .commands
        .push(EngineCommand::ResetPerformMeter)
        .unwrap();
    playing.block();
    assert_eq!(playing.engine.perform_meter, Default::default());
}

/// Notes are found from where the last block ended: a change of tempo must
/// not leave a stretch of the Clip between the two blocks unread.
#[test]
fn no_stretch_of_a_clip_is_skipped_when_the_tempo_changes() {
    for (old, new) in [(60.0, 120.0), (120.0, 60.0), (174.0, 20.0), (97.0, 131.0)] {
        for played in [1_u64, 7, 99, 100, 4_803, 1_000_003] {
            let ratio: f64 = old / new;
            let moved = super::clip_tempo::moved_playhead(played, ratio);
            // The last beat read, then the next one to be read.
            let read = (played - 1) as f64;
            let resumes = (moved as f64 - 1.0).max(0.0);
            assert!(
                resumes <= read * ratio + 1e-6,
                "{old} to {new} at {played}: {resumes} after {}",
                read * ratio
            );
            assert!(moved as f64 + 1.0 >= (played - 1) as f64 * ratio);
        }
    }
}

/// The playhead the interface draws, block after block: the Perform position
/// heard, less where the Clip it plays was heard to start.
#[test]
fn a_clip_playhead_heard_late_follows_a_tempo_and_its_return() {
    use crate::test_support::DelayProbe;
    use foniq_core::id::EffectId;
    use foniq_core::routing::*;

    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track = TrackId::new();
    let effect = EffectId::new();
    commands.push(EngineCommand::SetSampleRate(100)).unwrap();
    commands.push(EngineCommand::SetBpm(60.0)).unwrap();
    commands.push(EngineCommand::add_track(track)).unwrap();
    commands
        .push(EngineCommand::InsertEffect {
            track_id: track,
            effect_id: effect,
            effect: Box::new(DelayProbe::new(30)),
            position: None,
        })
        .unwrap();
    let channel = |id, effects: Vec<EffectId>, is_bus| RoutingChannel {
        id,
        is_bus,
        sends: vec![],
        effects: effects
            .into_iter()
            .map(|id| RoutingEffect {
                inactive_inputs: vec![],
                id,
                inputs: vec![],
                assignments: vec![],
            })
            .collect(),
        output: None,
        midi_from: None,
    };
    let model = [
        channel(track, vec![effect], false),
        channel(TrackId::MASTER, vec![], true),
    ];
    let reports = [(
        RoutingNode {
            channel: track,
            stage: NodeStage::Effect(effect),
        },
        30,
    )];
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare_compensated(&model, 10, &reports, &[], 1)
                .unwrap(),
        ))
        .unwrap();
    commands
        .push(EngineCommand::QueueClips {
            clips: vec![clip(track, 1)],
            quantization: MusicalBoundary::Immediate,
        })
        .unwrap();

    let mut start = None;
    let mut drawn = Vec::new();
    for block in 0..60 {
        match block {
            15 => commands.push(EngineCommand::SetBpm(30.0)).unwrap(),
            30 => commands.push(EngineCommand::SetBpm(60.0)).unwrap(),
            _ => {}
        }
        engine.process(&mut [0.0; 20], 2);
        let mut heard = None;
        while let Ok(event) = events.pop() {
            match event {
                EngineEvent::ClipTransitioned {
                    effective_at_samples,
                    ..
                } => start = Some(effective_at_samples),
                EngineEvent::ClipStateResynced(state) => {
                    if let Some(playing) = state.playing {
                        start = Some(state.effective_at_samples.saturating_sub(playing.position));
                    }
                }
                EngineEvent::PerformancePosition(position) => heard = Some(position),
                _ => {}
            }
        }
        let length = if (15..30).contains(&block) { 200 } else { 100 };
        if let (Some(start), Some(heard)) = (start, heard) {
            drawn.push(heard.saturating_sub(start) % length);
        }
    }

    // Once what was rendered before the tempo came back is heard, the
    // playhead moves ten samples a block; it stood still for as long as the
    // positions still to be heard kept the old tempo.
    let last = &drawn[drawn.len() - 24..];
    assert!(
        last.windows(2)
            .all(|pair| (pair[1] + 100 - pair[0]) % 100 == 10),
        "{drawn:?}"
    );
}
