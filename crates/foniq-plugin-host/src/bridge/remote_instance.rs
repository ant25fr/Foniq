//! [`PluginInstance`] implementation that forwards every call to a plugin
//! hosted in a `foniq-plugin-bridge` subprocess (see [`super::child`]).
//!
//! The engine and the device wrappers cannot tell a remote instance apart
//! from an in-process one. Everything the audio thread calls goes through
//! memory shared with the bridge (see [`super::shm`]): no lock, no heap call,
//! no pipe, and never a wait longer than the block it plays. A block the
//! plugin does not finish in time is silent; a plugin that stops answering, or
//! dies, silences its device and reports a local processing failure, and the
//! DAW keeps running.

use std::sync::Arc;
use std::time::{Duration, Instant};

use foniq_core::audio_context::DeviceAudioContext;
use foniq_core::effect::ParamDescriptor;
use foniq_core::note_output::NoteOutput;
use foniq_core::routing::{ExternalInputBlock, ExternalInputDescriptor};

use super::child::{BridgeChild, BridgeError};
use super::pipeline::Pipeline;
use super::protocol::*;
use super::shm::{BlockInput, Event, HostPort, AUDIO_SAMPLES, MAX_FRAMES};
use crate::instance::PluginInstance;

const CONTROL_TIMEOUT: Duration = Duration::from_secs(10);
const STATE_TIMEOUT: Duration = Duration::from_secs(30);
/// The shortest wait for a block: the engine cuts blocks down to a single
/// frame at loop wraps and automation steps, and the bridge still needs time
/// to wake.
const MIN_BLOCK_WAIT: Duration = Duration::from_millis(2);
/// What a plugin gets once the callback's time is spent: enough to wake and
/// hand back a short block.
const LAST_WAIT: Duration = Duration::from_micros(300);
/// A render has no deadline to keep, only a hung plugin to give up on.
const OFFLINE_WAIT: Duration = Duration::from_secs(30);
/// A block still unanswered after this long means the plugin is hung.
const HUNG_AFTER: Duration = Duration::from_secs(5);

/// Channels the extra block of delay can carry.
const PIPELINE_CHANNELS: usize = 32;

const ERR_CRASHED: &str = "Plugin crashed or hung in its sandbox process — device bypassed";
const ERR_FAILED: &str = "Plugin failed to process in its sandbox process — device bypassed";

/// The wait a block may take when the callback it belongs to is `due`: what
/// is left of the callback, so that several late plugins do not each wait a
/// whole block. A plugin met when nothing is left still gets time to answer
/// if it is ready.
fn shared_wait(alone: Duration, due: Option<Instant>, now: Instant) -> Duration {
    due.map_or(alone, |due| {
        due.saturating_duration_since(now).max(LAST_WAIT).min(alone)
    })
}

pub struct RemotePluginInstance {
    child: Arc<BridgeChild>,
    port: HostPort,
    name: String,
    descriptors: Vec<ParamDescriptor>,
    /// Each parameter as last set, so reading one never asks the bridge.
    values: Vec<f32>,
    external_inputs: Vec<ExternalInputDescriptor>,
    is_instrument: bool,
    latency: u32,
    /// The plugin asked to be restarted, which the application does away
    /// from the audio thread.
    restart: bool,
    /// Most frames one exchange carries: the plugin's own largest block.
    max_block: usize,
    sample_rate: f64,
    context: Option<DeviceAudioContext>,
    error: Option<&'static str>,
    notes: NoteOutput,
    /// Note-offs a full event ring refused: retried at the next exchange, so
    /// a key the bridge could not hear released does not stay held.
    stranded_offs: u128,
    /// Gestures the ring had no room for, latest value by slot.
    stranded_expressions: [Option<foniq_core::midi_expression::MidiExpression>; 3],
    /// The extra block of delay, when asked for.
    pipeline: Option<Pipeline>,
}

impl RemotePluginInstance {
    /// Build from a successful `Load` exchange and the shared memory the
    /// bridge has mapped. `child` is kept alive by this instance and by the
    /// UI-side handle.
    pub(super) fn new(child: Arc<BridgeChild>, port: HostPort, loaded: &LoadedInfo) -> Self {
        let descriptors = loaded
            .descriptors
            .iter()
            .map(|d| ParamDescriptor {
                name: Box::leak(d.name.clone().into_boxed_str()),
                min: d.min,
                max: d.max,
                default: d.default,
                unit: Box::leak(d.unit.clone().into_boxed_str()),
            })
            .collect();
        child.set_has_gui(loaded.has_gui);
        Self {
            child,
            port,
            name: loaded.name.clone(),
            descriptors,
            values: loaded.values.clone(),
            external_inputs: loaded.external_inputs.clone(),
            is_instrument: loaded.is_instrument,
            latency: loaded.latency,
            restart: false,
            max_block: (loaded.max_buffer_size as usize).clamp(1, MAX_FRAMES),
            sample_rate: loaded.sample_rate,
            context: None,
            error: None,
            notes: NoteOutput::default(),
            stranded_offs: 0,
            stranded_expressions: [None; 3],
            pipeline: None,
        }
    }

    /// Gives the plugin until the next block to answer, its sound leaving
    /// `frames` later; zero answers within the block, with no delay. Called
    /// before the instance reaches the audio thread.
    pub fn set_extra_delay(&mut self, frames: u32) {
        let frames = (frames as usize).min(MAX_FRAMES);
        self.pipeline = (frames > 0).then(|| Pipeline::new(frames, PIPELINE_CHANNELS));
    }

    pub fn child(&self) -> &Arc<BridgeChild> {
        &self.child
    }

    /// Blocks the plugin finished too late to be heard.
    pub fn late_blocks(&self) -> u64 {
        self.port.late_blocks()
    }

    /// How long the audio thread waits for a block of `frames`.
    fn block_wait(&self, frames: usize) -> Duration {
        if self.child.is_offline() {
            return OFFLINE_WAIT;
        }
        let block = if self.sample_rate > 0.0 {
            Duration::from_secs_f64(frames as f64 / self.sample_rate)
        } else {
            Duration::ZERO
        };
        shared_wait(
            block.max(MIN_BLOCK_WAIT),
            foniq_core::audio_deadline::current(),
            Instant::now(),
        )
    }

    fn request(&mut self, req: BridgeRequest, timeout: Duration) -> Option<BridgeResponse> {
        match self.child.request(req, timeout) {
            Ok(response) => Some(response),
            Err(BridgeError::Remote(_)) => None,
            Err(_) => {
                self.error = Some(ERR_CRASHED);
                None
            }
        }
    }

    fn refresh_values(&mut self) {
        if let Some(BridgeResponse::Params(values)) =
            self.request(BridgeRequest::GetParams, CONTROL_TIMEOUT)
        {
            self.values = values;
        }
    }

    /// Whether a block that missed its deadline is still the bridge's:
    /// nothing new goes over until it comes back. A plugin out too long is
    /// given up.
    fn still_out(&mut self) -> bool {
        if !self.port.busy() {
            return false;
        }
        if self.port.waiting_for() >= HUNG_AFTER && !self.child.has_control_request() {
            self.child.abandon();
            self.error = Some(ERR_CRASHED);
        } else {
            self.child.note_silent_block();
        }
        true
    }

    /// Hands `chunk` over, `offset` frames into the call's buffer.
    fn hand_over(
        &mut self,
        chunk: &[f32],
        channels: usize,
        inputs: &[ExternalInputBlock<'_>],
        offset: usize,
    ) {
        self.port.submit(
            chunk,
            channels,
            self.context,
            inputs.iter().map(|input| {
                let start = (offset * input.channels).min(input.samples.len());
                BlockInput {
                    id: input.id.0,
                    channels: input.channels,
                    samples: &input.samples[start..],
                    connected: input.connected,
                }
            }),
        );
    }

    /// Waits for the block that is out, for as long as one of `frames` may
    /// take. False counts it as missed.
    fn answered_in_time(&mut self, frames: usize) -> bool {
        let child = &self.child;
        if self
            .port
            .wait(self.block_wait(frames), || child.is_crashed())
        {
            return true;
        }
        self.port.count_late();
        if self.child.is_offline() || self.child.is_crashed() {
            self.child.abandon();
            self.error = Some(ERR_CRASHED);
        } else {
            self.child.note_silent_block();
        }
        false
    }

    /// Reads the answered block's sound into `audio` and what came with it.
    /// False when the plugin failed to process it.
    fn take_answer(&mut self, audio: &mut [f32], offset: usize) -> bool {
        let reply = self.port.collect(audio, &mut self.notes, offset as u32);
        // What the plugin's editor moved reads back here as it does when the
        // plugin runs in this process.
        let values = &mut self.values;
        self.port.changes(|change| {
            if let Some(known) = values.get_mut(change.index as usize) {
                *known = change.value;
            }
        });
        // Zero counts: a plugin may drop its lookahead.
        self.latency = reply.latency;
        self.restart = reply.restart;
        if !reply.ok {
            self.error = Some(ERR_FAILED);
        }
        reply.ok
    }

    /// One exchange of at most `max_block` frames, `offset` frames into the
    /// call's buffer. False when the rest of the call must stay silent.
    fn exchange(
        &mut self,
        chunk: &mut [f32],
        channels: usize,
        inputs: &[ExternalInputBlock<'_>],
        offset: usize,
    ) -> bool {
        // The sound of a block that missed its deadline is of no use.
        if self.still_out() {
            return false;
        }
        let frames = chunk.len() / channels;
        self.hand_over(chunk, channels, inputs, offset);
        self.answered_in_time(frames) && self.take_answer(chunk, offset)
    }

    /// The same with the extra block of delay: the answer to the last block
    /// joins the queue, this one goes over, and the oldest sound comes back.
    fn exchange_delayed(
        &mut self,
        pipeline: &mut Pipeline,
        chunk: &mut [f32],
        channels: usize,
        inputs: &[ExternalInputBlock<'_>],
        offset: usize,
    ) -> bool {
        let frames = chunk.len() / channels;
        pipeline.prepare(channels);
        if let Some(awaited) = pipeline.awaited.take() {
            if self.answered_in_time(awaited) {
                let samples = awaited * channels;
                if !self.take_answer(&mut pipeline.answered[..samples], offset) {
                    return false;
                }
                pipeline.push_answered(awaited);
            } else {
                pipeline.push_silence(awaited);
            }
        }
        if self.still_out() {
            pipeline.push_silence(frames);
        } else {
            self.hand_over(chunk, channels, inputs, offset);
            pipeline.awaited = Some(frames);
        }
        pipeline.pop(chunk);
        self.error.is_none()
    }
}

/// Metadata returned by a successful `Load` exchange.
pub struct LoadedInfo {
    pub name: String,
    pub is_instrument: bool,
    pub has_gui: bool,
    pub latency: u32,
    pub descriptors: Vec<ParamDescriptorWire>,
    pub values: Vec<f32>,
    pub external_inputs: Vec<ExternalInputDescriptor>,
    pub sample_rate: f64,
    pub max_buffer_size: u32,
}

impl PluginInstance for RemotePluginInstance {
    fn external_inputs(&self) -> &[ExternalInputDescriptor] {
        &self.external_inputs
    }

    /// The rate the bridge activated the plugin at, so the engine can flag a
    /// device left behind by a sample-rate change like it does in-process.
    fn activation_sample_rate(&self) -> Option<u32> {
        (self.sample_rate > 0.0).then_some(self.sample_rate as u32)
    }

    fn process_with_inputs(
        &mut self,
        buffer: &mut [f32],
        channels: usize,
        inputs: &[ExternalInputBlock<'_>],
    ) {
        self.notes.clear();
        if self.child.is_crashed() {
            buffer.fill(0.0);
            self.error = Some(ERR_CRASHED);
            return;
        }
        // A full ring may have refused a note-off: the next block carries it
        // as soon as the bridge has consumed the queued events, so the
        // released key does not stay held.
        let channels = channels.clamp(1, AUDIO_SAMPLES);
        let mut step = self.max_block.min(AUDIO_SAMPLES / channels).max(1);
        // The queue is put back whatever happens, so it is taken out only
        // while this call lasts. Blocks it cannot carry go straight.
        let mut pipeline = self.pipeline.take();
        if let Some(carried) = pipeline
            .as_ref()
            .filter(|pipeline| channels <= pipeline.channel_room())
        {
            step = step.min(carried.delay());
        }
        let mut offset = 0;
        let mut remaining = buffer;
        while remaining.len() >= channels {
            let frames = (remaining.len() / channels).min(step);
            let (chunk, rest) = std::mem::take(&mut remaining).split_at_mut(frames * channels);
            while self.stranded_offs != 0 {
                let pitch = self.stranded_offs.trailing_zeros() as u8;
                if !self.port.push(Event::NoteOff { pitch, frame: 0 }) {
                    break;
                }
                self.stranded_offs &= !(1u128 << pitch);
            }
            for slot in &mut self.stranded_expressions {
                let Some(expression) = *slot else {
                    continue;
                };
                if !self.port.push(Event::Expression {
                    bytes: expression.bytes(),
                }) {
                    break;
                }
                *slot = None;
            }
            let heard = match pipeline
                .as_mut()
                .filter(|pipeline| channels <= pipeline.channel_room())
            {
                Some(pipeline) => self.exchange_delayed(pipeline, chunk, channels, inputs, offset),
                None => self.exchange(chunk, channels, inputs, offset),
            };
            if !heard {
                chunk.fill(0.0);
                rest.fill(0.0);
                break;
            }
            offset += frames;
            remaining = rest;
        }
        self.pipeline = pipeline;
    }

    fn set_audio_context(&mut self, context: DeviceAudioContext) {
        self.context = Some(context);
    }

    fn processing_failure_is_local(&self) -> bool {
        // A crashed sandboxed plugin only silences its own device.
        true
    }

    fn processing_recovery_requested(&self) -> bool {
        false
    }

    fn reconfiguration_requested(&self) -> bool {
        self.restart && !self.child.is_crashed()
    }

    fn stop_for_reconfiguration(&mut self) {
        self.stop_processing();
    }

    fn reconfigure_on_main_thread(&mut self) -> Result<(), String> {
        // Asked once: a plugin that cannot restart must not be asked forever.
        self.restart = false;
        match self
            .child
            .request(BridgeRequest::Reconfigure, STATE_TIMEOUT)
        {
            Ok(BridgeResponse::Reconfigured {
                latency,
                external_inputs,
            }) => {
                self.latency = latency;
                self.external_inputs = external_inputs;
                self.error = None;
                Ok(())
            }
            Ok(_) => Err(format!("{} answered out of turn", self.name)),
            Err(error) => Err(format!("{} could not restart: {error}", self.name)),
        }
    }

    fn processing_configuration_valid(&self) -> bool {
        !self.child.is_crashed()
    }

    fn latency_samples(&self) -> u32 {
        let extra = self.pipeline.as_ref().map_or(0, Pipeline::delay);
        self.latency + extra as u32
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn param_count(&self) -> usize {
        self.descriptors.len()
    }

    fn param_descriptors_vec(&self) -> Vec<ParamDescriptor> {
        self.descriptors.clone()
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        if index >= self.descriptors.len() {
            return false;
        }
        let sent = self.port.push(Event::Param {
            index: index as u32,
            value,
        });
        if let Some(known) = self.values.get_mut(index).filter(|_| sent) {
            *known = value;
        }
        sent
    }

    fn get_param(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    fn process_audio(&mut self, buffer: &mut [f32], channels: usize) {
        self.process_with_inputs(buffer, channels, &[]);
    }

    fn note_on(&mut self, pitch: u8, velocity: u8) {
        self.note_on_at(pitch, velocity, 0);
    }

    fn note_off(&mut self, pitch: u8) {
        self.note_off_at(pitch, 0);
    }

    fn note_on_at(&mut self, pitch: u8, velocity: u8, frame_offset: u32) {
        self.port.push(Event::NoteOn {
            pitch,
            velocity,
            frame: frame_offset,
        });
    }

    fn note_off_at(&mut self, pitch: u8, frame_offset: u32) {
        if !self.port.push(Event::NoteOff {
            pitch,
            frame: frame_offset,
        }) {
            // The ring was full: keep the release, the next block carries it.
            // A pitch past MIDI's range has no note to release.
            self.stranded_offs |= 1u128.checked_shl(u32::from(pitch)).unwrap_or(0);
        }
    }

    fn expression(&mut self, expression: foniq_core::midi_expression::MidiExpression) {
        let expression = expression.clamped();
        if !self.port.push(Event::Expression {
            bytes: expression.bytes(),
        }) {
            // The ring was full: the next block sends the latest value.
            self.stranded_expressions[expression.slot()] = Some(expression);
        } else {
            self.stranded_expressions[expression.slot()] = None;
        }
    }

    fn reset(&mut self) {
        self.stranded_offs = 0;
        if let Some(pipeline) = &mut self.pipeline {
            pipeline.restart();
        }
        self.port.push(Event::Reset);
        self.port.ring();
    }

    fn note_output(&self) -> Option<&NoteOutput> {
        Some(&self.notes)
    }

    fn save_state(&mut self) -> Option<Vec<u8>> {
        match self.request(BridgeRequest::SaveState, STATE_TIMEOUT) {
            Some(BridgeResponse::State(data)) => data,
            _ => None,
        }
    }

    fn load_state(&mut self, data: &[u8]) -> bool {
        let loaded = matches!(
            self.request(
                BridgeRequest::LoadState {
                    data: data.to_vec()
                },
                STATE_TIMEOUT
            ),
            Some(BridgeResponse::Bool(true))
        );
        if loaded {
            self.refresh_values();
        }
        loaded
    }

    fn is_instrument(&self) -> bool {
        self.is_instrument
    }

    fn prepare(&mut self, sample_rate: f64, max_buffer_size: u32) {
        self.sample_rate = sample_rate;
        // One round trip per engine block where the plugin can take it.
        self.max_block = (max_buffer_size as usize).clamp(1, MAX_FRAMES);
        let _ = self.request(
            BridgeRequest::Prepare {
                sample_rate,
                max_buffer_size,
            },
            CONTROL_TIMEOUT,
        );
    }

    fn activate(&mut self) -> bool {
        matches!(
            self.request(BridgeRequest::Activate, CONTROL_TIMEOUT),
            Some(BridgeResponse::Bool(true)) | Some(BridgeResponse::Unit)
        )
    }

    fn take_processing_error(&mut self) -> Option<&'static str> {
        self.error.take()
    }

    fn stop_processing(&mut self) {
        self.port.push(Event::StopProcessing);
        self.port.ring();
    }

    fn deactivate(&mut self) {
        let _ = self.request(BridgeRequest::Deactivate, CONTROL_TIMEOUT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_plugins_share_one_block_of_waiting() {
        let block = Duration::from_millis(5);
        let now = Instant::now();
        // Rendering offline, or outside a live callback, each has the block.
        assert_eq!(shared_wait(block, None, now), block);
        let due = Some(now + block);
        assert_eq!(shared_wait(block, due, now), block);
        let later = now + Duration::from_millis(4);
        assert_eq!(shared_wait(block, due, later), Duration::from_millis(1));
        assert_eq!(shared_wait(block, due, now + block * 2), LAST_WAIT);
    }
}
