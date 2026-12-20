//! Real-time CPAL callback adapter and sample-format conversion.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::audio_input::AudioInputBridge;
use cpal::traits::DeviceTrait;
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use foniq_engine::engine::{AudioEngine, AudioProcessBlock};

use crate::stream_config::StreamOpenError;

use super::output_dither::{dither_bits, OutputDither};
use super::{AudioStreamError, AudioStreamEvent, StreamEventReporter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CallbackAction {
    Process,
    SilenceAndYield,
}

#[derive(Clone, Default)]
pub(super) struct StreamHealth(Arc<AtomicBool>);

impl StreamHealth {
    pub(super) fn mark_failed(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub(super) fn callback_action(&self) -> CallbackAction {
        if self.0.load(Ordering::Acquire) {
            CallbackAction::SilenceAndYield
        } else {
            CallbackAction::Process
        }
    }
}

/// What is measured of the output, lock-free for both threads: the smoothed
/// fraction of each buffer deadline the callback spends, as basis points, and
/// how often the output ran dry.
#[derive(Clone)]
pub(super) struct StreamCpuLoad {
    load: Arc<AtomicU32>,
    /// The underruns ALSA had reported before this output existed.
    underruns_before: u64,
}

impl Default for StreamCpuLoad {
    fn default() -> Self {
        Self {
            load: Arc::default(),
            underruns_before: cpal::ALSA_OUTPUT_UNDERRUNS.load(Ordering::Relaxed),
        }
    }
}

impl StreamCpuLoad {
    /// Every underrun ALSA reported since this output was made, whatever the
    /// buffer size. Zero on other hosts, which do not report them.
    pub(super) fn dropouts(&self) -> u32 {
        let now = cpal::ALSA_OUTPUT_UNDERRUNS.load(Ordering::Relaxed);
        u32::try_from(now.saturating_sub(self.underruns_before)).unwrap_or(u32::MAX)
    }

    pub(super) fn record(&self, elapsed: Duration, frames: usize, sample_rate: u32) {
        let instantaneous = callback_load_basis_points(elapsed, frames, sample_rate);
        let previous = self.load.load(Ordering::Relaxed);
        let smoothed = if previous == 0 {
            instantaneous
        } else {
            (previous.saturating_mul(4) + instantaneous) / 5
        };
        self.load.store(smoothed, Ordering::Relaxed);
    }

    pub(super) fn percent(&self) -> f32 {
        self.load.load(Ordering::Relaxed) as f32 / 100.0
    }
}

pub(super) struct OutputCallback {
    engine_slot: Arc<Mutex<Option<AudioEngine>>>,
    health: StreamHealth,
    cpu_load: StreamCpuLoad,
    channels: usize,
    buffer_frames: u32,
    scratch_frames: u32,
    sample_rate: u32,
    rt_state: Option<Result<audio_thread_priority::RtPriorityHandle, ()>>,
    /// The thread ran past its realtime budget once; it now sleeps after
    /// every block so the kernel never reaches the limit that kills it.
    overran: bool,
    input_bridge: Arc<AudioInputBridge>,
    input_scratch: Vec<f32>,
    resample_scratch: Vec<f32>,
    /// The engine panicked while rendering: it is left alone from then on,
    /// the output is silent, and the interface was told once.
    engine_failed: bool,
    reporter: Option<StreamEventReporter>,
    #[cfg(test)]
    panic_for_test: bool,
}

/// What the interface reads when the engine stopped on an internal error.
pub(super) const ENGINE_PANIC_MESSAGE: &str =
    "The audio engine stopped on an internal error. Your project is safe: save it, then restart Foniq.";

impl OutputCallback {
    pub(super) fn new(
        engine_slot: Arc<Mutex<Option<AudioEngine>>>,
        cpu_load: StreamCpuLoad,
        channels: usize,
        buffer_frames: u32,
        scratch_frames: u32,
        sample_rate: u32,
        input_bridge: Arc<AudioInputBridge>,
    ) -> Self {
        Self {
            engine_slot,
            health: StreamHealth::default(),
            cpu_load,
            channels,
            buffer_frames,
            scratch_frames,
            sample_rate,
            rt_state: None,
            overran: false,
            input_bridge,
            input_scratch: vec![0.0; scratch_frames as usize * channels],
            resample_scratch: vec![0.0; scratch_frames as usize * channels],
            engine_failed: false,
            reporter: None,
            #[cfg(test)]
            panic_for_test: false,
        }
    }

    /// Renders one buffer, never letting a panic out of the audio thread:
    /// one that escapes would end the stream and poison the engine's lock.
    fn render_guarded(&mut self, data: &mut [f32]) -> bool {
        if self.engine_failed {
            return false;
        }
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.render(data))) {
            Ok(processed) => processed,
            Err(_) => {
                self.engine_failed = true;
                data.fill(0.0);
                if let Some(reporter) = &self.reporter {
                    reporter.report(AudioStreamEvent::Error(ENGINE_PANIC_MESSAGE.into()));
                }
                eprintln!("foniq: the audio engine panicked; output silenced");
                false
            }
        }
    }

    /// The engine's part of a buffer: whether it rendered one.
    fn render(&mut self, data: &mut [f32]) -> bool {
        let mut processed = false;
        if let Ok(mut guard) = self.engine_slot.try_lock() {
            #[cfg(test)]
            if self.panic_for_test {
                panic!("injected engine panic");
            }
            if let Some(engine) = guard.as_mut() {
                let output_position = engine.output_position_samples();
                let arrangement_position = engine.arrangement_position_samples();
                let live_input = self.input_scratch.get_mut(..data.len()).map(|scratch| {
                    let target = self.input_bridge.clock_output(
                        scratch,
                        self.channels,
                        output_position,
                        arrangement_position,
                    );
                    (target, &*scratch)
                });
                if live_input.is_none() {
                    self.input_bridge.report_overflow();
                }
                let resample_source = self.input_bridge.resample_source_track_raw();
                let resample_scratch = self.resample_scratch.get_mut(..data.len());
                if resample_source.is_some() && resample_scratch.is_none() {
                    self.input_bridge.report_overflow();
                }
                let mut block = AudioProcessBlock::new(data, self.channels);
                if let Some((Some(target), input)) = live_input {
                    block = block.with_live_input(target, input);
                }
                if let (Some(source), Some(capture)) = (resample_source, resample_scratch) {
                    block = block.with_track_output_capture(source, capture);
                }
                engine.process_block(block);
                // A take waiting for its count-in starts where that ended.
                let counted = engine.take_count_in_end();
                if let Some(from) = counted {
                    self.input_bridge.end_count_in(from, arrangement_position);
                }
                if resample_source.is_some() {
                    let skipped = counted.unwrap_or(0);
                    if let Some(capture) = self
                        .resample_scratch
                        .get(skipped * self.channels..data.len())
                    {
                        self.input_bridge.capture_track_output(
                            capture,
                            self.channels,
                            output_position + skipped as u64,
                            arrangement_position,
                        );
                    }
                }
                processed = true;
            }
        }
        processed
    }

    fn process(&mut self, data: &mut [f32]) {
        if self.health.callback_action() == CallbackAction::SilenceAndYield {
            if let Some(Ok(handle)) = self.rt_state.take() {
                if let Err(error) =
                    audio_thread_priority::demote_current_thread_from_real_time(handle)
                {
                    eprintln!("foniq: failed to demote disconnected audio thread: {error}");
                }
            }
            data.fill(0.0);
            // ALSA can hot-loop callbacks after a USB device disappears.
            std::thread::sleep(Duration::from_millis(10));
            return;
        }
        if self.rt_state.is_none() {
            self.rt_state = Some(
                match audio_thread_priority::promote_current_thread_to_real_time(
                    self.buffer_frames,
                    self.sample_rate,
                ) {
                    Ok(handle) => {
                        crate::realtime::guard_current_thread();
                        eprintln!("foniq: audio thread promoted to realtime");
                        Ok(handle)
                    }
                    Err(error) => {
                        eprintln!("foniq: failed to promote audio thread: {error}");
                        Err(())
                    }
                },
            );
        }

        if crate::realtime::take_overrun() && !self.overran {
            self.overran = true;
            eprintln!(
                "foniq: an audio block took longer than the buffer; resting briefly after each block from now on"
            );
        }

        let started = Instant::now();
        // Devices that wait on another process share this block's time.
        let frames = data.len() / self.channels.max(1);
        let _deadline = foniq_core::audio_deadline::until(
            started + Duration::from_secs_f64(frames as f64 / f64::from(self.sample_rate.max(1))),
        );
        let processed = self.render_guarded(data);
        if processed {
            // Never hand the device NaN or infinity: some drivers turn
            // either into a full-scale burst.
            for sample in data.iter_mut() {
                if !sample.is_finite() {
                    *sample = 0.0;
                }
            }
        } else {
            data.fill(0.0);
        }
        self.cpu_load.record(
            started.elapsed(),
            data.len() / self.channels,
            self.sample_rate,
        );
        if self.overran {
            std::thread::sleep(crate::realtime::OVERRUN_REST);
        }
    }
}

const CONSERVATIVE_SCRATCH_FRAMES: u32 = 16_384;

/// Preallocate conversion scratch on the UI thread. Some backends report an
/// unbounded maximum, so cap that hint at a generous callback size while never
/// shrinking below the explicitly requested buffer.
pub(super) fn scratch_buffer_frames(
    requested_frames: Option<u32>,
    supported: &SupportedBufferSize,
) -> u32 {
    let requested = requested_frames.unwrap_or(512);
    let reported = match supported {
        SupportedBufferSize::Range { max, .. } => (*max).min(CONSERVATIVE_SCRATCH_FRAMES),
        SupportedBufferSize::Unknown => CONSERVATIVE_SCRATCH_FRAMES,
    };
    requested.max(reported).max(1)
}

pub(super) fn build_output_stream_for_format(
    device: &cpal::Device,
    config: &StreamConfig,
    sample_format: SampleFormat,
    callback: OutputCallback,
    event_reporter: StreamEventReporter,
) -> Result<cpal::Stream, AudioStreamError> {
    macro_rules! build {
        (f32) => {
            build_f32_stream(device, config, callback, event_reporter)?
        };
        ($sample:ty) => {
            build_converting_stream::<$sample>(device, config, callback, event_reporter)?
        };
    }
    let stream = dispatch_sample_format!(sample_format, build, |format| {
        AudioStreamError::from(StreamOpenError::Unsupported(format!(
            "audio output sample format {format} is not supported"
        )))
    });
    Ok(stream)
}

fn build_f32_stream(
    device: &cpal::Device,
    config: &StreamConfig,
    mut callback: OutputCallback,
    event_reporter: StreamEventReporter,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let health = callback.health.clone();
    callback.reporter = Some(event_reporter.clone());
    device.build_output_stream(
        config,
        move |data: &mut [f32], _info| callback.process(data),
        move |error| report_stream_error(&health, &event_reporter, error),
        None,
    )
}

fn build_converting_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut callback: OutputCallback,
    event_reporter: StreamEventReporter,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample + FromSample<f32>,
{
    let mut scratch = vec![0.0; callback.scratch_frames as usize * callback.channels];
    // Whole-number devices get the mix rounded with a little noise, which
    // keeps quiet passages and fades free of rounding distortion.
    let mut dither = dither_bits(T::FORMAT).map(OutputDither::new);
    let health = callback.health.clone();
    callback.reporter = Some(event_reporter.clone());
    device.build_output_stream(
        config,
        move |data: &mut [T], _info| {
            // A backend violating its advertised maximum must not force an
            // allocation on the real-time thread. Silence that callback.
            let Some(scratch) = scratch.get_mut(..data.len()) else {
                data.fill(T::from_sample(0.0));
                return;
            };
            callback.process(&mut *scratch);
            if let Some(dither) = dither.as_mut() {
                dither.apply(scratch);
            }
            for (output, sample) in data.iter_mut().zip(scratch.iter()) {
                *output = T::from_sample(*sample);
            }
        },
        move |error| report_stream_error(&health, &event_reporter, error),
        None,
    )
}

fn report_stream_error(
    health: &StreamHealth,
    reporter: &StreamEventReporter,
    error: cpal::StreamError,
) {
    health.mark_failed();
    reporter.report(AudioStreamEvent::Error(error.to_string()));
    eprintln!("foniq: audio stream error: {error}");
}

pub(super) fn callback_load_basis_points(
    elapsed: Duration,
    frames: usize,
    sample_rate: u32,
) -> u32 {
    if frames == 0 || sample_rate == 0 {
        return 0;
    }
    let deadline_seconds = frames as f64 / sample_rate as f64;
    ((elapsed.as_secs_f64() / deadline_seconds) * 10_000.0)
        .round()
        .clamp(0.0, 99_900.0) as u32
}

#[cfg(test)]
#[path = "callback_tests.rs"]
mod tests;
