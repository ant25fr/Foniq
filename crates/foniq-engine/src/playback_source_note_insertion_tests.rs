//! Public note-clip insertion preserves resident schedules and voices across full storage.

use super::*;
use crate::commands::EngineCommand;
use crate::engine::{AudioEngine, AudioProcessBlock};
use crate::mixer::EngineTrack;
use foniq_core::effect::ParamDescriptor;
use foniq_core::midi::InstrumentKind;
use foniq_core::perform::SwingAmount;
use foniq_core::routing::RoutingChannel;
use foniq_instruments::Instrument;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct VoiceCalls {
    note_on: AtomicUsize,
    note_off: AtomicUsize,
    reset: AtomicUsize,
}

impl VoiceCalls {
    fn observed(&self) -> (usize, usize, usize) {
        (
            self.note_on.load(Ordering::Relaxed),
            self.note_off.load(Ordering::Relaxed),
            self.reset.load(Ordering::Relaxed),
        )
    }
}

struct CountedInstrument {
    instrument: crate::test_support::DelayProbeInstrument,
    calls: Arc<VoiceCalls>,
}

impl Instrument for CountedInstrument {
    fn instrument_kind(&self) -> InstrumentKind {
        self.instrument.instrument_kind()
    }
    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        self.instrument.param_descriptors()
    }
    fn set_param(&mut self, index: usize, value: f32) -> bool {
        self.instrument.set_param(index, value)
    }
    fn get_param(&self, index: usize) -> f32 {
        self.instrument.get_param(index)
    }
    fn note_on(&mut self, pitch: u8, velocity: u8) {
        self.calls.note_on.fetch_add(1, Ordering::Relaxed);
        self.instrument.note_on(pitch, velocity);
    }
    fn note_off(&mut self, pitch: u8) {
        self.calls.note_off.fetch_add(1, Ordering::Relaxed);
        self.instrument.note_off(pitch);
    }
    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        self.instrument.render(buffer, channels);
    }
    fn reset(&mut self) {
        self.calls.reset.fetch_add(1, Ordering::Relaxed);
        self.instrument.reset();
    }
}

struct ResidentSchedule {
    id: ClipId,
    position: f64,
    duration: f64,
    start_marker: f64,
    looping: bool,
    loop_start: f64,
    loop_end: f64,
    groove: GrooveGrid,
    notes: Vec<MidiNote>,
    notes_allocation: *const MidiNote,
    notes_capacity: usize,
    clamps: Vec<Option<f64>>,
    clamp_allocation: *const Option<f64>,
    clamp_capacity: usize,
    latch: Option<(i64, SwingAmount)>,
}

impl ResidentSchedule {
    fn observe(clip: &EngineNoteClip) -> Self {
        Self {
            id: clip.id,
            position: clip.position_beats,
            duration: clip.duration_beats,
            start_marker: clip.start_marker_beats,
            looping: clip.loop_enabled,
            loop_start: clip.loop_start_beats,
            loop_end: clip.loop_end_beats,
            groove: clip.groove_grid,
            notes: clip.notes.clone(),
            notes_allocation: clip.notes.as_ptr(),
            notes_capacity: clip.notes.capacity(),
            clamps: clip.next_same_pitch_start_beats.clone(),
            clamp_allocation: clip.next_same_pitch_start_beats.as_ptr(),
            clamp_capacity: clip.next_same_pitch_start_beats.capacity(),
            latch: clip.groove_latch.get(),
        }
    }

    fn assert_unchanged(&self, clip: &EngineNoteClip) {
        assert_eq!(clip.id, self.id);
        assert_eq!(clip.position_beats, self.position);
        assert_eq!(clip.duration_beats, self.duration);
        assert_eq!(clip.start_marker_beats, self.start_marker);
        assert_eq!(clip.loop_enabled, self.looping);
        assert_eq!(clip.loop_start_beats, self.loop_start);
        assert_eq!(clip.loop_end_beats, self.loop_end);
        assert_eq!(clip.groove_grid, self.groove);
        assert_eq!(clip.notes, self.notes);
        assert_eq!(clip.notes.as_ptr(), self.notes_allocation);
        assert_eq!(clip.notes.capacity(), self.notes_capacity);
        assert_eq!(clip.next_same_pitch_start_beats, self.clamps);
        assert_eq!(
            clip.next_same_pitch_start_beats.as_ptr(),
            self.clamp_allocation
        );
        assert_eq!(
            clip.next_same_pitch_start_beats.capacity(),
            self.clamp_capacity
        );
        assert_eq!(clip.groove_latch.get(), self.latch);
    }
}

pub(crate) fn resident_clip(index: usize, id: ClipId) -> EngineNoteClip {
    let note = |pitch, start_beat, duration_beats| MidiNote {
        pitch,
        velocity: 100,
        start_beat,
        duration_beats,
        play: Default::default(),
    };
    EngineNoteClip::new(
        id,
        index as f64 * 16.0,
        8.0,
        vec![
            note(60, 2.0, 1.0),
            note(60, 0.0, 4.0),
            note(60, 2.0, 0.5),
            note(67, 3.0, 1.0),
        ],
        0.0,
        false,
        0.0,
        8.0,
        GrooveGrid::Sixteenth,
    )
}

fn assert_sounding(output: &[f32]) {
    for &[left, right] in output.as_chunks::<2>().0 {
        assert_eq!(left, 0.25);
        assert_eq!(right, 0.0);
    }
}

fn measured_callback(engine: &mut AudioEngine, output: &mut [f32]) {
    assert_eq!(
        crate::retirement::tests::allocations(|| {
            engine.process_block(AudioProcessBlock::new(output, 2));
        }),
        (0, 0)
    );
}

struct HomeSnapshot {
    source: *const PreparedPlaybackSource,
    live: *const EngineNoteClip,
    staging: *const EngineNoteClip,
    live_capacity: usize,
    staging_capacity: usize,
    clips: Vec<ResidentSchedule>,
}

fn home_source(count: usize) -> PreparedPlaybackSource {
    let clips = (0..count)
        .map(|index| {
            let mut clip = resident_clip(index, ClipId::new());
            clip.groove_grid = GrooveGrid::Off;
            clip
        })
        .collect();
    PreparedPlaybackSource::new(Vec::new(), clips, Vec::new())
}

struct PendingHomeFixture {
    engine: AudioEngine,
    commands: rtrb::Producer<EngineCommand>,
    events: rtrb::Consumer<crate::events::EngineEvent>,
    track_id: TrackId,
    calls: Arc<VoiceCalls>,
    arrange: HomeSnapshot,
    inactive: HomeSnapshot,
    old_home: HomeSnapshot,
    next_home: HomeSnapshot,
}

fn prepare_pending_home(home: PendingHome) -> PendingHomeFixture {
    use foniq_core::perform::MusicalBoundary;
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    let track_id = TrackId::new();
    let calls = Arc::new(VoiceCalls::default());
    let mut track = EngineTrack::with_playback_source(track_id, home_source(1));
    track.pan = 0.0;
    track.instrument = Some(Box::new(CountedInstrument {
        instrument: crate::test_support::DelayProbeInstrument::new(0, 0.25),
        calls: Arc::clone(&calls),
    }));
    let arrange = HomeSnapshot::observe(&track.playback_source);
    let inactive = HomeSnapshot::observe(&track.empty_launcher_source);
    let (launch, old_home) = {
        let source = home_source(1);
        let clip_id = source.note_clips[0].id;
        let source = Box::new(source);
        let snapshot = HomeSnapshot::observe(&source);
        (
            EngineCommand::QueueClips {
                clips: vec![Box::new(PreparedClipPlayback {
                    track_id,
                    clip_id: Some(clip_id),
                    request_id: 1,
                    length_samples: 32,
                    looping: true,
                    launch_mode: Default::default(),
                    start_position: 0,
                    source,
                })],
                quantization: MusicalBoundary::Immediate,
            },
            snapshot,
        )
    };
    commands.push(EngineCommand::SetSampleRate(32)).unwrap();
    commands
        .push(EngineCommand::AddTrack(Box::new(track)))
        .unwrap();
    let channels: Vec<_> = [track_id, TrackId::MASTER]
        .into_iter()
        .map(|id| RoutingChannel {
            id,
            is_bus: id.is_master(),
            sends: Vec::new(),
            effects: Vec::new(),
            output: None,
            midi_from: None,
        })
        .collect();
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare(&channels, 8).unwrap(),
        ))
        .unwrap();
    commands.push(launch).unwrap();
    let mut output = [0.0; 16];
    engine.process_block(AudioProcessBlock::new(&mut output, 2));
    assert_sounding(&output);
    while events.pop().is_ok() {}
    arrange.assert_unchanged(&engine.tracks()[0].playback_source);
    let (queued, next_home) = match home {
        PendingHome::LauncherReplacement | PendingHome::LauncherStop => {
            old_home.assert_unchanged(&engine.tracks()[0].launcher_source);
            let prepared = if matches!(home, PendingHome::LauncherStop) {
                PreparedClipPlayback::stop(track_id, 2)
            } else {
                let source = home_source(2);
                Box::new(PreparedClipPlayback {
                    track_id,
                    clip_id: Some(source.note_clips[0].id),
                    request_id: 2,
                    length_samples: 32,
                    looping: true,
                    launch_mode: Default::default(),
                    start_position: 0,
                    source: Box::new(source),
                })
            };
            let snapshot = HomeSnapshot::observe(&prepared.source);
            (
                EngineCommand::QueueClips {
                    clips: vec![prepared],
                    quantization: MusicalBoundary::OneBeat,
                },
                snapshot,
            )
        }
    };
    commands.push(queued).unwrap();
    PendingHomeFixture {
        engine,
        commands,
        events,
        track_id,
        calls,
        arrange,
        inactive,
        old_home,
        next_home,
    }
}

impl HomeSnapshot {
    fn observe(source: &PreparedPlaybackSource) -> Self {
        Self {
            source: std::ptr::from_ref(source),
            live: source.note_clips.as_ptr(),
            staging: source.removed_note_clips.as_ptr(),
            live_capacity: source.note_clips.capacity(),
            staging_capacity: source.removed_note_clips.capacity(),
            clips: source
                .note_clips
                .iter()
                .map(ResidentSchedule::observe)
                .collect(),
        }
    }

    fn assert_unchanged(&self, source: &PreparedPlaybackSource) {
        assert_eq!(std::ptr::from_ref(source), self.source);
        assert_eq!(source.note_clips.as_ptr(), self.live);
        assert_eq!(source.removed_note_clips.as_ptr(), self.staging);
        assert_eq!(source.note_clips.capacity(), self.live_capacity);
        assert_eq!(source.removed_note_clips.capacity(), self.staging_capacity);
        assert_eq!(source.note_clips.len(), self.clips.len());
        assert!(source.removed_note_clips.is_empty());
        for (snapshot, clip) in self.clips.iter().zip(&source.note_clips) {
            snapshot.assert_unchanged(clip);
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum PendingHome {
    LauncherReplacement,
    LauncherStop,
}

pub(crate) fn verify_prepared_note_storage_growth(
    mut source: PreparedPlaybackSource,
    count: usize,
) {
    use crate::clip_insertion::{ClipInsertionOutcome, PreparedNoteClipInsertion};
    use crate::events::EngineEvent;

    assert_eq!(source.note_clips.len(), count);
    assert!(source.removed_note_clips.is_empty());
    assert!(source.removed_note_clips.capacity() >= count);
    for (index, clip) in source.note_clips.iter().enumerate() {
        let expected = resident_clip(index, clip.id);
        assert_eq!(clip.position_beats, expected.position_beats);
        assert_eq!(clip.duration_beats, expected.duration_beats);
        assert_eq!(clip.notes, expected.notes);
        assert_eq!(
            clip.next_same_pitch_start_beats,
            [None, Some(2.0), None, None]
        );
        assert_eq!(clip.groove_latch.get(), None);
    }
    // Offline Vec growth may leave spare slots. Fill its actual capacity off
    // callback so every row exercises exhaustion instead of trusting a hint.
    let prepared: Vec<_> = source
        .note_clips
        .iter()
        .map(ResidentSchedule::observe)
        .collect();
    let full = source.note_clips.capacity();
    while source.note_clips.len() < full {
        source.push_note_clip(resident_clip(source.note_clips.len(), ClipId::new()));
    }
    for (snapshot, clip) in prepared.iter().zip(&source.note_clips) {
        snapshot.assert_unchanged(clip);
    }
    assert!(source.removed_note_clips.capacity() >= full);
    let live = source.note_clips.as_ptr();
    let staging = source.removed_note_clips.as_ptr();
    let old_live_capacity = source.note_clips.capacity();
    let old_staging_capacity = source.removed_note_clips.capacity();
    let swing = SwingAmount::new(0.62);
    for (index, clip) in source.note_clips.iter().enumerate() {
        clip.groove_latch.set(Some((index as i64, swing)));
    }
    let snapshots: Vec<_> = source
        .note_clips
        .iter()
        .map(ResidentSchedule::observe)
        .collect();
    let track_id = TrackId::new();
    let calls = Arc::new(VoiceCalls::default());
    let mut track = EngineTrack::with_playback_source(track_id, source);
    track.pan = 0.0;
    track.instrument = Some(Box::new(CountedInstrument {
        instrument: crate::test_support::DelayProbeInstrument::new(0, 0.25),
        calls: Arc::clone(&calls),
    }));
    let (mut engine, mut commands, mut events) = AudioEngine::new();
    commands
        .push(EngineCommand::AddTrack(Box::new(track)))
        .unwrap();
    let model: Vec<_> = [track_id, TrackId::MASTER]
        .into_iter()
        .map(|id| RoutingChannel {
            id,
            is_bus: id.is_master(),
            sends: Vec::new(),
            effects: Vec::new(),
            output: None,
            midi_from: None,
        })
        .collect();
    commands
        .push(EngineCommand::SetRouting(
            crate::routing::PreparedRouting::prepare(&model, 128).unwrap(),
        ))
        .unwrap();
    commands
        .push(EngineCommand::SetProjectSwing(swing))
        .unwrap();
    commands.push(EngineCommand::Play).unwrap();
    let mut warm = [0.0; 256];
    engine.process_block(AudioProcessBlock::new(&mut warm, 2));
    assert_sounding(&warm);
    while events.pop().is_ok() {}
    for (snapshot, clip) in snapshots
        .iter()
        .zip(&engine.tracks()[0].playback_source.note_clips)
    {
        snapshot.assert_unchanged(clip);
    }
    let previous_calls = calls.observed();
    let clip_id = ClipId::new();
    let insertion = PreparedNoteClipInsertion::new(
        clip_id,
        full as f64 * 16.0,
        5.5,
        0.75,
        true,
        0.25,
        2.5,
        GrooveGrid::Eighth,
    );
    let operation = insertion.id();
    commands
        .push(EngineCommand::AddNoteClip {
            track_id,
            insertion,
        })
        .unwrap();
    measured_callback(&mut engine, &mut []);
    let EngineEvent::ClipInsertionStorageRequested(request) = events.pop().unwrap() else {
        panic!("actual exhausted note storage must request growth");
    };
    assert_eq!(request.id, operation);
    assert_eq!(
        (request.track_id, request.target),
        (
            track_id,
            crate::clip_insertion::ClipInsertionTarget::Clip(clip_id)
        )
    );
    let mut output = [0.0; 16];
    measured_callback(&mut engine, &mut output);
    assert_sounding(&output);
    assert_eq!(engine.tracks()[0].playback_source.note_clips.as_ptr(), live);
    assert_eq!(
        engine.tracks()[0]
            .playback_source
            .removed_note_clips
            .as_ptr(),
        staging
    );
    for (snapshot, clip) in snapshots
        .iter()
        .zip(&engine.tracks()[0].playback_source.note_clips)
    {
        snapshot.assert_unchanged(clip);
    }
    while let Ok(event) = events.pop() {
        assert!(!matches!(
            event,
            EngineEvent::ClipInsertionStorageRequested(_) | EngineEvent::ClipInsertionCompleted(_)
        ));
    }
    request.fulfill();
    measured_callback(&mut engine, &mut []);
    let EngineEvent::ClipInsertionCompleted(completed) = events.pop().unwrap() else {
        panic!("fulfilled current capacity must return its complete old storage");
    };
    assert_eq!(completed.id(), operation);
    assert_eq!(completed.outcome, ClipInsertionOutcome::Applied);
    assert_eq!(
        (completed.track_id, completed.target),
        (
            track_id,
            crate::clip_insertion::ClipInsertionTarget::Clip(clip_id)
        )
    );
    let source = &engine.tracks()[0].playback_source;
    assert_eq!(source.note_clips.len(), full + 1);
    assert!(source.note_clips.capacity() > full);
    assert!(source.removed_note_clips.capacity() > full);
    assert!(source.removed_note_clips.is_empty());
    assert_ne!(source.note_clips.as_ptr(), live);
    assert_ne!(source.removed_note_clips.as_ptr(), staging);
    assert!(old_live_capacity >= count && old_staging_capacity >= count);
    for (snapshot, clip) in snapshots.iter().zip(&source.note_clips[..full]) {
        snapshot.assert_unchanged(clip);
    }
    let appended = &source.note_clips[full];
    assert_eq!(appended.id, clip_id);
    assert_eq!(appended.position_beats, full as f64 * 16.0);
    assert_eq!(appended.duration_beats, 5.5);
    assert_eq!(appended.start_marker_beats, 0.75);
    assert!(appended.loop_enabled);
    assert_eq!(appended.loop_start_beats, 0.25);
    assert_eq!(appended.loop_end_beats, 2.5);
    assert_eq!(appended.groove_grid, GrooveGrid::Eighth);
    assert!(appended.notes.is_empty() && appended.next_same_pitch_start_beats.is_empty());
    assert_eq!(appended.groove_latch.get(), None);
    // The retained identity clone excludes its Arc from this count: two eager
    // Vecs, two emptied old Vecs, two mailbox allocations and the original Box.
    assert_eq!(
        crate::retirement::tests::allocations(|| drop(completed)),
        (0, 7)
    );
    measured_callback(&mut engine, &mut output);
    assert_sounding(&output);
    assert_eq!(calls.observed(), previous_calls);
    assert_eq!(engine.transport().position(), 144);
    assert!(engine.transport().is_playing());
    assert_eq!(
        engine.transport().audio_length(),
        Some(((full as f64 * 16.0 + 5.5) * 22_050.0).round() as u64)
    );
    while let Ok(event) = events.pop() {
        assert!(!matches!(
            event,
            EngineEvent::ClipInsertionStorageRequested(_) | EngineEvent::ClipInsertionCompleted(_)
        ));
    }
}

#[path = "playback_source_note_insertion_tests_capacity_and_growth.rs"]
mod capacity_and_growth;

#[path = "playback_source_note_insertion_tests_constructor_and_home.rs"]
mod constructor_and_home;

#[path = "playback_source_note_value_home_tests.rs"]
mod note_value_home_tests;

#[path = "playback_source_automation_lane_home_tests.rs"]
mod automation_lane_home_tests;
