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

#[test]
fn a_clip_take_starts_and_stops_on_the_bars_of_the_scene_signature() {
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
    // The waltz starts at 400; arm a take at 450.
    for _ in 0..45 {
        playing.block();
    }
    assert_eq!(playing.engine.perform_meter.anchor, 400);
    playing
        .commands
        .push(EngineCommand::ArmClipRecord {
            free_length: false,
            prepared: clip(playing.track, 3),
            count_in_bars: 1,
        })
        .unwrap();
    playing.block();
    let start = playing.engine.next_clip_record_boundary();
    assert_eq!(
        start,
        Some(700),
        "the next 3/4 bar, not the next 4/4 one (800)"
    );
    // In the bar after the start, a stop waits for that bar's end.
    while playing.engine.performance_position < 720 {
        playing.block();
    }
    assert_eq!(playing.engine.next_perform_bar(720), 1_000);
    assert_eq!(playing.engine.perform_bar_samples(), 300);
}

#[test]
fn a_count_in_in_seven_eight_accents_each_bar_of_seven_eighths() {
    use foniq_core::meter::TimeSignature;
    let (mut engine, _, _) = AudioEngine::new();
    engine.sample_rate = 1_000;
    engine.transport.set_bpm(60.0);
    engine.perform_meter.signature = TimeSignature::new(7, 8).unwrap();
    // A bar of 7/8 at 60 BPM is 3.5 quarter beats: 3,500 samples.
    assert_eq!(engine.perform_bar_samples(), 3_500);
    let timing = super::clip_record::CountInClickTiming {
        start: 0,
        boundary: 7_000,
        beat_samples: engine.beats_to_samples(TimeSignature::new(7, 8).unwrap().beat_length()),
        beats_per_bar: 7,
    };
    assert_eq!(timing.beat_samples, 500);
    let mut output = vec![0.0f32; 7_000];
    engine.mix_record_count_in_click(&mut output, 7_000, 1, 0, timing);
    let peak = |beat: usize| {
        output[beat * 500..beat * 500 + 30]
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
    };
    // Beats 0 and 7 open a bar; the others do not.
    assert!(peak(0) > 0.3 && peak(7) > 0.3);
    assert!((1..7).chain(8..14).all(|beat| peak(beat) < 0.25));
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

/// An audio Clip of a ramp, one value per frame, `frames` long.
fn ramp_clip(frames: usize, follows_tempo: bool) -> crate::playback_source::EngineClip {
    crate::playback_source::EngineClip {
        gain_envelope: Default::default(),
        muted: false,
        tempo_rate: 1.0,
        follows_tempo,
        audition: false,
        id: ClipId::new(),
        audio: std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![(0..frames).map(|frame| frame as f32).collect()],
            sample_rate: 100,
        }),
        position: 0,
        source_offset: 0,
        start_marker: 0,
        duration: frames as u64,
        loop_enabled: false,
        loop_start: 0,
        loop_end: frames as u64,
        linear_gain: 1.0,
        fades: Default::default(),
        playback_direction: Default::default(),
        warp_markers: Default::default(),
    }
}

#[test]
fn a_stretch_for_another_tempo_reads_faster_and_ends_on_its_beat() {
    let mut clip = ramp_clip(200, false);
    clip.tempo_rate = 2.0;
    assert_eq!(clip.end_position(), 100);
    let source = PreparedPlaybackSource::new(vec![clip], vec![], vec![]);
    let mut output = vec![0.0; 120];
    source.render_audio(&mut output, 0, 120, 1, None);
    // Read twice as fast, the source is low-passed on the way: a ramp comes
    // out as itself to within rounding.
    for (sample, expected) in output[..4].iter().zip([0.0, 2.0, 4.0, 6.0]) {
        assert!((sample - expected).abs() < 1e-3, "{:?}", &output[..4]);
    }
    // The filter reaches past the last source frame, where there is silence:
    // the very end rings a little.
    assert!((output[99] - 198.0).abs() < 20.0, "{}", output[99]);
    assert!(output[100..].iter().all(|sample| *sample == 0.0));

    // Slower, it reads between frames.
    let mut clip = ramp_clip(200, false);
    clip.tempo_rate = 0.5;
    assert_eq!(clip.end_position(), 400);
    let source = PreparedPlaybackSource::new(vec![clip], vec![], vec![]);
    let mut output = vec![0.0; 4];
    source.render_audio(&mut output, 0, 4, 1, None);
    for (sample, expected) in output.iter().zip([0.0, 0.5, 1.0, 1.5]) {
        assert!((sample - expected).abs() < 1e-4, "{output:?}");
    }
}

#[test]
fn a_warped_launcher_clip_reads_its_stretch_at_the_new_tempo() {
    let mut playing = Playing::new();
    let track = playing.track;
    fn launcher(
        engine: &mut AudioEngine,
        track: TrackId,
    ) -> &mut Vec<crate::playback_source::EngineClip> {
        &mut engine
            .tracks
            .iter_mut()
            .find(|candidate| candidate.id == track)
            .unwrap()
            .launcher_source
            .clips
    }
    *launcher(&mut playing.engine, track) = vec![ramp_clip(100, true), ramp_clip(100, false)];

    playing.commands.push(EngineCommand::SetBpm(120.0)).unwrap();
    playing.block();

    let clips = launcher(&mut playing.engine, track);
    // A beat now lasts 50 samples: the warped one reads two frames per
    // sample and lasts the beat; an unwarped one keeps its own time.
    assert_eq!((clips[0].read_rate(), clips[0].end_position()), (2.0, 50));
    assert_eq!((clips[1].read_rate(), clips[1].end_position()), (1.0, 100));
}

#[test]
fn a_replaced_stretch_plays_at_its_own_speed_again() {
    let (mut engine, mut commands, _events) = AudioEngine::new();
    let track = TrackId::new();
    commands.push(EngineCommand::add_track(track)).unwrap();
    let mut output = [0.0; 4];
    engine.process(&mut output, 2);
    let clip = ramp_clip(200, false);
    let id = clip.id;
    engine
        .tracks
        .iter_mut()
        .find(|candidate| candidate.id == track)
        .unwrap()
        .playback_source
        .clips
        .push(clip);
    commands
        .push(EngineCommand::SetClipTempoRate {
            track_id: track,
            clip_id: id,
            tempo_rate: 2.0,
        })
        .unwrap();
    engine.process(&mut output, 2);
    let find = |engine: &AudioEngine| {
        let track = engine.tracks.iter().find(|t| t.id == track).unwrap();
        let clip = &track.playback_source.clips[0];
        (clip.read_rate(), clip.end_position())
    };
    assert_eq!(find(&engine), (2.0, 100));

    let audio = std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; 100]],
        sample_rate: 100,
    });
    commands
        .push(EngineCommand::ReplaceClipAudio {
            track_id: track,
            clip_id: id,
            audio,
            duration: 100,
            source_offset: 0,
            start_marker: 0,
            loop_start: 0,
            loop_end: 100,
        })
        .unwrap();
    engine.process(&mut output, 2);
    assert_eq!(find(&engine), (1.0, 100));
}

#[test]
fn a_playing_arrange_playhead_keeps_its_beat_when_the_tempo_changes() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    commands.push(EngineCommand::SetSampleRate(100)).unwrap();
    commands.push(EngineCommand::SetBpm(60.0)).unwrap();
    commands.push(EngineCommand::Play).unwrap();
    let mut output = [0.0; 100];
    for _ in 0..8 {
        engine.process(&mut output, 2);
        while events.pop().is_ok() {}
    }
    assert_eq!(engine.transport.position(), 400);

    commands.push(EngineCommand::SetBpm(120.0)).unwrap();
    engine.process(&mut [], 2);

    // Four beats in, at fifty samples a beat.
    assert_eq!(engine.transport.position(), 200);
    assert_eq!(engine.performance_position, 200);
}

#[test]
fn a_jump_one_sample_ahead_stays_ahead_when_the_tempo_rises() {
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    commands.push(EngineCommand::SetSampleRate(100)).unwrap();
    commands.push(EngineCommand::SetBpm(60.0)).unwrap();
    commands.push(EngineCommand::Play).unwrap();
    engine.process(&mut [0.0; 18], 2);
    while events.pop().is_ok() {}
    assert_eq!(engine.transport.position(), 9);
    engine.pending_jump = Some((10, 40));

    commands.push(EngineCommand::SetBpm(120.0)).unwrap();
    engine.process(&mut [], 2);

    let (at, to) = engine.pending_jump.unwrap();
    assert!(at > engine.transport.position());
    assert_eq!(to, 20);
}
