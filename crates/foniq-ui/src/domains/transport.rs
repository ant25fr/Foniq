//! Transport domain: playback, tempo, and the arrangement loop.
//!
//! The reference implementation of the domain pattern. `update`
//! receives only the transport slice, an engine handle, and a small
//! read-only context of facts from other domains; anything it cannot
//! do itself is returned as a [`TransportAction`] for app.rs to
//! route. That boundary is what isolates bugs and makes this file
//! unit-testable without iced.

use foniq_core::time::{MusicalTime, SampleTime, TempoMap};
use foniq_engine::commands::EngineCommand;

use super::EngineHandle;
use crate::state::{PlaybackPhase, TransportState};

/// A pause longer than this between taps starts a new tempo.
const TAP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);
/// Taps the tempo is averaged over: four intervals.
const TAPS_AVERAGED: usize = 5;

/// Messages the transport domain handles.
#[derive(Debug, Clone)]
pub enum TransportMsg {
    Play,
    /// Play from stopped behind some bars of count-in, as a take starts.
    PlayWithCountIn(u8),
    Stop,
    TogglePlayback,
    /// Shift+Space: TogglePlayback that starts from where playback last
    /// stopped instead of the play start.
    ContinuePlayback,
    /// Seek to an absolute musical position on the arrangement ruler.
    SeekToBeat(f64),
    /// Go to `to` once playback reaches `at`, both in beats.
    QueueJump {
        at: f64,
        to: f64,
    },
    BpmChanged(String),
    BpmSubmit,
    /// Increment/decrement project BPM by a whole beat-per-minute.
    NudgeBpm(f64),
    ToggleArrangementLoop,
    /// Typing in the signature field.
    SignatureChanged(String),
    /// Put the typed signature into effect from the bar of the play start.
    SignatureSubmit,
    ToggleMetronome,
    SetMetronomeVolume(f32),
    /// Raise or lower the click level by a step.
    NudgeMetronomeVolume(f32),
    /// One press of Tap tempo, with when it happened.
    TapTempo(std::time::Instant),
    SetArrangementLoopRegion {
        start_beats: f64,
        end_beats: f64,
    },
    /// The engine stopped, whether asked to or at the song end.
    EngineStopped,
}

/// Read-only facts from other domains that transport decisions need.
/// Computed by the router; keeps this module free of arrangement
/// internals.
#[derive(Debug, Clone, Copy, Default)]
pub struct TransportCtx {
    /// Total arrangement length in samples (for Seek normalization).
    pub total_duration_samples: u64,
    /// Active time selection in beats, if any (loop-enable copies it).
    pub time_selection: Option<(f64, f64)>,
    /// Perform holds one project BPM until its Section transport stops.
    pub perform_tempo_locked: bool,
    /// Perform owns the running playback source, so Stop must not seek the
    /// independent Arrange cursor back to zero.
    pub perform_playback_active: bool,
    /// A tempo lane drives Arrange, so the project tempo cannot be edited.
    pub tempo_automated: bool,
    /// A track is frozen: its audio was rendered at this tempo.
    pub tempo_frozen: bool,
}

/// Cross-domain effects the transport cannot perform itself. The
/// router (app.rs) translates these into calls on other domains.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransportAction {
    None,
    /// A seek happened; the arrangement should clear its time selection.
    ClearTimeSelection,
    /// The project tempo changed; warped clips must follow.
    TempoChanged {
        old_bpm: f64,
        new_bpm: f64,
    },
    TempoRejected,
    TempoAutomated,
    TempoFrozen,
    SignatureRejected,
}

impl TransportState {
    /// A freshly loaded project: stopped, with every cursor at the song start.
    pub fn reset_to_song_start(&mut self) {
        self.playback = PlaybackPhase::Stopped;
        self.position_samples = 0;
        self.play_start_beats = 0.0;
        self.continue_beats = 0.0;
    }

    /// What the screen shows, so it never runs ahead of the engine.
    pub fn is_playing(&self) -> bool {
        matches!(
            self.playback,
            PlaybackPhase::Playing | PlaybackPhase::Stopping
        )
    }

    /// Playing, or asked to play: what a toggle acts on before the engine
    /// confirms.
    pub fn will_play(&self) -> bool {
        matches!(
            self.playback,
            PlaybackPhase::Starting | PlaybackPhase::Playing
        )
    }

    /// The engine reported its transport. A request it has not reached yet,
    /// such as a Stop sent right after Play, stays pending.
    pub fn follow_engine(&mut self, playing: bool) {
        self.playback = match (self.playback, playing) {
            (PlaybackPhase::Starting, false) => PlaybackPhase::Starting,
            (PlaybackPhase::Stopping, true) => PlaybackPhase::Stopping,
            (_, true) => PlaybackPhase::Playing,
            (_, false) => PlaybackPhase::Stopped,
        };
    }

    fn tempo_map(&self) -> TempoMap {
        TempoMap::new(self.bpm, self.sample_rate)
    }

    pub fn position_beats(&self) -> f64 {
        self.tempo_map()
            .sample_to_musical(SampleTime(self.position_samples))
            .0
    }

    pub fn samples_per_beat(&self) -> f64 {
        self.tempo_map().samples_per_beat()
    }

    /// Beat position -> absolute sample position at the current tempo.
    pub fn beats_to_samples(&self, beats: f64) -> u64 {
        if self.bpm > 0.0 {
            self.tempo_map().musical_to_sample(MusicalTime(beats)).0
        } else {
            0
        }
    }

    pub fn update(
        &mut self,
        msg: TransportMsg,
        engine: &mut impl EngineHandle,
        ctx: TransportCtx,
    ) -> TransportAction {
        if (ctx.tempo_automated || ctx.tempo_frozen)
            && matches!(
                msg,
                TransportMsg::BpmSubmit | TransportMsg::NudgeBpm(_) | TransportMsg::TapTempo(_)
            )
        {
            self.bpm_text = tempo_text(self.bpm);
            self.taps.clear();
            return if ctx.tempo_automated {
                TransportAction::TempoAutomated
            } else {
                TransportAction::TempoFrozen
            };
        }
        match msg {
            TransportMsg::SignatureChanged(text) => {
                self.signature_text = Some(text);
                TransportAction::None
            }
            TransportMsg::SignatureSubmit => {
                let valid = self
                    .signature_text
                    .as_deref()
                    .is_none_or(|text| foniq_core::meter::TimeSignature::parse(text).is_some());
                let edit = self.signature_edit();
                self.signature_text = None;
                if let Some(meter) = edit {
                    self.meter = meter;
                    engine.send(EngineCommand::SetMeterMap(meter));
                }
                if valid {
                    TransportAction::None
                } else {
                    TransportAction::SignatureRejected
                }
            }
            TransportMsg::Play => {
                if self.playback != PlaybackPhase::Playing {
                    self.playback = PlaybackPhase::Starting;
                }
                engine.send(EngineCommand::Play);
                TransportAction::None
            }
            TransportMsg::PlayWithCountIn(bars) => {
                if self.playback != PlaybackPhase::Playing {
                    self.playback = PlaybackPhase::Starting;
                }
                engine.send(EngineCommand::PlayWithCountIn { bars });
                TransportAction::None
            }
            TransportMsg::Stop => {
                let already_stopped = !self.will_play();
                if self.playback != PlaybackPhase::Stopped {
                    self.playback = PlaybackPhase::Stopping;
                }
                engine.send(EngineCommand::Stop);
                if !ctx.perform_playback_active {
                    if already_stopped {
                        self.place_play_start(0.0, engine);
                    } else {
                        self.continue_beats = self.position_beats();
                        self.return_to_play_start(engine);
                    }
                }
                TransportAction::None
            }
            TransportMsg::TogglePlayback => {
                let next = if self.will_play() {
                    TransportMsg::Stop
                } else {
                    TransportMsg::Play
                };
                self.update(next, engine, ctx)
            }
            TransportMsg::ContinuePlayback => {
                if !self.will_play() {
                    self.position_samples = self.beats_to_samples(self.continue_beats);
                    engine.send(EngineCommand::Seek(self.position_samples));
                }
                self.update(TransportMsg::TogglePlayback, engine, ctx)
            }
            TransportMsg::QueueJump { at, to } => {
                // The playhead moves when the engine gets there.
                let to = to.max(0.0);
                self.play_start_beats = to;
                self.continue_beats = to;
                engine.send(EngineCommand::QueueJump {
                    at: self.beats_to_samples(at),
                    to: self.beats_to_samples(to),
                });
                TransportAction::ClearTimeSelection
            }
            TransportMsg::SeekToBeat(beat) => {
                self.place_play_start(beat.max(0.0), engine);
                TransportAction::ClearTimeSelection
            }
            TransportMsg::BpmChanged(text) => {
                self.bpm_text = text;
                TransportAction::None
            }
            TransportMsg::BpmSubmit => {
                // "nan" parses as a number, and would reach every position.
                let typed = self.bpm_text.trim().replace(',', ".");
                match typed.parse::<f64>().ok().filter(|bpm| !bpm.is_nan()) {
                    Some(_) if ctx.perform_tempo_locked => {
                        self.bpm_text = tempo_text(self.bpm);
                        TransportAction::TempoRejected
                    }
                    Some(bpm) => self.set_bpm(bpm, engine),
                    None => {
                        self.bpm_text = tempo_text(self.bpm);
                        TransportAction::None
                    }
                }
            }
            // A wheel turned less than a notch moves nothing.
            TransportMsg::NudgeBpm(0.0) => TransportAction::None,
            TransportMsg::NudgeBpm(delta) => {
                if ctx.perform_tempo_locked {
                    self.bpm_text = tempo_text(self.bpm);
                    return TransportAction::TempoRejected;
                }
                let bpm = self.bpm + delta;
                self.set_bpm(bpm, engine)
            }
            TransportMsg::ToggleMetronome => {
                self.metronome = !self.metronome;
                engine.send(EngineCommand::SetMetronome(self.metronome));
                TransportAction::None
            }
            TransportMsg::SetMetronomeVolume(volume) => {
                self.set_metronome_volume(volume, engine);
                TransportAction::None
            }
            TransportMsg::NudgeMetronomeVolume(step) => {
                self.set_metronome_volume(self.metronome_volume + step, engine);
                TransportAction::None
            }
            TransportMsg::TapTempo(at) => {
                if ctx.perform_tempo_locked {
                    self.taps.clear();
                    return TransportAction::TempoRejected;
                }
                match self.tapped_bpm(at) {
                    Some(bpm) => self.set_bpm(bpm, engine),
                    None => TransportAction::None,
                }
            }
            TransportMsg::ToggleArrangementLoop => {
                self.loop_enabled = !self.loop_enabled;
                engine.send(EngineCommand::SetArrangementLoop(self.loop_enabled));
                if self.loop_enabled {
                    // Enabling the loop adopts an active time selection.
                    if let Some((start, end)) = ctx.time_selection {
                        if end > start {
                            self.loop_start_beats = start;
                            self.loop_end_beats = end;
                        }
                    }
                    self.send_loop_region(engine);
                }
                TransportAction::None
            }
            TransportMsg::SetArrangementLoopRegion {
                start_beats,
                end_beats,
            } => {
                self.loop_start_beats = start_beats;
                self.loop_end_beats = end_beats;
                self.send_loop_region(engine);
                TransportAction::None
            }
            TransportMsg::EngineStopped => {
                // The confirmation of a Stop that a Play has already followed
                // is not a stop on its own and must not move the new playback.
                let stopped_on_its_own = self.playback == PlaybackPhase::Playing;
                self.follow_engine(false);
                if stopped_on_its_own && !ctx.perform_playback_active {
                    self.continue_beats = self.position_beats();
                    self.return_to_play_start(engine);
                }
                TransportAction::None
            }
        }
    }

    /// The signatures the typed text would give, when it changes them. Typing
    /// the signature already in effect before a change removes that change.
    pub fn signature_edit(&self) -> Option<foniq_core::meter::MeterMap> {
        let signature = foniq_core::meter::TimeSignature::parse(self.signature_text.as_deref()?)?;
        let bar = self.meter.position_at(self.play_start_beats).bar;
        let mut meter = self.meter;
        let changed = if bar > 0 && meter.signature_at_bar(bar - 1) == signature {
            meter.remove_change(bar)
        } else {
            meter.set_change(bar, signature)
        };
        changed.then_some(meter)
    }

    fn set_metronome_volume(&mut self, volume: f32, engine: &mut impl EngineHandle) {
        if !volume.is_finite() {
            return;
        }
        // Whole percents, so repeated steps land on round values.
        self.metronome_volume = (volume.clamp(0.0, 2.0) * 100.0).round() / 100.0;
        engine.send(EngineCommand::SetMetronomeVolume(self.metronome_volume));
    }

    /// Records a tap and returns the whole BPM the recent ones average, once
    /// there are two. A pause longer than [`TAP_TIMEOUT`] starts over.
    fn tapped_bpm(&mut self, at: std::time::Instant) -> Option<f64> {
        if self
            .taps
            .last()
            .is_some_and(|last| at.saturating_duration_since(*last) > TAP_TIMEOUT)
        {
            self.taps.clear();
        }
        self.taps.push(at);
        if self.taps.len() > TAPS_AVERAGED {
            self.taps.remove(0);
        }
        let (first, intervals) = (*self.taps.first()?, self.taps.len() - 1);
        let span = at.saturating_duration_since(first).as_secs_f64();
        (intervals > 0 && span > 0.0).then(|| (60.0 * intervals as f64 / span).round())
    }

    fn place_play_start(&mut self, beats: f64, engine: &mut impl EngineHandle) {
        self.play_start_beats = beats;
        self.continue_beats = beats;
        self.return_to_play_start(engine);
    }

    fn return_to_play_start(&mut self, engine: &mut impl EngineHandle) {
        self.position_samples = self.beats_to_samples(self.play_start_beats);
        engine.send(EngineCommand::Seek(self.position_samples));
    }

    /// The engine's playhead is a sample position, so while stopped it is
    /// moved to keep its beat and Play starts from the same place in the song.
    pub fn retempo(&mut self, bpm: f64, engine: &mut impl EngineHandle) {
        let beat = self.position_beats();
        self.bpm = bpm;
        self.bpm_text = tempo_text(bpm);
        engine.send(EngineCommand::SetBpm(bpm));
        if !self.will_play() {
            self.position_samples = self.beats_to_samples(beat);
            engine.send(EngineCommand::Seek(self.position_samples));
        }
    }

    /// Apply a new tempo: clamp, notify the engine, remap the loop
    /// region, and report the change so warped clips can follow.
    fn set_bpm(&mut self, bpm: f64, engine: &mut impl EngineHandle) -> TransportAction {
        if !bpm.is_finite() {
            self.bpm_text = tempo_text(self.bpm);
            return TransportAction::None;
        }
        let bpm = bpm.clamp(20.0, 999.0);
        let old_bpm = self.bpm;
        self.retempo(bpm, engine);
        if self.loop_enabled {
            self.send_loop_region(engine);
        }
        if (bpm - old_bpm).abs() > f64::EPSILON {
            TransportAction::TempoChanged {
                old_bpm,
                new_bpm: bpm,
            }
        } else {
            TransportAction::None
        }
    }

    fn send_loop_region(&self, engine: &mut impl EngineHandle) {
        let start = self.beats_to_samples(self.loop_start_beats);
        let end = self.beats_to_samples(self.loop_end_beats);
        engine.send(EngineCommand::SetArrangementLoopRegion { start, end });
    }
}

/// A tempo as the transport field shows it: decimals only when it has some.
pub(crate) fn tempo_text(bpm: f64) -> String {
    let text = format!("{bpm:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
#[path = "transport_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "transport_signature_tests.rs"]
mod signature_tests;
