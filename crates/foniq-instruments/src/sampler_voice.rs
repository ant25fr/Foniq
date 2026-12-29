//! One voice of the sampler: a play head through the sample, forwards or
//! backwards, looping with a crossfade, into the synth's filter, with an
//! envelope each for level and cutoff.

use foniq_core::audio_buffer::DecodedAudio;

use crate::envelope::{Envelope, Times};
use crate::sampler_params::filter_type;
use crate::synth_filter::{Coefficients, Outputs, Svf};

/// A moving cutoff is worked out again every this many samples.
const CONTROL_FRAMES: u8 = 8;
/// The second stage of the 24 dB low-pass adds slope, not more resonance.
const BUTTERWORTH_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// The part of the sample a note plays, in source frames.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub start: f64,
    pub end: f64,
    /// The loop inside `start..end`, when looping.
    pub looped: Option<(f64, f64)>,
    pub reverse: bool,
    /// Source frames the loop's ends blend over.
    pub crossfade: f64,
}

/// Playing through at one speed and sounding at another.
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    /// How fast the sample goes by, against its own speed.
    pub speed: f64,
    /// Half a grain's length, in host frames.
    pub half: u32,
    /// How many grains overlap, from 2 to `MAX_GRAINS`.
    pub density: usize,
    /// Where a frozen play head stands, 0 to 1 of the part played.
    pub frozen: Option<f64>,
    /// How far a new grain may stray from the play head, in the sample's
    /// own seconds.
    pub motion_seconds: f32,
}

/// The most grains a voice overlaps.
pub const MAX_GRAINS: usize = 8;

/// A read head moving at the note's pitch, faded in and out over its life.
#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    position: f64,
    age: u32,
    /// Zero marks a free place.
    length: u32,
}

/// The grains a stretched voice overlaps while its play head moves at the
/// stretch's speed.
#[derive(Clone, Copy, Debug)]
struct Grains {
    all: [Grain; MAX_GRAINS],
    /// Frames since the last grain started.
    since: u32,
}

/// The time constant a taken over voice's last level dies away with.
const DECLICK_SECONDS: f32 = 0.002;

/// The length of a grain and the frames from one to the next: a whole number
/// of steps, so the windows of a steady cloud add up evenly.
fn grain_timing(stretch: Stretch) -> (u32, u32) {
    let density = stretch.density.clamp(2, MAX_GRAINS) as u32;
    let hop = (stretch.half.saturating_mul(2) / density).max(1);
    (hop.saturating_mul(density), hop)
}

impl Grains {
    /// A cloud already in full swing at `position`, so a note starts at once
    /// with its attack whole.
    fn starting(position: f64, stretch: Stretch) -> Self {
        let (length, hop) = grain_timing(stretch);
        let mut all = [Grain::default(); MAX_GRAINS];
        for (n, grain) in all.iter_mut().take((length / hop) as usize).enumerate() {
            *grain = Grain {
                position,
                age: n as u32 * hop,
                length,
            };
        }
        Self { all, since: 0 }
    }
}

/// What every voice shares for one sample.
pub struct Frame<'a> {
    pub audio: &'a DecodedAudio,
    pub region: Region,
    /// Source frames a host frame at the root note.
    pub base_speed: f64,
    /// Semitones from the root the tuning and LFO add.
    pub offset_semitones: f32,
    pub end_fade_frames: f64,
    /// Host frames a one-shot fades out over before its end: its release,
    /// which note-offs never reach.
    pub one_shot_fade_frames: f64,
    pub filter_type: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub sample_rate: f32,
    pub coefficients: Coefficients,
    pub filter_env: f32,
    pub cutoff_octaves: f32,
    pub stretch: Option<Stretch>,
    pub amp_times: Times,
    pub filter_times: Times,
}

/// Linear interpolation of one channel at a fractional source frame.
fn read(audio: &DecodedAudio, position: f64, channel: usize) -> f32 {
    let channels = audio.num_channels();
    if channels == 0 || position < 0.0 {
        return 0.0;
    }
    let channel = channel.min(channels - 1);
    let index = position as usize;
    let fraction = (position - index as f64) as f32;
    let a = audio.sample(channel, index);
    let b = audio.sample(channel, index + 1);
    a + fraction * (b - a)
}

/// Where `position` falls in `region`: back round its loop, as it is, or
/// nowhere once past the part played.
fn folded(position: f64, region: Region) -> Option<f64> {
    match region.looped {
        Some((loop_start, loop_end)) if region.reverse && position < loop_start => {
            let over = (loop_start - position) % (loop_end - loop_start);
            Some(if over > 0.0 {
                loop_end - over
            } else {
                loop_start
            })
        }
        Some((loop_start, loop_end)) if !region.reverse && position >= loop_end => {
            Some(loop_start + (position - loop_start) % (loop_end - loop_start))
        }
        Some(_) => Some(position),
        None => (position >= region.start && position < region.end).then_some(position),
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SamplerVoice {
    pub pitch: u8,
    /// The note count when this voice started; smallest is oldest.
    pub age: u64,
    pub one_shot: bool,
    /// Which sample it plays: 0 is the sampler's main one, `n` the zone `n - 1`.
    pub zone: u8,
    /// Which slice it plays: 0 is none, `n` the slice `n - 1`.
    pub slice: u8,
    gain: f32,
    position: f64,
    /// The sounding pitch in semitones from the root, gliding to the note.
    current: f32,
    target: f32,
    glide_step: f32,
    glide_left: u32,
    /// The pitch, in semitones, that `speed` was worked out for.
    speed_for: f32,
    speed: f64,
    amp: Envelope,
    filter_env: Envelope,
    /// `[stage][channel]`.
    filters: [[Svf; 2]; 2],
    moved: Option<(Coefficients, u8)>,
    grains: Option<Grains>,
    /// The state of the grains' scatter, seeded by the note's place in line,
    /// so a render repeats.
    noise: u32,
    /// Whether its key has been let go, which a one-shot plays past.
    pub key_up: bool,
    /// What it last put out, and what is left of it since a new note took
    /// the voice over while it sounded.
    last: [f32; 2],
    ghost: [f32; 2],
    /// A setting moved what the voice reads: the next sample starts from the
    /// last one and fades to the new one.
    jumped: bool,
    /// Left outside the part played: only the fading ghost is heard, then the
    /// voice stops.
    cut: bool,
}

impl SamplerVoice {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        pitch: u8,
        semitones: f32,
        gain: f32,
        age: u64,
        from: Option<f32>,
        glide_frames: u32,
        one_shot: bool,
        region: Region,
        zone: u8,
    ) {
        // The read head is about to jump: the level it leaves fades out.
        self.ghost = if self.amp.active() {
            self.last
        } else {
            [0.0; 2]
        };
        self.jumped = false;
        self.cut = false;
        self.zone = zone;
        self.slice = 0;
        self.grains = None;
        self.key_up = false;
        // Odd, so the generator never sticks at zero.
        self.noise = (age as u32).wrapping_mul(0x9e37_79b9) | 1;
        if !self.amp.active() {
            self.filters = [[Svf::default(); 2]; 2];
        }
        self.pitch = pitch;
        self.age = age;
        self.gain = gain;
        self.one_shot = one_shot;
        self.position = if region.reverse {
            region.end - 1.0
        } else {
            region.start
        };
        self.target = semitones;
        match from {
            Some(from) if glide_frames > 0 => {
                self.current = from;
                self.glide_left = glide_frames;
                self.glide_step = (semitones - from) / glide_frames as f32;
            }
            _ => {
                self.current = semitones;
                self.glide_left = 0;
            }
        }
        self.amp.trigger();
        self.filter_env.trigger();
    }

    pub fn release(&mut self) {
        self.amp.release();
        self.filter_env.release();
    }

    pub fn active(&self) -> bool {
        self.amp.active()
    }

    pub fn released(&self) -> bool {
        self.amp.released()
    }

    /// What the voice reads is about to change under it.
    pub fn jump(&mut self) {
        self.jumped = true;
    }

    pub fn stop(&mut self) {
        self.amp = Envelope::default();
        self.filter_env = Envelope::default();
    }

    /// Calls `head` with each place the voice reads, in source frames, and
    /// how much of it is heard: its grains, or else its play head.
    pub fn heads(&self, region: Region, mut head: impl FnMut(f64, f32)) {
        match &self.grains {
            Some(grains) => {
                for grain in grains.all.iter().filter(|grain| grain.length > 0) {
                    let turn = grain.age as f32 / grain.length as f32;
                    let window = (turn.min(1.0) * std::f32::consts::PI).sin().powi(2);
                    if let Some(position) = folded(grain.position, region) {
                        head(position, window);
                    }
                }
            }
            None => head(self.position, 1.0),
        }
    }

    /// The sample at `position`, blended near a loop's end with what lies a
    /// loop's length the other way, so the wrap is seamless.
    fn source(position: f64, frame: &Frame, channel: usize) -> f32 {
        let here = read(frame.audio, position, channel);
        let Some((loop_start, loop_end)) = frame.region.looped else {
            return here;
        };
        let length = loop_end - loop_start;
        let fade = frame.region.crossfade;
        if fade <= 0.0 {
            return here;
        }
        let (t, other) = if frame.region.reverse {
            ((loop_start + fade - position) / fade, position + length)
        } else {
            ((position - (loop_end - fade)) / fade, position - length)
        };
        if t <= 0.0 {
            return here;
        }
        let t = t.min(1.0) as f32;
        here * (1.0 - t) + read(frame.audio, other, channel) * t
    }

    /// What a grain hears at `position`: the loop goes round, and nothing
    /// lies past the part played.
    fn grain(position: f64, frame: &Frame, channel: usize) -> f32 {
        match folded(position, frame.region) {
            Some(position) => Self::source(position, frame, channel),
            None => 0.0,
        }
    }

    /// Both channels of a stretched voice, moving its grains on by `pitch`
    /// source frames.
    fn stretched(&mut self, frame: &Frame, stretch: Stretch, pitch: f64) -> [f32; 2] {
        let position = self.position;
        let grains = self
            .grains
            .get_or_insert_with(|| Grains::starting(position, stretch));
        for grain in &mut grains.all {
            if grain.age >= grain.length {
                *grain = Grain::default();
            }
        }
        let (length, hop) = grain_timing(stretch);
        if grains.since >= hop {
            grains.since = 0;
            let mut start = position;
            if stretch.motion_seconds > 0.0 {
                // xorshift32, from -1 to 1.
                self.noise ^= self.noise << 13;
                self.noise ^= self.noise >> 17;
                self.noise ^= self.noise << 5;
                let chance = f64::from(self.noise) / f64::from(u32::MAX) * 2.0 - 1.0;
                let stray =
                    chance * f64::from(stretch.motion_seconds) * f64::from(frame.audio.sample_rate);
                let last = (frame.region.end - 1.0).max(frame.region.start);
                start = (start + stray).clamp(frame.region.start, last);
            }
            // A free place, or else the grain nearest its end.
            let place = grains
                .all
                .iter_mut()
                .min_by_key(|grain| grain.length.saturating_sub(grain.age));
            if let Some(grain) = place {
                *grain = Grain {
                    position: start,
                    age: 0,
                    length,
                };
            }
        }
        grains.since = grains.since.saturating_add(1);

        let step = if frame.region.reverse { -pitch } else { pitch };
        let mut out = [0.0f32; 2];
        let mut weight = 0.0f32;
        for grain in grains.all.iter_mut().filter(|grain| grain.length > 0) {
            let turn = grain.age as f32 / grain.length as f32;
            let window = (turn * std::f32::consts::PI).sin().powi(2);
            if window > 0.0 {
                for (channel, sample) in out.iter_mut().enumerate() {
                    *sample += Self::grain(grain.position, frame, channel) * window;
                }
                weight += window;
            }
            grain.position += step;
            grain.age += 1;
        }
        // Shared out by the windows' sum, so the level holds while the length
        // or the density changes.
        if weight > 0.0 {
            out.map(|sample| sample / weight)
        } else {
            out
        }
    }

    fn filter(&mut self, channel: usize, input: f32, c: Coefficients, kind: usize) -> f32 {
        let first: Outputs = self.filters[0][channel].process(input, c);
        match kind {
            filter_type::LP24 => {
                self.filters[1][channel]
                    .process(first.low, c.with_q(BUTTERWORTH_Q))
                    .low
            }
            filter_type::HP12 => first.high,
            filter_type::BP12 => first.band,
            _ => first.low,
        }
    }

    pub fn generate(&mut self, frame: &Frame) -> (f32, f32) {
        let level = self.amp.tick(&frame.amp_times);
        let opening = self.filter_env.tick(&frame.filter_times);
        if self.glide_left > 0 {
            self.current += self.glide_step;
            self.glide_left -= 1;
            if self.glide_left == 0 {
                self.current = self.target;
            }
        }
        let semitones = self.current + frame.offset_semitones;
        if semitones != self.speed_for || self.speed == 0.0 {
            self.speed_for = semitones;
            self.speed = f64::from(semitones / 12.0).exp2();
        }
        let pitch = frame.base_speed * self.speed;
        // How fast the play head goes: with the pitch, unless stretching.
        let frozen = frame.stretch.and_then(|stretch| {
            let at = stretch.frozen?;
            // Room for two grains' reading, so the far end still sounds.
            let span = f64::from(stretch.half) * 2.0 * pitch;
            Some((at, span))
        });
        let speed = frame.stretch.map_or(pitch, |stretch| {
            frame.base_speed * if frozen.is_some() { 0.0 } else { stretch.speed }
        });
        let region = frame.region;
        if let Some((at, span)) = frozen {
            let room = (region.end - region.start - span).max(0.0);
            self.position = if region.reverse {
                (region.start + span + at * room).min(region.end - 1.0)
            } else {
                region.start + at * room
            }
            .max(region.start);
        }
        let mut gain = level * self.gain;
        if region.looped.is_none() && frozen.is_none() {
            let left = if region.reverse {
                self.position - region.start
            } else {
                region.end - self.position
            } / speed;
            let fade = if self.one_shot {
                frame.one_shot_fade_frames
            } else {
                frame.end_fade_frames
            };
            gain *= (left / fade).clamp(0.0, 1.0) as f32;
        }
        let dry = match frame.stretch {
            Some(stretch) => self.stretched(frame, stretch, pitch),
            None => {
                self.grains = None;
                [0, 1].map(|channel| Self::source(self.position, frame, channel))
            }
        };
        let mut out = [dry[0] * gain, dry[1] * gain];
        if frame.filter_type != filter_type::OFF {
            let octaves = opening * frame.filter_env + frame.cutoff_octaves;
            let coefficients = if octaves == 0.0 {
                self.moved = None;
                frame.coefficients
            } else {
                let (coefficients, left) = match self.moved {
                    Some((coefficients, left)) if left > 0 => (coefficients, left - 1),
                    _ => (
                        Coefficients::new(
                            frame.sample_rate,
                            frame.cutoff * octaves.exp2(),
                            frame.resonance,
                        ),
                        CONTROL_FRAMES - 1,
                    ),
                };
                self.moved = Some((coefficients, left));
                coefficients
            };
            for (channel, sample) in out.iter_mut().enumerate() {
                *sample = self.filter(channel, *sample, coefficients, frame.filter_type);
            }
        }

        if self.cut {
            out = [0.0; 2];
        } else if std::mem::take(&mut self.jumped) {
            for (ghost, (last, new)) in self.ghost.iter_mut().zip(self.last.iter().zip(out)) {
                *ghost = last - new;
            }
        }
        if region.reverse {
            self.position -= speed;
        } else {
            self.position += speed;
        }
        match folded(self.position, region) {
            Some(position) => self.position = position,
            // A part played to its end has faded out by itself; one cut
            // short by a moved bound is still loud.
            None if out.iter().all(|sample| sample.abs() < 0.01) || self.cut => {
                if self.ghost == [0.0; 2] {
                    self.stop();
                } else {
                    self.cut = true;
                }
            }
            None => {
                self.cut = true;
                self.ghost = out;
                out = [0.0; 2];
            }
        }
        if self.ghost != [0.0; 2] {
            let decay = (-1.0 / (DECLICK_SECONDS * frame.sample_rate)).exp();
            for (sample, ghost) in out.iter_mut().zip(&mut self.ghost) {
                *sample += *ghost;
                *ghost *= decay;
                if ghost.abs() < 1e-5 {
                    *ghost = 0.0;
                }
            }
        }
        self.last = out;
        (out[0], out[1])
    }
}
