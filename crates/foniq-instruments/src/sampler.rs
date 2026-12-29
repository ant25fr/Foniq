//! The sampler: one loaded sample played across the keyboard by changing
//! its speed, forwards or backwards, looping with a crossfade, through the
//! synth's filter and envelopes, within a key and velocity zone. Eight
//! voices, each new note taking a free voice or else the oldest.

use crate::pitch_bend::PitchBend;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::effect::ParamDescriptor;
use foniq_core::midi::InstrumentKind;

use crate::envelope::Times;
pub use crate::sampler_params::{filter_type, is_whole, param, SAMPLER_PARAMS};
use crate::sampler_slices::{slice_mode, Cuts, ManualCuts, Playheads, SliceMap};
use crate::sampler_voice::{Frame, Region, SamplerVoice, Stretch};
use crate::sampler_zero;
use crate::sampler_zones::{SampleZoneSpec, Zone, MAX_ZONES};

/// What a voice with nothing to play reads.
static NO_AUDIO: DecodedAudio = DecodedAudio {
    channels: Vec::new(),
    sample_rate: 44_100,
};
use crate::synth::lfo;
use crate::synth_filter::Coefficients;
use crate::synth_params::{lfo_target, LFO_CUTOFF_OCTAVES, LFO_PITCH_SEMITONES};
use crate::{Instrument, InstrumentMediaOwners};

const MAX_VOICES: usize = 8;
/// The note a struck voice holds, which a pad's note-off releases.
pub const PAD_NOTE: u8 = 60;
/// A sample that stops before its loop or its own end fades out over this
/// long, so stopping mid-sound does not click.
const END_FADE_SECONDS: f32 = 0.002;
/// How far a grain strays from the play head with Motion fully up.
const MOTION_SECONDS: f32 = 0.25;
/// How fast continuous levels follow an edit, so a moved knob does not
/// click or zip.
const SMOOTHING_SECONDS: f32 = 0.005;
const SMOOTHED: [usize; 5] = [
    param::VOLUME,
    param::CUTOFF,
    param::LFO_AMOUNT,
    param::PAN,
    param::GAIN,
];

/// The original names, which the older tests use.
#[cfg(test)]
const P_ROOT_NOTE: usize = param::ROOT_NOTE;
#[cfg(test)]
const P_RELEASE: usize = param::RELEASE;
#[cfg(test)]
const P_START: usize = param::START;
#[cfg(test)]
const P_END: usize = param::END;
#[cfg(test)]
const P_LOOP: usize = param::LOOP;
#[cfg(test)]
const P_ONE_SHOT: usize = param::ONE_SHOT;

/// The part of the sample slice `slice` plays: its own loop when `whole`
/// loops. Borrows fields apart, as the render calls it over the voices.
fn slice_region(cuts: &Cuts, whole: Option<Region>, slice: usize) -> Option<Region> {
    let (start, end) = cuts.get(slice)?;
    let whole = whole?;
    Some(Region {
        start,
        end,
        looped: whole.looped.map(|_| (start, end)),
        reverse: whole.reverse,
        crossfade: 0.0,
    })
}

/// Whether the control at `index` moves where a sample is cut.
/// Controls that change, at once, what a sounding voice reads or how it is
/// filtered.
fn moves_the_read(index: usize) -> bool {
    matches!(
        index,
        param::FILTER_TYPE | param::STRETCH | param::FREEZE | param::LOOP
    ) || shapes_the_cut(index)
}

fn shapes_the_cut(index: usize) -> bool {
    matches!(
        index,
        param::START
            | param::END
            | param::LOOP
            | param::LOOP_START
            | param::LOOP_END
            | param::REVERSE
            | param::CROSSFADE
            | param::SLICE_MODE
            | param::SLICE_COUNT
            | param::SLICE_SENSITIVITY
            | param::SNAP
    )
}

pub fn default_params() -> [f32; param::COUNT] {
    std::array::from_fn(|index| SAMPLER_PARAMS[index].default)
}

/// Polyphonic sample-playback instrument.
pub struct Sampler {
    bend: PitchBend,
    voices: [SamplerVoice; MAX_VOICES],
    sample_rate: f32,
    sample: Option<Arc<DecodedAudio>>,
    sample_name: Option<String>,
    params: [f32; param::COUNT],
    /// The smoothed controls' current values; the rest read `params`.
    current: [f32; param::COUNT],
    amp_times: Times,
    filter_times: Times,
    smoothing: f32,
    age: u64,
    last_pitch: Option<f32>,
    lfo_phase: f64,
    filter_for: (f32, f32),
    coefficients: Coefficients,
    /// The smoothed gain in decibels and the factor it stands for.
    gain: (f32, f32),
    /// Worked out on each edit, not each frame, as the engine renders one
    /// frame at a time.
    region: Option<Region>,
    /// The zones of a multisample, beside the main sample.
    zones: Vec<Zone>,
    /// The loaded sample's attacks, once analysed.
    slice_map: SliceMap,
    cuts: Cuts,
    /// Cuts placed by hand, which take the place of the ones found.
    manual_cuts: Option<ManualCuts>,
}

impl Sampler {
    pub fn new(sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let params = default_params();
        let mut sampler = Self {
            bend: PitchBend::new(sample_rate),
            voices: [SamplerVoice::default(); MAX_VOICES],
            sample_rate,
            sample: None,
            sample_name: None,
            params,
            current: params,
            amp_times: Times::new(0.0, 0.0, 0.0, 0.0, sample_rate),
            filter_times: Times::new(0.0, 0.0, 0.0, 0.0, sample_rate),
            smoothing: 1.0 - (-1.0 / (SMOOTHING_SECONDS * sample_rate)).exp(),
            age: 0,
            last_pitch: None,
            lfo_phase: 0.0,
            filter_for: (f32::NAN, f32::NAN),
            coefficients: Coefficients::new(sample_rate, 1_000.0, 1.0),
            gain: (0.0, 1.0),
            region: None,
            zones: Vec::with_capacity(MAX_ZONES),
            slice_map: SliceMap::default(),
            cuts: Cuts::NONE,
            manual_cuts: None,
        };
        sampler.retime();
        sampler
    }

    fn retime(&mut self) {
        let p = &self.params;
        self.amp_times = Times::new(
            p[param::ATTACK],
            p[param::DECAY],
            p[param::SUSTAIN],
            p[param::RELEASE],
            self.sample_rate,
        )
        .with_hold(p[param::HOLD], self.sample_rate);
        self.filter_times = Times::new(
            p[param::FILTER_ATTACK],
            p[param::FILTER_DECAY],
            p[param::FILTER_SUSTAIN],
            p[param::FILTER_RELEASE],
            self.sample_rate,
        );
    }

    fn choice(&self, index: usize) -> usize {
        self.params[index].round().max(0.0) as usize
    }

    /// The part of the sample a note plays, from the trim, loop and
    /// direction controls.
    fn find_region(&self) -> Option<Region> {
        self.region_of(self.sample.as_ref()?)
    }

    fn region_of(&self, sample: &DecodedAudio) -> Option<Region> {
        let frames = sample.num_frames() as f64;
        let snapping = self.params[param::SNAP] >= 0.5;
        let at = |index: usize| {
            let position = f64::from(self.params[index]) * frames;
            if snapping {
                sampler_zero::snap(sample, position)
            } else {
                position
            }
        };
        let (start, end) = (at(param::START), at(param::END));
        if end - start < 1.0 {
            return None;
        }
        let looped = (self.params[param::LOOP] >= 0.5).then(|| {
            let loop_start = at(param::LOOP_START).clamp(start, end);
            let loop_end = at(param::LOOP_END).clamp(start, end);
            if loop_end - loop_start >= 2.0 {
                (loop_start, loop_end)
            } else {
                (start, end)
            }
        });
        let reverse = self.params[param::REVERSE] >= 0.5;
        // The blend reads a loop's length beyond the loop, which must lie
        // in the file.
        let crossfade = looped.map_or(0.0, |(loop_start, loop_end)| {
            let room = if reverse {
                frames - loop_end
            } else {
                loop_start
            };
            (f64::from(self.params[param::CROSSFADE]) / 1000.0 * f64::from(sample.sample_rate))
                .min(loop_end - loop_start)
                .min(room)
                .max(0.0)
        });
        Some(Region {
            start,
            end,
            looped,
            reverse,
            crossfade,
        })
    }

    fn slicing(&self) -> bool {
        self.choice(param::SLICE_MODE) != slice_mode::OFF
    }

    fn find_cuts(&self) -> Cuts {
        let (Some(region), Some(sample)) = (self.region, self.sample.as_ref()) else {
            return Cuts::NONE;
        };
        let mode = self.choice(param::SLICE_MODE);
        let frames = sample.num_frames() as f64;
        let cuts = match mode {
            slice_mode::TRANSIENT | slice_mode::REGION if self.manual_cuts.is_some() => {
                self.manual_cuts.as_ref().map_or(Cuts::NONE, |placed| {
                    Cuts::manual(region.start, region.end, frames, placed)
                })
            }
            slice_mode::TRANSIENT => Cuts::at_attacks(
                region.start,
                region.end,
                &self.slice_map,
                self.params[param::SLICE_SENSITIVITY],
            ),
            slice_mode::REGION => {
                Cuts::equal(region.start, region.end, self.choice(param::SLICE_COUNT))
            }
            _ => Cuts::NONE,
        };
        if self.params[param::SNAP] >= 0.5 {
            cuts.snapped(sample)
        } else {
            cuts
        }
    }

    /// Recomputes what plays after an edit of the controls or the sample.
    fn refit(&mut self) {
        self.region = self.find_region();
        self.cuts = self.find_cuts();
    }

    /// Starts slice `slice` for `pitch`, at the sample's own speed.
    fn start_slice(&mut self, pitch: u8, slice: usize, velocity: u8) {
        let Some(region) = slice_region(&self.cuts, self.region, slice) else {
            return;
        };
        let index = self.take_voice(pitch, 0.0, velocity, true, 0, region);
        // `slice` is below MAX_SLICES, which fits a byte.
        self.voices[index].slice = slice as u8 + 1;
    }

    /// Starts a voice `semitones` from the root, on a free voice, else the
    /// oldest released one, else the oldest; `take_over` first reuses a
    /// voice already playing `pitch`.
    fn start(&mut self, pitch: u8, semitones: f32, velocity: u8, take_over: bool, zone: u8) {
        let region = match zone {
            0 => self.region,
            n => self
                .zones
                .get(usize::from(n) - 1)
                .and_then(|zone| zone.region),
        };
        if let Some(region) = region {
            self.take_voice(pitch, semitones, velocity, take_over, zone, region);
        }
    }

    /// The voice `start` describes, on the part `region`; its place.
    fn take_voice(
        &mut self,
        pitch: u8,
        semitones: f32,
        velocity: u8,
        take_over: bool,
        zone: u8,
        region: Region,
    ) -> usize {
        let p = &self.params;
        let amount = p[param::VELOCITY_AMOUNT];
        let gain = 1.0 - amount + amount * f32::from(velocity) / 127.0;
        let glide = (p[param::GLIDE] / 1000.0 * self.sample_rate).round() as u32;
        let one_shot = p[param::ONE_SHOT] >= 0.5;
        let from = self.last_pitch;
        self.last_pitch = Some(semitones);
        self.age += 1;
        let voices = &self.voices;
        let oldest = |candidates: &mut dyn Iterator<Item = usize>| {
            candidates.min_by_key(|&index| voices[index].age)
        };
        let all = 0..MAX_VOICES;
        let index = all
            .clone()
            .find(|&index| {
                take_over
                    && voices[index].active()
                    && voices[index].pitch == pitch
                    && voices[index].zone == zone
            })
            .or_else(|| all.clone().find(|&index| !voices[index].active()))
            .or_else(|| oldest(&mut all.clone().filter(|&index| voices[index].released())))
            .or_else(|| oldest(&mut all.clone()))
            .unwrap_or(0);
        self.voices[index].start(
            pitch, semitones, gain, self.age, from, glide, one_shot, region, zone,
        );
        index
    }

    /// Plays the sample at its root on a voice of its own, as a drum pad
    /// is hit: repeated hits ring together rather than cutting each other.
    pub fn strike(&mut self, velocity: u8) {
        if velocity > 0 {
            self.start(PAD_NOTE, 0.0, velocity, false, 0);
        }
    }

    /// Releases every voice, one-shots too, over the release time.
    pub fn choke(&mut self) {
        for voice in &mut self.voices {
            voice.release();
        }
    }

    /// Names the loaded sample, handing back the name it had.
    pub fn rename(&mut self, name: Option<String>) -> Option<String> {
        std::mem::replace(&mut self.sample_name, name)
    }

    /// Empties the sampler, handing back the sample and its name to be
    /// dropped off the audio thread.
    pub fn unload(&mut self) -> InstrumentMediaOwners {
        self.region = None;
        self.slice_map = SliceMap::default();
        self.cuts = Cuts::NONE;
        self.reset();
        InstrumentMediaOwners {
            sample: self.sample.take(),
            name: self.sample_name.take(),
        }
    }

    /// Whether any voice is playing; a silent sampler has nothing to
    /// smooth, so edits land at once.
    pub fn sounding(&self) -> bool {
        self.voices.iter().any(SamplerVoice::active)
    }

    fn regions_of_zones(&mut self) {
        for index in 0..self.zones.len() {
            let region = self.region_of(&self.zones[index].audio);
            self.zones[index].region = region;
        }
    }

    fn in_zone(&self, pitch: u8, velocity: u8) -> bool {
        let (pitch, velocity) = (f32::from(pitch), f32::from(velocity));
        (self.params[param::KEY_LOW]..=self.params[param::KEY_HIGH]).contains(&pitch)
            && (self.params[param::VELOCITY_LOW]..=self.params[param::VELOCITY_HIGH])
                .contains(&velocity)
    }
}

impl Instrument for Sampler {
    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }

    fn instrument_kind(&self) -> InstrumentKind {
        InstrumentKind::Sampler
    }

    fn param_descriptors(&self) -> &'static [ParamDescriptor] {
        SAMPLER_PARAMS
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        let Some(descriptor) = SAMPLER_PARAMS.get(index) else {
            return false;
        };
        if !value.is_finite() {
            return false;
        }
        let value = match index {
            param::LOOP
            | param::ONE_SHOT
            | param::REVERSE
            | param::STRETCH
            | param::FREEZE
            | param::SNAP => f32::from(value >= 0.5),
            // The root keeps any fraction an older project stored.
            param::ROOT_NOTE => value,
            _ if is_whole(index) => value.round(),
            _ => value,
        }
        .clamp(descriptor.min, descriptor.max);
        // A sounding voice fades over what this changes in what it reads.
        if self.params[index] != value && moves_the_read(index) {
            for voice in &mut self.voices {
                voice.jump();
            }
        }
        self.params[index] = value;
        // A one-shot frozen after its key went up would never end.
        if index == param::FREEZE && value >= 0.5 {
            for voice in &mut self.voices {
                if voice.key_up {
                    voice.release();
                }
            }
        }
        if !SMOOTHED.contains(&index) || !self.sounding() {
            self.current[index] = value;
        }
        self.retime();
        if shapes_the_cut(index) {
            self.refit();
            self.regions_of_zones();
        }
        true
    }

    fn get_param(&self, index: usize) -> f32 {
        self.params.get(index).copied().unwrap_or(0.0)
    }

    fn note_on(&mut self, pitch: u8, velocity: u8) {
        if velocity == 0 {
            self.note_off(pitch);
            return;
        }
        if self.slicing() {
            // Slices go up the keys from the root; the zones are left out.
            let slice = f32::from(pitch) - self.params[param::ROOT_NOTE].round();
            if slice >= 0.0 && self.in_zone(pitch, velocity) {
                self.start_slice(pitch, slice as usize, velocity);
            }
            return;
        }
        // Every zone of a multisample that covers the note plays, so layers
        // of velocity or of timbre sound together.
        for index in 0..self.zones.len() {
            let zone = &self.zones[index];
            if zone.spec.contains(pitch, velocity) {
                let semitones = f32::from(pitch) - f32::from(zone.spec.root);
                // `index` is below MAX_ZONES, which fits a byte.
                self.start(pitch, semitones, velocity, true, index as u8 + 1);
            }
        }
        if !self.in_zone(pitch, velocity) {
            return;
        }
        let semitones = f32::from(pitch) - self.params[param::ROOT_NOTE];
        self.start(pitch, semitones, velocity, true, 0);
    }

    fn note_off(&mut self, pitch: u8) {
        // A frozen voice has no end of its own, one-shot or not.
        let frozen = self.params[param::FREEZE] >= 0.5;
        for voice in &mut self.voices {
            if voice.active() && voice.pitch == pitch {
                voice.key_up = true;
                if !voice.one_shot || frozen {
                    voice.release();
                }
            }
        }
    }

    fn set_modulation(&mut self, amount: f32) {
        self.bend.set_modulation(amount);
    }

    fn set_pitch_bend(&mut self, semitones: f32) {
        self.bend.set(semitones);
    }

    fn render(&mut self, buffer: &mut [f32], channels: usize) {
        let region = self.region.unwrap_or(Region {
            start: 0.0,
            end: 0.0,
            looped: None,
            reverse: false,
            crossfade: 0.0,
        });
        // A part closed to nothing under a note still renders: the note fades.
        if self.region.is_none() && self.zones.is_empty() && !self.sounding() {
            return;
        }
        if channels == 0 {
            return;
        }
        if !self.sounding() {
            self.current = self.params;
            let frames = (buffer.len() / channels) as f64;
            self.lfo_phase = (self.lfo_phase
                + frames * f64::from(self.params[param::LFO_RATE]) / f64::from(self.sample_rate))
            .fract();
            return;
        }
        // Moved out while the voices borrow `self`, and back after: cloning
        // the Arc would cost two atomics every frame on every pad of a rack.
        let audio = self.sample.take();
        let main: &DecodedAudio = audio.as_deref().unwrap_or(&NO_AUDIO);
        for out in buffer.chunks_exact_mut(channels) {
            for index in SMOOTHED {
                self.current[index] += (self.params[index] - self.current[index]) * self.smoothing;
            }
            let filter_for = (self.current[param::CUTOFF], self.params[param::RESONANCE]);
            if filter_for != self.filter_for {
                self.filter_for = filter_for;
                self.coefficients = Coefficients::new(self.sample_rate, filter_for.0, filter_for.1);
            }
            let gain_db = self.current[param::GAIN];
            if gain_db != self.gain.0 {
                self.gain = (gain_db, 10.0_f32.powf(gain_db / 20.0));
            }
            let p = &self.params;
            let c = &self.current;
            let modulation = if c[param::LFO_AMOUNT] == 0.0 {
                0.0
            } else {
                lfo(self.choice(param::LFO_SHAPE), self.lfo_phase) * c[param::LFO_AMOUNT]
            };
            self.lfo_phase = (self.lfo_phase
                + f64::from(p[param::LFO_RATE]) / f64::from(self.sample_rate))
            .fract();
            let target = self.choice(param::LFO_TARGET);
            let bend = self.bend.tick();
            let mut frame = Frame {
                audio: main,
                region,
                base_speed: 1.0,
                offset_semitones: bend
                    + p[param::TUNE]
                    + p[param::FINE] / 100.0
                    + if target == lfo_target::PITCH {
                        modulation * LFO_PITCH_SEMITONES
                    } else {
                        0.0
                    },
                end_fade_frames: f64::from(END_FADE_SECONDS * self.sample_rate),
                one_shot_fade_frames: f64::from(
                    END_FADE_SECONDS.max(p[param::RELEASE]) * self.sample_rate,
                ),
                filter_type: self.choice(param::FILTER_TYPE),
                cutoff: c[param::CUTOFF],
                resonance: p[param::RESONANCE],
                sample_rate: self.sample_rate,
                coefficients: self.coefficients,
                filter_env: p[param::FILTER_ENV],
                cutoff_octaves: if target == lfo_target::CUTOFF {
                    modulation * LFO_CUTOFF_OCTAVES
                } else {
                    0.0
                },
                stretch: (p[param::STRETCH] >= 0.5 || p[param::FREEZE] >= 0.5).then(|| Stretch {
                    speed: if p[param::STRETCH] >= 0.5 {
                        f64::from(p[param::SPEED])
                    } else {
                        1.0
                    },
                    frozen: (p[param::FREEZE] >= 0.5).then(|| f64::from(p[param::POSITION])),
                    motion_seconds: p[param::MOTION] * MOTION_SECONDS,
                    density: self.choice(param::DENSITY),
                    // Half a grain: the two overlap by that much.
                    half: ((p[param::GRAIN] / 2_000.0 * self.sample_rate) as u32).max(1),
                }),
                amp_times: self.amp_times,
                filter_times: self.filter_times,
            };
            let (mut left, mut right) = (0.0f32, 0.0f32);
            for voice in &mut self.voices {
                if voice.active() {
                    match voice.zone {
                        0 if voice.slice > 0 => {
                            let slice = usize::from(voice.slice) - 1;
                            let Some(part) = slice_region(&self.cuts, self.region, slice) else {
                                voice.stop();
                                continue;
                            };
                            frame.audio = main;
                            frame.region = part;
                        }
                        0 => {
                            frame.audio = main;
                            frame.region = region;
                        }
                        n => {
                            let Some((zone_audio, zone_region)) = self
                                .zones
                                .get(usize::from(n) - 1)
                                .and_then(|zone| Some((&*zone.audio, zone.region?)))
                            else {
                                voice.release();
                                continue;
                            };
                            frame.audio = zone_audio;
                            frame.region = zone_region;
                        }
                    }
                    frame.base_speed =
                        f64::from(frame.audio.sample_rate.max(1)) / f64::from(self.sample_rate);
                    let (l, r) = voice.generate(&frame);
                    left += l;
                    right += r;
                }
            }
            let tremolo = if target == lfo_target::VOLUME {
                1.0 - c[param::LFO_AMOUNT] * 0.5 + modulation * 0.5
            } else {
                1.0
            };
            let gain = c[param::VOLUME] * self.gain.1 * tremolo;
            // A balance, not equal power, so a centred sampler keeps its
            // level.
            let pan = c[param::PAN];
            out[0] += left * gain * (1.0 - pan).min(1.0);
            if let Some(second) = out.get_mut(1) {
                *second += right * gain * (1.0 + pan).min(1.0);
            }
        }
        self.sample = audio;
    }

    fn reset(&mut self) {
        self.voices = [SamplerVoice::default(); MAX_VOICES];
        self.current = self.params;
        self.last_pitch = None;
        self.lfo_phase = 0.0;
    }

    fn load_sample(&mut self, sample: Arc<DecodedAudio>, name: String) -> InstrumentMediaOwners {
        let retired = InstrumentMediaOwners {
            sample: self.sample.replace(sample),
            name: self.sample_name.replace(name),
        };
        self.slice_map = SliceMap::default();
        self.manual_cuts = None;
        self.refit();
        self.reset();
        retired
    }

    fn playheads(&self) -> Option<Playheads> {
        let mut heads = Playheads::default();
        if let (Some(sample), Some(region)) = (&self.sample, self.region) {
            let frames = sample.num_frames().max(1) as f64;
            for voice in self.voices.iter().filter(|v| v.active() && v.zone == 0) {
                // A slice has bounds of its own.
                let bounds = match usize::from(voice.slice).checked_sub(1) {
                    Some(slice) => slice_region(&self.cuts, Some(region), slice),
                    None => Some(region),
                };
                if let Some(bounds) = bounds {
                    voice.heads(bounds, |at, level| heads.push((at / frames) as f32, level));
                }
            }
        }
        Some(heads)
    }

    fn set_sample_cuts(&mut self, cuts: Option<&ManualCuts>) {
        self.manual_cuts = cuts.copied();
        self.refit();
    }

    fn set_sample_slices(&mut self, slices: &SliceMap) {
        // A map of another sample, arrived late, is left out.
        let frames = self
            .sample
            .as_ref()
            .map(|sample| sample.num_frames() as u64);
        if frames == Some(slices.frames()) {
            self.slice_map = *slices;
            self.cuts = self.find_cuts();
        }
    }

    fn sample_name(&self) -> Option<&str> {
        self.sample_name.as_deref()
    }

    fn add_sample_zone(
        &mut self,
        sample: Arc<DecodedAudio>,
        name: String,
        spec: SampleZoneSpec,
    ) -> InstrumentMediaOwners {
        if self.zones.len() >= MAX_ZONES {
            // Full: the sample goes back to its owner untouched.
            return InstrumentMediaOwners::incoming(sample, name);
        }
        let mut zone = Zone {
            audio: sample,
            name,
            spec: spec.clamped(),
            region: None,
        };
        zone.region = self.region_of(&zone.audio);
        self.zones.push(zone);
        InstrumentMediaOwners::default()
    }

    fn remove_sample_zone(&mut self, index: usize) -> InstrumentMediaOwners {
        if index >= self.zones.len() {
            return InstrumentMediaOwners::default();
        }
        // Voices count zones by place: none may outlive the shift.
        self.reset();
        let zone = self.zones.remove(index);
        InstrumentMediaOwners {
            sample: Some(zone.audio),
            name: Some(zone.name),
        }
    }

    fn set_sample_zone_spec(&mut self, index: usize, spec: SampleZoneSpec) {
        // Sounding voices keep their sample; the new keys count from the
        // next note.
        if let Some(zone) = self.zones.get_mut(index) {
            zone.spec = spec.clamped();
        }
    }

    fn sample_zones(&self) -> Vec<(String, SampleZoneSpec)> {
        self.zones
            .iter()
            .map(|zone| (zone.name.clone(), zone.spec))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_test_sample(frames: usize, value: f32) -> Arc<DecodedAudio> {
        Arc::new(DecodedAudio {
            channels: vec![vec![value; frames], vec![value; frames]],
            sample_rate: 44_100,
        })
    }

    fn make_sine_sample(frames: usize, freq: f64, sample_rate: u32) -> Arc<DecodedAudio> {
        let data: Vec<f32> = (0..frames)
            .map(|i| {
                (2.0 * std::f64::consts::PI * freq * i as f64 / sample_rate as f64).sin() as f32
            })
            .collect();
        Arc::new(DecodedAudio {
            channels: vec![data.clone(), data],
            sample_rate,
        })
    }

    #[test]
    fn a_note_played_again_does_not_click() {
        let mut sampler = Sampler::new(44_100.0);
        let _ = sampler.load_sample(make_sine_sample(44_100, 110.0, 44_100), "sine".into());
        sampler.note_on(60, 127);
        // Left where the sine is at its crest.
        let mut before = vec![0.0_f32; (100 * 4 + 100) * 2];
        sampler.render(&mut before, 2);
        sampler.note_on(60, 127);
        let mut after = vec![0.0_f32; 1_000];
        sampler.render(&mut after, 2);
        let mut last = before[before.len() - 2];
        for &sample in after.iter().step_by(2) {
            assert!((sample - last).abs() < 0.15, "{last} then {sample}");
            last = sample;
        }
    }

    #[test]
    fn silence_without_sample() {
        let mut sampler = Sampler::new(44100.0);
        sampler.note_on(60, 100);
        let mut buf = vec![0.0_f32; 512];
        sampler.render(&mut buf, 2);
        for s in &buf {
            assert!(s.abs() < 1e-6, "Expected silence without sample, got {s}");
        }
    }

    #[test]
    fn produces_sound_with_sample() {
        let mut sampler = Sampler::new(44100.0);
        let sample = make_test_sample(44100, 0.5);
        drop(sampler.load_sample(sample, "test.wav".into()));
        sampler.note_on(60, 100);

        let mut buf = vec![0.0_f32; 512];
        sampler.render(&mut buf, 2);
        let energy: f32 = buf.iter().map(|s| s * s).sum();
        assert!(
            energy > 0.01,
            "Sampler should produce sound, energy={energy}"
        );
    }

    /// Rising zero crossings a second, for a sampler at 44.1 kHz.
    fn frequency(sampler: &mut Sampler) -> f32 {
        let mut buf = vec![0.0_f32; 44_100 * 2];
        sampler.render(&mut buf, 2);
        buf.chunks(2)
            .map(|frame| frame[0])
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count() as f32
    }

    #[test]
    fn pitch_shift_octave_up() {
        let mut sampler = Sampler::new(44100.0);
        let sample = make_sine_sample(88_200, 440.0, 44100);
        drop(sampler.load_sample(sample, "sine.wav".into()));
        sampler.set_param(P_ROOT_NOTE, 60.0);
        sampler.note_on(72, 100);
        assert!((frequency(&mut sampler) - 880.0).abs() < 2.0);
    }

    #[test]
    fn original_pitch_at_root() {
        let mut sampler = Sampler::new(44100.0);
        let sample = make_sine_sample(88_200, 440.0, 44100);
        drop(sampler.load_sample(sample, "sine.wav".into()));
        sampler.set_param(P_ROOT_NOTE, 60.0);
        sampler.note_on(60, 100);
        assert!((frequency(&mut sampler) - 440.0).abs() < 2.0);
    }

    #[test]
    fn one_shot_ignores_note_off() {
        let mut sampler = Sampler::new(44100.0);
        let sample = make_test_sample(44100, 0.5);
        drop(sampler.load_sample(sample, "test.wav".into()));
        sampler.set_param(P_ONE_SHOT, 1.0);

        sampler.note_on(60, 100);
        sampler.note_off(60);

        // Voice should still be active (one-shot ignores note_off)
        let active_count = sampler.voices.iter().filter(|v| v.active()).count();
        assert_eq!(
            active_count, 1,
            "One-shot should keep voice active after note_off"
        );

        // Render some frames — should still produce sound
        let mut buf = vec![0.0_f32; 256];
        sampler.render(&mut buf, 2);
        let energy: f32 = buf.iter().map(|s| s * s).sum();
        assert!(
            energy > 0.01,
            "One-shot should still produce sound after note_off"
        );
    }

    #[test]
    fn sustain_mode_releases_on_note_off() {
        let mut sampler = Sampler::new(44100.0);
        let sample = make_test_sample(44100, 0.5);
        drop(sampler.load_sample(sample, "test.wav".into()));
        sampler.set_param(P_RELEASE, 0.001); // very short release

        sampler.note_on(60, 100);
        // Render a few frames to get through attack
        let mut buf = vec![0.0_f32; 512];
        sampler.render(&mut buf, 2);

        sampler.note_off(60);

        // Render enough for release to complete
        let mut buf = vec![0.0_f32; 4410]; // 50ms
        sampler.render(&mut buf, 2);

        let tail_energy: f32 = buf[4000..].iter().map(|s| s * s).sum();
        assert!(
            tail_energy < 0.01,
            "After release, tail should be quiet, energy={tail_energy}"
        );
    }

    #[test]
    fn loop_mode_wraps() {
        let mut sampler = Sampler::new(44100.0);
        // Short sample: 100 frames
        let sample = make_test_sample(100, 0.5);
        drop(sampler.load_sample(sample, "short.wav".into()));
        sampler.set_param(P_LOOP, 1.0);

        sampler.note_on(60, 100);

        // Render 500 frames — way past the 100-frame sample
        let mut buf = vec![0.0_f32; 1000]; // 500 stereo frames
        sampler.render(&mut buf, 2);

        // Voice should still be active (looping)
        let active = sampler.voices.iter().any(|v| v.active());
        assert!(active, "Loop mode should keep voice active past sample end");

        // Should still produce sound
        let energy: f32 = buf[500..].iter().map(|s| s * s).sum();
        assert!(
            energy > 0.001,
            "Looped sample should produce sound past end"
        );
    }

    #[test]
    fn start_end_trim() {
        let mut sampler = Sampler::new(44100.0);
        // Create a 1000-frame sample with ascending values
        let data: Vec<f32> = (0..1000).map(|i| i as f32 / 1000.0).collect();
        let sample = Arc::new(DecodedAudio {
            channels: vec![data.clone(), data],
            sample_rate: 44100,
        });
        drop(sampler.load_sample(sample, "ramp.wav".into()));

        // Set start=0.5, end=0.8 → frames 500..800
        sampler.set_param(P_START, 0.5);
        sampler.set_param(P_END, 0.8);
        sampler.note_on(60, 127);

        // A hundred frames in, the play head reads frame 600.
        let mut buf = vec![0.0_f32; 202];
        sampler.render(&mut buf, 2);
        let expected = 0.6 * 0.8;
        assert!(
            (buf[200] - expected).abs() < 0.02,
            "{} vs {expected}",
            buf[200]
        );
    }

    #[test]
    fn polyphony() {
        let mut sampler = Sampler::new(44100.0);
        let sample = make_test_sample(44100, 0.5);
        drop(sampler.load_sample(sample, "test.wav".into()));

        sampler.note_on(60, 100);
        sampler.note_on(64, 100);
        sampler.note_on(67, 100);

        let active_count = sampler.voices.iter().filter(|v| v.active()).count();
        assert_eq!(active_count, 3, "Should have 3 active voices");

        let mut buf = vec![0.0_f32; 512];
        sampler.render(&mut buf, 2);
        let energy: f32 = buf.iter().map(|s| s * s).sum();
        assert!(energy > 0.03, "Polyphonic output should be louder");
    }

    #[test]
    fn param_get_set_roundtrip() {
        let mut sampler = Sampler::new(44100.0);

        for (idx, desc) in SAMPLER_PARAMS.iter().enumerate() {
            let val = (desc.min + desc.max) / 2.0;
            assert!(sampler.set_param(idx, val));
            let got = sampler.get_param(idx);
            // Switches snap to 0/1, and choices, notes and velocities to whole.
            if idx == P_LOOP || idx == P_ONE_SHOT || idx == param::REVERSE {
                assert!(got == 0.0 || got == 1.0);
            } else if is_whole(idx) && idx != P_ROOT_NOTE {
                assert_eq!(got, val.round());
            } else {
                assert!(
                    (got - val).abs() < 0.01,
                    "Param {idx} ({}) roundtrip: set {val}, got {got}",
                    desc.name
                );
            }
        }

        // Invalid param
        assert!(!sampler.set_param(99, 1.0));
        assert!((sampler.get_param(99)).abs() < 1e-6);
    }

    #[test]
    fn reset_clears_voices() {
        let mut sampler = Sampler::new(44100.0);
        let sample = make_test_sample(44100, 0.5);
        drop(sampler.load_sample(sample, "test.wav".into()));
        sampler.note_on(60, 100);
        sampler.reset();
        for voice in &sampler.voices {
            assert!(!voice.active());
        }
    }

    #[test]
    fn velocity_scaling() {
        let mut sampler_loud = Sampler::new(44100.0);
        let mut sampler_soft = Sampler::new(44100.0);
        let sample = make_test_sample(44100, 0.5);
        drop(sampler_loud.load_sample(sample.clone(), "test.wav".into()));
        drop(sampler_soft.load_sample(sample, "test.wav".into()));

        sampler_loud.note_on(60, 127);
        sampler_soft.note_on(60, 32);

        let mut buf_loud = vec![0.0_f32; 512];
        let mut buf_soft = vec![0.0_f32; 512];
        sampler_loud.render(&mut buf_loud, 2);
        sampler_soft.render(&mut buf_soft, 2);

        let energy_loud: f32 = buf_loud.iter().map(|s| s * s).sum();
        let energy_soft: f32 = buf_soft.iter().map(|s| s * s).sum();
        assert!(
            energy_loud > energy_soft,
            "Louder velocity should produce more energy: loud={energy_loud}, soft={energy_soft}"
        );
    }

    #[test]
    fn sample_name_tracking() {
        let mut sampler = Sampler::new(44100.0);
        assert!(sampler.sample_name().is_none());

        let sample = make_test_sample(100, 0.5);
        drop(sampler.load_sample(sample, "kick.wav".into()));
        assert_eq!(sampler.sample_name(), Some("kick.wav"));
    }

    #[test]
    fn instrument_kind_is_sampler() {
        let sampler = Sampler::new(44100.0);
        assert_eq!(sampler.instrument_kind(), InstrumentKind::Sampler);
    }
}

#[cfg(test)]
#[path = "sampler_quality_tests.rs"]
mod quality_tests;

#[cfg(test)]
#[path = "sampler_controls_tests.rs"]
mod controls_tests;

#[cfg(test)]
#[path = "sampler_behaviour_tests.rs"]
mod behaviour_tests;

#[cfg(test)]
#[path = "sampler_fuzz_tests.rs"]
mod fuzz_tests;

#[cfg(test)]
mod zone_tests {
    use super::*;

    fn sine(freq: f64) -> Arc<DecodedAudio> {
        let data: Vec<f32> = (0..88_200)
            .map(|i| (2.0 * std::f64::consts::PI * freq * f64::from(i) / 44_100.0).sin() as f32)
            .collect();
        Arc::new(DecodedAudio {
            channels: vec![data.clone(), data],
            sample_rate: 44_100,
        })
    }

    fn spec(root: u8, keys: (u8, u8), velocities: (u8, u8)) -> SampleZoneSpec {
        SampleZoneSpec {
            root,
            key_low: keys.0,
            key_high: keys.1,
            velocity_low: velocities.0,
            velocity_high: velocities.1,
        }
    }

    fn hz(sampler: &mut Sampler) -> f32 {
        let mut buf = vec![0.0_f32; 44_100 * 2];
        sampler.render(&mut buf, 2);
        buf.chunks(2)
            .map(|frame| frame[0])
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
            .count() as f32
    }

    fn zones_only() -> Sampler {
        let mut sampler = Sampler::new(44_100.0);
        // Two samples, each recorded at its own root, covering halves.
        drop(sampler.add_sample_zone(sine(220.0), "low".into(), spec(57, (0, 63), (1, 127))));
        drop(sampler.add_sample_zone(sine(880.0), "high".into(), spec(81, (64, 127), (1, 127))));
        sampler
    }

    #[test]
    fn each_zone_plays_its_own_sample_at_its_own_root() {
        let mut sampler = zones_only();
        sampler.note_on(57, 100);
        assert!((hz(&mut sampler) - 220.0).abs() < 2.0);
        sampler.reset();
        sampler.note_on(81, 100);
        assert!((hz(&mut sampler) - 880.0).abs() < 2.0);
        sampler.reset();
        // A note beside the root of its zone is shifted from that root.
        sampler.note_on(93, 100);
        assert!((hz(&mut sampler) - 1760.0).abs() < 4.0);
    }

    #[test]
    fn velocity_picks_the_layer() {
        let mut sampler = Sampler::new(44_100.0);
        drop(sampler.add_sample_zone(sine(220.0), "soft".into(), spec(57, (0, 127), (1, 60))));
        drop(sampler.add_sample_zone(sine(440.0), "hard".into(), spec(57, (0, 127), (61, 127))));
        sampler.note_on(57, 30);
        assert!((hz(&mut sampler) - 220.0).abs() < 2.0);
        sampler.reset();
        sampler.note_on(57, 120);
        // Recorded at 440 Hz and played at its root.
        assert!((hz(&mut sampler) - 440.0).abs() < 2.0);
    }

    #[test]
    fn overlapping_zones_sound_together_and_a_note_outside_all_is_silent() {
        let mut sampler = Sampler::new(44_100.0);
        drop(sampler.add_sample_zone(sine(220.0), "a".into(), spec(57, (50, 60), (1, 127))));
        drop(sampler.add_sample_zone(sine(220.0), "b".into(), spec(57, (55, 70), (1, 127))));
        sampler.note_on(58, 100);
        assert_eq!(sampler.voices.iter().filter(|v| v.active()).count(), 2);
        sampler.reset();
        sampler.note_on(100, 100);
        assert!(!sampler.sounding());
    }

    #[test]
    fn a_main_sample_and_zones_play_side_by_side() {
        let mut sampler = Sampler::new(44_100.0);
        drop(sampler.load_sample(sine(440.0), "main".into()));
        sampler.set_param(param::ROOT_NOTE, 69.0);
        drop(sampler.add_sample_zone(sine(220.0), "z".into(), spec(57, (0, 127), (1, 127))));
        sampler.note_on(60, 100);
        assert_eq!(sampler.voices.iter().filter(|v| v.active()).count(), 2);
        let mut buf = vec![0.0_f32; 512];
        sampler.render(&mut buf, 2);
        assert!(buf.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn zones_are_listed_removed_and_handed_back_and_the_table_has_a_limit() {
        let mut sampler = zones_only();
        let listed = Instrument::sample_zones(&sampler);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].0, "low");
        sampler.note_on(57, 100);
        let back = sampler.remove_sample_zone(0);
        assert_eq!(back.name.as_deref(), Some("low"));
        assert!(!sampler.sounding());
        assert_eq!(Instrument::sample_zones(&sampler).len(), 1);
        assert!(sampler.remove_sample_zone(9).is_empty());
        for index in 0..MAX_ZONES {
            drop(sampler.add_sample_zone(
                sine(220.0),
                format!("z{index}"),
                spec(60, (0, 127), (1, 127)),
            ));
        }
        assert_eq!(Instrument::sample_zones(&sampler).len(), MAX_ZONES);
        let full = sampler.add_sample_zone(sine(1.0), "extra".into(), spec(60, (0, 127), (1, 127)));
        assert_eq!(full.name.as_deref(), Some("extra"));
    }

    #[test]
    fn the_trim_applies_to_every_zone_and_hostile_specs_stay_in_range() {
        let mut sampler = zones_only();
        sampler.set_param(param::END, 0.01);
        sampler.note_on(57, 100);
        let mut buf = vec![0.0_f32; 44_100 * 2];
        sampler.render(&mut buf, 2);
        assert!(buf.iter().all(|s| s.is_finite()));
        // A hostile spec is put in order and range.
        let odd = spec(200, (90, 10), (0, 255)).clamped();
        assert_eq!((odd.root, odd.key_low, odd.key_high), (127, 10, 90));
        assert_eq!((odd.velocity_low, odd.velocity_high), (1, 127));
    }
}
