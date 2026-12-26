//! The interface fuzzed from the outside, as a producer's hands would meet it:
//! random sequences of edit messages sent to a real app, on a real project and
//! a live engine. After every step the app is held to what must always be
//! true of it, and each step that made an undo step is taken back and made
//! again.
//!
//! Held after every step:
//! - nothing panics;
//! - the tempo, gains, pans and delays are finite;
//! - the project that would be saved serialises and loads back to itself;
//! - what is selected is still there;
//! - a step that made an undo step, taken back, leaves the project as it was
//!   before the step, and made again leads to the same project as the step;
//! - a step that changed the project and left no undo step changed nothing
//!   that is saved (reported apart: see `UNDOABLE_ONLY`).
//!
//! Every failure prints its seed, the step and the message. Deterministic:
//! a seed names a run. `FONIQ_FUZZ_SEEDS` is how many seeds, `FONIQ_FUZZ_FIRST`
//! the first one, `FONIQ_FUZZ_STEPS` the messages a seed sends (default 150),
//! `FONIQ_FUZZ_TRACE=1` prints each message before it is sent, and
//! `FONIQ_FUZZ_HOSTILE=1` adds NaN, infinities and absurd beats to the numbers.

use std::panic::{catch_unwind, AssertUnwindSafe};

use foniq_core::effect::EffectType;
use foniq_core::id::{ClipId, EffectId, TrackId};
use foniq_core::midi::InstrumentKind;
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};

use super::hostile_project_tests::draw;
use super::{load_project_async, App};
use crate::domains::arrangement::ArrangementMsg;
use crate::domains::devices::DevicesMsg;
use crate::domains::piano_roll::PianoRollMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::transport::TransportMsg;
use crate::message::Message;
use crate::state::UndoGestureId;

/// Steps that left an undo step, taken back and made again: a run in which none did proved nothing.
static UNDONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

const SEEDS: u64 = 6;
const STEPS: usize = 150;
const BASES: [&str; 3] = ["", "demo.foniq", "demo-perform.foniq"];

fn env_number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// The seeds to run: `FONIQ_FUZZ_FIRST` (default 1) and the `count` after it.
fn seed_range(count: u64) -> std::ops::RangeInclusive<u64> {
    let first = env_number("FONIQ_FUZZ_FIRST", 1);
    first..=first.saturating_add(count.saturating_sub(1))
}

struct Rng(u64, bool);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> Option<&'a T> {
        if of.is_empty() {
            None
        } else {
            of.get(self.below(of.len()))
        }
    }
    /// A number a hand could produce, now and then an absurd one.
    fn amount(&mut self) -> f32 {
        match self.below(24) {
            0 if self.1 => f32::NAN,
            1 if self.1 => f32::INFINITY,
            2 if self.1 => f32::NEG_INFINITY,
            3 => -1.0,
            4 => 1e6,
            5 => 0.0,
            _ => self.below(1001) as f32 / 1000.0,
        }
    }
    fn beats(&mut self) -> f64 {
        match self.below(24) {
            0 if self.1 => f64::NAN,
            1 if self.1 => f64::INFINITY,
            2 => -4.0,
            3 => 4_000.0,
            4 => 0.0,
            _ => self.below(6400) as f64 / 100.0,
        }
    }
}

/// What the generator can name: the ids of the project as it is now, and now
/// and then one that is nowhere.
struct Scene {
    tracks: Vec<TrackId>,
    buses: Vec<TrackId>,
    audio_clips: Vec<(TrackId, ClipId)>,
    note_clips: Vec<(TrackId, ClipId, usize)>,
    effects: Vec<(TrackId, EffectId)>,
}

fn scene(app: &App) -> Scene {
    let mut scene = Scene {
        tracks: Vec::new(),
        buses: Vec::new(),
        audio_clips: Vec::new(),
        note_clips: Vec::new(),
        effects: Vec::new(),
    };
    for track in app.state.project_tracks.channels() {
        scene.tracks.push(track.id);
        if track.is_group {
            scene.buses.push(track.id);
        }
        for effect in &track.effects {
            scene.effects.push((track.id, effect.id));
        }
        if let Some(content) = app.state.arrange_content(track.id) {
            for clip in &content.clips {
                scene.audio_clips.push((track.id, clip.id));
            }
            for clip in &content.note_clips {
                scene.note_clips.push((track.id, clip.id, clip.notes.len()));
            }
        }
    }
    scene
}

fn track(rng: &mut Rng, scene: &Scene) -> TrackId {
    if rng.chance(4) {
        return TrackId::new();
    }
    rng.pick(&scene.tracks)
        .copied()
        .unwrap_or_else(TrackId::new)
}

fn clip_of(rng: &mut Rng, scene: &Scene) -> (TrackId, ClipId) {
    if rng.chance(4) {
        return (track(rng, scene), ClipId::new());
    }
    let audio = rng.chance(50);
    if audio {
        if let Some(&(t, c)) = rng.pick(&scene.audio_clips) {
            return (t, c);
        }
    }
    match rng.pick(&scene.note_clips) {
        Some(&(t, c, _)) => (t, c),
        None => (track(rng, scene), ClipId::new()),
    }
}

fn effect_of(rng: &mut Rng, scene: &Scene) -> (TrackId, EffectId) {
    if rng.chance(4) {
        return (track(rng, scene), EffectId::new());
    }
    rng.pick(&scene.effects)
        .copied()
        .unwrap_or_else(|| (track(rng, scene), EffectId::new()))
}

const KINDS: [InstrumentKind; 4] = [
    InstrumentKind::SubtractiveSynth,
    InstrumentKind::Sampler,
    InstrumentKind::DrumRack,
    InstrumentKind::FmSynth,
];

/// One message, chosen from the edits a producer makes.
fn message(rng: &mut Rng, scene: &Scene) -> Message {
    let arrangement = |m: ArrangementMsg| Message::Arrangement(m);
    let (t, c) = clip_of(rng, scene);
    match rng.below(46) {
        0 => arrangement(ArrangementMsg::AddTrack),
        1 => arrangement(ArrangementMsg::AddMidiTrack),
        2 => arrangement(ArrangementMsg::AddInstrumentTrack),
        3 => arrangement(ArrangementMsg::AddBus),
        4 => arrangement(ArrangementMsg::RemoveTrack(track(rng, scene))),
        5 => arrangement(ArrangementMsg::RenameTrack(
            track(rng, scene),
            ["", "Lead", "a\u{0}b\n", "🎹"][rng.below(4)].to_string(),
        )),
        6 => arrangement(ArrangementMsg::SetTrackGain(
            track(rng, scene),
            rng.amount(),
        )),
        7 => arrangement(ArrangementMsg::SetTrackPan(track(rng, scene), rng.amount())),
        8 => arrangement(ArrangementMsg::SetTrackDelay(
            track(rng, scene),
            rng.amount(),
        )),
        9 => arrangement(ArrangementMsg::SetTrackMute(track(rng, scene))),
        10 => arrangement(ArrangementMsg::SetTrackSolo(track(rng, scene))),
        11 => arrangement(ArrangementMsg::SelectTrack(track(rng, scene))),
        12 => arrangement(ArrangementMsg::GroupSelectedTracks),
        13 => arrangement(ArrangementMsg::UngroupSelected),
        14 => arrangement(ArrangementMsg::AddSelectionToGroup(track(rng, scene))),
        15 => arrangement(ArrangementMsg::MoveSelectedTrackUp),
        16 => arrangement(ArrangementMsg::MoveSelectedTrackDown),
        17 => arrangement(ArrangementMsg::SetSend {
            track_id: track(rng, scene),
            bus_id: rng.pick(&scene.buses).copied().unwrap_or_else(TrackId::new),
            amount: rng.amount(),
        }),
        18 => arrangement(ArrangementMsg::SelectArrangementClip {
            selection: crate::state::ArrangementSelection::NoteClip {
                track_id: t,
                clip_id: c,
            },
            shift_held: rng.chance(30),
        }),
        19 => arrangement(ArrangementMsg::SelectAllClips),
        20 => arrangement(ArrangementMsg::DeleteSelectedClip),
        21 => arrangement(ArrangementMsg::DuplicateSelectedClip),
        22 => arrangement(ArrangementMsg::SplitSelectedAtPlayhead),
        23 => arrangement(ArrangementMsg::JoinSelectedClips),
        24 => arrangement(ArrangementMsg::CopySelectedClips),
        25 => arrangement(ArrangementMsg::PasteClips),
        26 => arrangement(ArrangementMsg::CutSelectedClips),
        27 => arrangement(ArrangementMsg::MoveSelectedClips {
            anchor: c,
            new_position_beats: rng.beats(),
            target_track: track(rng, scene),
        })
        .in_undo_gesture(UndoGestureId::new()),
        28 => arrangement(ArrangementMsg::ResizeSelectedClips {
            anchor: crate::state::ArrangementSelection::NoteClip {
                track_id: t,
                clip_id: c,
            },
            new_duration_beats: rng.beats(),
        })
        .in_undo_gesture(UndoGestureId::new()),
        29 => arrangement(ArrangementMsg::CreateNoteClipAt {
            track_id: track(rng, scene),
            position_beats: rng.beats(),
        }),
        30 => arrangement(ArrangementMsg::ToggleClipLoop(t, c)),
        31 => arrangement(ArrangementMsg::ToggleSelectedClipMute),
        32 => Message::PianoRoll(PianoRollMsg::AddNote {
            track_id: t,
            clip_id: c,
            pitch: rng.below(140) as u8,
            start_beat: rng.beats(),
            duration_beats: rng.beats(),
        }),
        33 => Message::PianoRoll(PianoRollMsg::RemoveNote(t, c, rng.below(8))),
        34 => Message::PianoRoll(PianoRollMsg::SelectAllNotes(t, c)),
        35 => Message::PianoRoll(PianoRollMsg::RemoveSelectedNotes(t, c)),
        36 => Message::PianoRoll(PianoRollMsg::NudgeSelectedNotes {
            track_id: t,
            clip_id: c,
            delta_beats: f64::from(rng.amount()),
            delta_semitones: rng.below(60) as i8 - 30,
        }),
        37 => {
            let (t, e) = effect_of(rng, scene);
            Message::Devices(DevicesMsg::RemoveEffect(t, e))
        }
        38 => {
            let all = EffectType::all();
            let effect = all[rng.below(all.len())];
            Message::Devices(DevicesMsg::AddEffect(track(rng, scene), effect))
        }
        39 => {
            let (t, e) = effect_of(rng, scene);
            Message::Devices(DevicesMsg::SetEffectParam(
                t,
                e,
                rng.below(12),
                rng.amount(),
            ))
        }
        40 => {
            let (t, e) = effect_of(rng, scene);
            Message::Devices(DevicesMsg::ToggleEffectBypass(t, e))
        }
        41 => Message::Devices(DevicesMsg::SetTrackInstrument(
            track(rng, scene),
            KINDS[rng.below(KINDS.len())],
        )),
        42 => Message::Transport(TransportMsg::NudgeBpm(f64::from(rng.amount()) * 40.0)),
        43 => Message::Transport(TransportMsg::SetArrangementLoopRegion {
            start_beats: rng.beats(),
            end_beats: rng.beats(),
        }),
        44 => Message::Transport(TransportMsg::SeekToBeat(rng.beats())),
        _ => match rng.below(3) {
            0 => Message::Transport(TransportMsg::TogglePlayback),
            1 => Message::Transport(TransportMsg::ToggleArrangementLoop),
            _ => Message::Transport(TransportMsg::Stop),
        },
    }
}

fn saved_json(app: &App) -> Result<serde_json::Value, String> {
    serde_json::to_value(app.project_for_save()).map_err(|e| format!("does not serialise: {e}"))
}

/// What must hold of the app whatever was just done to it.
fn sound(app: &App) -> Result<(), String> {
    if !app.state.transport.bpm.is_finite() || app.state.transport.bpm <= 0.0 {
        return Err(format!("the tempo is {}", app.state.transport.bpm));
    }
    for track in app.state.project_tracks.channels() {
        for (what, value) in [
            ("gain", track.gain),
            ("pan", track.pan),
            ("delay", track.track_delay_ms),
        ] {
            if !value.is_finite() {
                return Err(format!("{} has a {what} of {value}", track.name));
            }
        }
        for (bus, amount) in &track.sends {
            if !amount.is_finite() {
                return Err(format!("{} sends {amount} to {bus:?}", track.name));
            }
        }
    }
    // What would be saved loads back to itself.
    let saved = app.project_for_save();
    let text =
        serde_json::to_string(&saved).map_err(|e| format!("save does not serialise: {e}"))?;
    let loaded: foniq_project::Project =
        serde_json::from_str(&text).map_err(|e| format!("the saved project does not load: {e}"))?;
    let again = serde_json::to_string(&loaded).map_err(|e| format!("reload does not save: {e}"))?;
    if again != text {
        let (a, b) = (
            serde_json::to_value(&saved).unwrap_or_default(),
            serde_json::to_value(&loaded).unwrap_or_default(),
        );
        if let Some(difference) = first_difference(&a, &b) {
            return Err(format!(
                "the saved project is not what it saves and loads as:{difference}"
            ));
        }
    }
    // What is selected is there.
    let known: std::collections::HashSet<TrackId> =
        app.state.project_tracks.channels().map(|t| t.id).collect();
    if let Some(id) = app
        .state
        .arrangement
        .editor
        .selected_track
        .filter(|id| !known.contains(id))
    {
        return Err(format!("the selected track {id:?} is not in the project"));
    }
    if let Some(id) = app
        .state
        .arrangement
        .selected_channels
        .iter()
        .find(|id| !known.contains(id))
    {
        return Err(format!("the selected channel {id:?} is not in the project"));
    }
    Ok(())
}

fn callback(engine: &mut AudioEngine, frames: usize) -> Result<(), String> {
    let mut output = vec![0.0_f32; frames * 2];
    engine.process_block(AudioProcessBlock::new(&mut output, 2));
    match output.iter().position(|sample| !sample.is_finite()) {
        Some(at) => Err(format!("live sample {at} is {}", output[at])),
        None => Ok(()),
    }
}

fn undo_depth(app: &App) -> usize {
    app.state.project.history.undo.len()
}

/// One seed: every failure found, with where.
async fn run(base: &str, seed: u64, steps: usize) -> Vec<String> {
    let mut rng = Rng(
        seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
        std::env::var_os("FONIQ_FUZZ_HOSTILE").is_some(),
    );
    let mut app = super::test_support::app();
    let (mut engine, commands, events) = AudioEngine::new();
    app.cmd_tx = crate::domains::EngineCommandQueue::new(
        commands,
        engine.take_transport_sender().expect("transport sender"),
    );
    app.event_rx = Some(events);
    app.state.view.window_width = 1400.0;
    app.state.view.window_height = 900.0;
    if !base.is_empty() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .join(base);
        match load_project_async(path, 48_000).await {
            Ok(loaded) => app.rebuild_from_loaded_project(loaded),
            Err(e) => return vec![format!("{base}: the demo does not load: {e}")],
        }
    }
    let trace = std::env::var_os("FONIQ_FUZZ_TRACE").is_some();
    let mut found = Vec::new();
    for step in 0..steps {
        let scene = scene(&app);
        let message = message(&mut rng, &scene);
        let shown = format!("{message:?}").chars().take(300).collect::<String>();
        if trace {
            eprintln!("> {base} seed {seed} step {step}: {shown}");
        }
        let before = saved_json(&app);
        let depth = undo_depth(&app);
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            drop(app.update(message));
            app.poll_engine_events();
            callback(&mut engine, 256)?;
            sound(&app)
        }));
        let mut verdict = match outcome {
            Err(_) => Err("panic".to_string()),
            Ok(result) => result,
        };
        // A step that left an undo step is taken back and made again.
        if verdict.is_ok() && undo_depth(&app) > depth {
            if let (Ok(before), Ok(after)) = (before, saved_json(&app)) {
                let check = catch_unwind(AssertUnwindSafe(|| {
                    drop(app.update(Message::Project(ProjectMsg::Undo)));
                    let back = saved_json(&app)?;
                    drop(app.update(Message::Project(ProjectMsg::Redo)));
                    let forward = saved_json(&app)?;
                    callback(&mut engine, 256)?;
                    sound(&app)?;
                    if let Some(difference) = first_difference(&before, &back) {
                        return Err(format!("undo did not restore the project:{difference}"));
                    }
                    if let Some(difference) = first_difference(&after, &forward) {
                        return Err(format!(
                            "redo did not come back to the project:{difference}"
                        ));
                    }
                    Ok(())
                }));
                UNDONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                verdict = match check {
                    Err(_) => Err("panic while undoing and redoing".to_string()),
                    Ok(result) => result,
                };
            }
        }
        if step % 25 == 24 {
            let _ = catch_unwind(AssertUnwindSafe(|| draw(&app)));
        }
        if let Err(why) = verdict {
            found.push(format!(
                "{base} seed {seed} step {step}: {shown}\n    {why}"
            ));
            // Past a failure the app is no longer one to hold to the rules.
            break;
        }
    }
    found
}

/// Where two saved projects first differ, as a path and the two values; numbers
/// within a rounding of each other are the same.
fn first_difference(a: &serde_json::Value, b: &serde_json::Value) -> Option<String> {
    fn walk(a: &serde_json::Value, b: &serde_json::Value, path: &str) -> Option<String> {
        use serde_json::Value::{Array, Object};
        match (a, b) {
            (Object(x), Object(y)) => {
                for (key, value) in x {
                    let next = format!("{path}/{key}");
                    match y.get(key) {
                        Some(other) => {
                            if let Some(found) = walk(value, other, &next) {
                                return Some(found);
                            }
                        }
                        None => return Some(format!(" {next} is gone")),
                    }
                }
                y.keys()
                    .find(|key| !x.contains_key(*key))
                    .map(|key| format!(" {path}/{key} appeared"))
            }
            (Array(x), Array(y)) => {
                if x.len() != y.len() {
                    return Some(format!(" {path} had {} items, has {}", x.len(), y.len()));
                }
                x.iter()
                    .zip(y)
                    .enumerate()
                    .find_map(|(i, (p, q))| walk(p, q, &format!("{path}/{i}")))
            }
            (serde_json::Value::Number(x), serde_json::Value::Number(y))
                if x.as_f64().zip(y.as_f64()).is_some_and(|(x, y)| {
                    (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0)
                }) =>
            {
                None
            }
            _ if a == b => None,
            _ => {
                let cut =
                    |v: &serde_json::Value| v.to_string().chars().take(80).collect::<String>();
                Some(format!(" {path}: {} then {}", cut(a), cut(b)))
            }
        }
    }
    walk(a, b, "")
}

#[tokio::test]
async fn random_messages_keep_the_app_sound_and_undoable() {
    let seeds = env_number("FONIQ_FUZZ_SEEDS", SEEDS);
    let steps = env_number("FONIQ_FUZZ_STEPS", STEPS as u64) as usize;
    let mut failures = Vec::new();
    for base in BASES {
        for seed in seed_range(seeds) {
            failures.extend(run(base, seed, steps).await);
        }
    }
    let undone = UNDONE.load(std::sync::atomic::Ordering::Relaxed);
    eprintln!("{undone} steps were taken back and made again");
    assert!(
        undone > 20,
        "only {undone} steps left an undo step: the messages are too blunt"
    );
    assert!(
        failures.is_empty(),
        "{} runs failed, first ones:\n{}",
        failures.len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// One small test per kind of bug the fuzz found: each failed before its fix.
mod regressions {
    use super::*;

    fn app_with_a_track() -> (App, TrackId) {
        let mut app = super::super::test_support::app();
        drop(app.update(Message::Arrangement(ArrangementMsg::AddMidiTrack)));
        let id = app
            .state
            .project_tracks
            .channels()
            .filter(|track| !track.id.is_master())
            .last()
            .map(|track| track.id)
            .expect("a track was added");
        (app, id)
    }

    #[test]
    fn selecting_a_track_that_is_gone_selects_nothing() {
        let (mut app, id) = app_with_a_track();
        drop(app.update(Message::Arrangement(ArrangementMsg::SelectTrack(id))));
        drop(app.update(Message::Arrangement(ArrangementMsg::SelectTrack(
            TrackId::new(),
        ))));
        assert_eq!(app.state.arrangement.editor.selected_track, Some(id));
        assert_eq!(app.state.arrangement.selected_channels, vec![id]);
    }

    #[test]
    fn numbers_that_are_no_numbers_change_no_fader_and_no_tempo() {
        let (mut app, id) = app_with_a_track();
        let (gain, pan, bpm) = {
            let track = app
                .state
                .project_tracks
                .channels()
                .find(|track| track.id == id)
                .expect("the track");
            (track.gain, track.pan, app.state.transport.bpm)
        };
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            drop(
                app.update(Message::Arrangement(ArrangementMsg::SetTrackGain(
                    id, value,
                ))),
            );
            drop(app.update(Message::Arrangement(ArrangementMsg::SetTrackPan(id, value))));
            drop(
                app.update(Message::Arrangement(ArrangementMsg::SetTrackDelay(
                    id, value,
                ))),
            );
            drop(app.update(Message::Transport(TransportMsg::NudgeBpm(f64::from(value)))));
        }
        drop(app.update(Message::Transport(TransportMsg::BpmChanged("nan".into()))));
        drop(app.update(Message::Transport(TransportMsg::BpmSubmit)));
        let track = app
            .state
            .project_tracks
            .channels()
            .find(|track| track.id == id)
            .expect("the track");
        assert_eq!((track.gain, track.pan), (gain, pan));
        assert!(track.track_delay_ms.is_finite());
        assert_eq!(app.state.transport.bpm, bpm);
        sound(&app).expect("the app is still sound");
    }

    /// The fuzz duplicated a clip past the last beat a project keeps: it moved
    /// back when the project was opened again.
    #[test]
    fn a_note_clip_goes_no_further_than_a_project_keeps_it() {
        let (mut app, id) = app_with_a_track();
        drop(
            app.update(Message::Arrangement(ArrangementMsg::CreateNoteClipAt {
                track_id: id,
                position_beats: 12_000.0,
            })),
        );
        for _ in 0..1_100 {
            drop(app.update(Message::Arrangement(ArrangementMsg::DuplicateSelectedClip)));
        }
        let furthest = app
            .state
            .arrangement
            .timeline
            .by_track
            .values()
            .flat_map(|content| content.note_clips.iter())
            .map(|clip| clip.position_beats)
            .fold(0.0_f64, f64::max);
        assert!(
            furthest <= foniq_core::midi::NOTE_CONTENT_END_BEATS,
            "{furthest}"
        );
    }

    /// The fuzz did it again: a copy laid over a very long clip left the rest
    /// of that clip starting past the limit.
    #[test]
    fn what_is_left_of_an_overwritten_clip_starts_within_the_limit() {
        let (mut app, id) = app_with_a_track();
        let end = foniq_core::midi::NOTE_CONTENT_END_BEATS;
        drop(
            app.update(Message::Arrangement(ArrangementMsg::CreateNoteClipAt {
                track_id: id,
                position_beats: end - 2.0,
            })),
        );
        // Made long: it ends far past the limit.
        let long = app
            .state
            .arrangement
            .timeline
            .by_track
            .values()
            .flat_map(|content| content.note_clips.iter())
            .map(|clip| clip.id)
            .next()
            .expect("the long clip");
        drop(
            app.update(Message::Arrangement(ArrangementMsg::ResizeSelectedClips {
                anchor: crate::state::ArrangementSelection::NoteClip {
                    track_id: id,
                    clip_id: long,
                },
                new_duration_beats: 100.0,
            })),
        );
        // Copies of a short clip before it reach over its start.
        drop(
            app.update(Message::Arrangement(ArrangementMsg::CreateNoteClipAt {
                track_id: id,
                position_beats: end - 10.0,
            })),
        );
        for _ in 0..3 {
            drop(app.update(Message::Arrangement(ArrangementMsg::DuplicateSelectedClip)));
        }
        let furthest = app
            .state
            .arrangement
            .timeline
            .by_track
            .values()
            .flat_map(|content| content.note_clips.iter())
            .map(|clip| clip.position_beats)
            .fold(0.0_f64, f64::max);
        assert!(furthest <= end, "{furthest}");
    }

    #[test]
    fn a_note_at_no_beat_makes_no_note_and_the_project_still_loads() {
        let (mut app, id) = app_with_a_track();
        drop(
            app.update(Message::Arrangement(ArrangementMsg::CreateNoteClipAt {
                track_id: id,
                position_beats: f64::INFINITY,
            })),
        );
        drop(
            app.update(Message::Arrangement(ArrangementMsg::CreateNoteClipAt {
                track_id: id,
                position_beats: 0.0,
            })),
        );
        let (track_id, clip_id, _) = scene(&app).note_clips[0];
        for (start_beat, duration_beats) in [(f64::NAN, 1.0), (0.0, f64::INFINITY)] {
            drop(app.update(Message::PianoRoll(PianoRollMsg::AddNote {
                track_id,
                clip_id,
                pitch: 60,
                start_beat,
                duration_beats,
            })));
        }
        assert_eq!(scene(&app).note_clips.len(), 1);
        assert_eq!(scene(&app).note_clips[0].2, 0);
        sound(&app).expect("the app is still sound");
    }
}
