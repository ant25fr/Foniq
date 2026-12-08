//! Pitch detection, note separation and pitch correction of a monophonic
//! sound (a voice, a lead), in the way of Melodyne's pitch tools. Offline
//! work, never on the audio thread.
//!
//! [`analyze`] follows the pitch of a sound every 10 ms and cuts it into
//! [`PitchNote`]s, each with its pitch curve. [`correct`] moves each note to a
//! chosen pitch (`center`) and flattens its drift around it (`drift`) with
//! pitch-synchronous overlap-add, so the sound keeps its length and timbre.

use crate::audio_buffer::DecodedAudio;
use crate::audio_to_midi::{mono, pitch_of};
use crate::onset::{detect_onsets, TransientSensitivity};
use crate::pitch_purity::{hann, is_single_voice, WINDOW as PURITY_WINDOW};

/// The window each pitch reading looks at, in frames.
const WINDOW: usize = 2_048;
/// A reading is taken every this many seconds.
const HOP_SECONDS: f32 = 0.01;
/// A frame within this many semitones of its note's centre belongs to it:
/// wide enough for a vibrato, narrow enough to tell neighbouring semitones.
const JOIN_RANGE: f32 = 0.8;
/// Frames that leave the centre together are a new note only if they agree
/// within this many semitones; a vibrato still on the move does not.
const STEADY: f32 = 0.3;
/// Frames away from the centre before a note is cut (30 ms).
const CUT_AFTER: usize = 3;
/// Shortest note kept, in frames (50 ms).
const SHORTEST: usize = 5;
/// A new attack cuts a note only this many frames into it (120 ms): the
/// onset of a note is reported some tens of milliseconds after its start,
/// and must not cut the note it belongs to.
const REATTACK_AFTER: usize = 12;
/// Silent frames that end a note.
const GAP: usize = 3;

/// One note found in a sound.
#[derive(Debug, Clone, PartialEq)]
pub struct PitchNote {
    /// First frame of the note in the sound.
    pub start: usize,
    /// Frame after the last one.
    pub end: usize,
    /// Frames between two readings of `curve`.
    pub hop: usize,
    /// The pitch at each reading from `start`, in MIDI notes with cents as
    /// the fraction (60.5 is 50 cents above middle C). `None` where the note
    /// has no clear pitch.
    pub curve: Vec<Option<f32>>,
    /// The pitch the note sits on: the median of `curve`.
    pub center: f32,
}

/// How firmly a note is brought onto its semitone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    /// Right on the semitone, vibrato kept.
    Full,
    /// Part of the way, so the voice still sounds sung.
    Natural,
}

impl Strength {
    /// The `center_amount` this strength gives.
    pub fn amount(self) -> f32 {
        match self {
            Strength::Full => 1.0,
            Strength::Natural => 0.6,
        }
    }
}

/// What is done to one note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correction {
    /// The pitch to bring the note's centre to, in MIDI notes.
    pub target: f32,
    /// How far the centre goes to `target`, 0 (not at all) to 1 (all the way).
    pub center_amount: f32,
    /// How much of the drift around the centre is removed, 0 (none) to 1
    /// (the pitch is held flat).
    pub drift_amount: f32,
}

impl Correction {
    /// The note brought to the nearest semitone, drift left as it is.
    pub fn to_semitone(note: &PitchNote, amount: f32) -> Self {
        Self {
            target: note.center.round(),
            center_amount: amount,
            drift_amount: 0.0,
        }
    }

    /// The note brought to the nearest of `scale` (pitch classes 0 to 11).
    /// An empty scale is the chromatic one.
    pub fn to_scale(note: &PitchNote, scale: &[u8], amount: f32) -> Self {
        let near = |candidate: f32| {
            let class = (candidate.rem_euclid(12.0)) as u8 % 12;
            scale.is_empty() || scale.iter().any(|&allowed| allowed % 12 == class)
        };
        let target = (0..=12)
            .flat_map(|step| {
                [
                    note.center.round() + step as f32,
                    note.center.round() - step as f32,
                ]
            })
            .find(|&candidate| near(candidate))
            .unwrap_or_else(|| note.center.round());
        Self {
            target,
            center_amount: amount,
            drift_amount: 0.0,
        }
    }
}

fn midi_of(frequency: f32) -> Option<f32> {
    let note = 69.0 + 12.0 * (frequency / 440.0).log2();
    (note.is_finite() && (0.0..=127.0).contains(&note)).then_some(note)
}

fn median(values: &[f32]) -> f32 {
    let mut sorted: Vec<f32> = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
}

/// The notes of `audio`, in the order they start. Several channels are read
/// as their mean.
pub fn analyze(audio: &DecodedAudio) -> Vec<PitchNote> {
    if audio.sample_rate == 0 {
        return Vec::new();
    }
    let samples = mono(audio);
    let peak = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    if !peak.is_finite() || peak < 1e-4 {
        return Vec::new();
    }
    let rate = audio.sample_rate as f32;
    let hop = ((rate * HOP_SECONDS) as usize).max(1);
    let weight = hann(PURITY_WINDOW);
    let readings: Vec<Option<f32>> = (0..samples.len())
        .step_by(hop)
        .map(|start| {
            let window = &samples[start..(start + WINDOW).min(samples.len())];
            let head = &window[..hop.min(window.len())];
            let level = head.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
            (level > peak * 0.05)
                .then(|| pitch_of(window, rate))
                .flatten()
                // A chord or a noise is not a note sung: it is left out.
                .filter(|pitch| {
                    let from = start.saturating_sub((PURITY_WINDOW - WINDOW) / 2);
                    samples
                        .get(from..from + PURITY_WINDOW)
                        .is_some_and(|wide| is_single_voice(wide, &weight, *pitch, rate))
                })
                .and_then(midi_of)
        })
        .collect();
    let struck: Vec<usize> = detect_onsets(audio, TransientSensitivity::DEFAULT)
        .into_iter()
        .map(|onset| onset as usize / hop)
        .collect();
    separate(&readings, &struck, hop, samples.len())
}

/// Cuts the readings into notes: a note goes on while the pitch stays near its
/// centre, and ends on a silence, a lasting jump or a new attack.
fn separate(
    readings: &[Option<f32>],
    struck: &[usize],
    hop: usize,
    frames: usize,
) -> Vec<PitchNote> {
    let mut notes = Vec::new();
    let mut at = 0;
    while at < readings.len() {
        if readings[at].is_none() {
            at += 1;
            continue;
        }
        let from = at;
        let mut heard: Vec<f32> = Vec::new();
        let mut run: Vec<f32> = Vec::new();
        let mut silent = 0;
        let mut last_heard = from;
        while at < readings.len() {
            match readings[at] {
                None => {
                    silent += 1;
                    if silent >= GAP {
                        break;
                    }
                }
                Some(pitch) => {
                    silent = 0;
                    let center = if heard.is_empty() {
                        pitch
                    } else {
                        median(&heard)
                    };
                    if (pitch - center).abs() <= JOIN_RANGE {
                        run.clear();
                        heard.push(pitch);
                        last_heard = at;
                    } else {
                        run.push(pitch);
                        if run.len() >= CUT_AFTER {
                            let tail = &run[run.len() - CUT_AFTER..];
                            let high = tail.iter().cloned().fold(f32::MIN, f32::max);
                            let low = tail.iter().cloned().fold(f32::MAX, f32::min);
                            if high - low <= STEADY {
                                at -= CUT_AFTER - 1;
                                last_heard = at - 1;
                                break;
                            }
                            // Still moving: a vibrato, not a new note.
                            heard.append(&mut run);
                            last_heard = at;
                        }
                    }
                    // The same pitch struck again is a second note.
                    if at >= from + REATTACK_AFTER && struck.contains(&at) && !heard.is_empty() {
                        last_heard = at - 1;
                        break;
                    }
                }
            }
            at += 1;
        }
        let to = last_heard + 1;
        if heard.len() >= SHORTEST && to > from {
            notes.push(PitchNote {
                start: from * hop,
                end: (to * hop).min(frames),
                hop,
                curve: readings[from..to].to_vec(),
                center: median(&heard),
            });
        }
        at = at.max(to);
    }
    notes
}

/// `audio` with each `(note, correction)` applied. The sound keeps its length;
/// what is outside the notes is left as it was. A note that does not fit the
/// sound, or whose correction is not a number, is left as it was.
pub fn correct(audio: &DecodedAudio, edits: &[(&PitchNote, Correction)]) -> DecodedAudio {
    let mut out = audio.clone();
    if audio.sample_rate == 0 {
        return out;
    }
    let samples = mono(audio);
    for &(note, edit) in edits {
        let ok = note.hop > 0
            && note.start < note.end
            && note.end <= samples.len()
            && [edit.target, edit.center_amount, edit.drift_amount]
                .iter()
                .all(|v| v.is_finite());
        if !ok {
            continue;
        }
        let ratios = ratios_of(note, edit);
        if ratios.iter().all(|&ratio| (ratio - 1.0).abs() < 1e-4) {
            continue;
        }
        let rate = audio.sample_rate as f32;
        let marks = pitch_marks(&samples, note, rate);
        for channel in &mut out.channels {
            shift_note(channel, note, &marks, &ratios);
        }
    }
    out
}

/// The pitch ratio wanted at each reading of `note`.
fn ratios_of(note: &PitchNote, edit: Correction) -> Vec<f32> {
    let amount = edit.center_amount.clamp(0.0, 1.0);
    let flat = edit.drift_amount.clamp(0.0, 1.0);
    let goal = note.center + (edit.target - note.center) * amount;
    // Unheard readings take the pitch of the nearest heard one, so the ratio
    // runs smoothly through a short hole.
    let mut last = None;
    let mut filled: Vec<Option<f32>> = note
        .curve
        .iter()
        .map(|pitch| {
            if pitch.is_some() {
                last = *pitch;
            }
            last
        })
        .collect();
    let mut next = None;
    for pitch in filled.iter_mut().rev() {
        if pitch.is_some() {
            next = *pitch;
        } else {
            *pitch = next;
        }
    }
    filled
        .iter()
        .map(|pitch| {
            let heard = pitch.unwrap_or(note.center);
            let wanted = goal + (heard - note.center) * (1.0 - flat);
            // Past two octaves is not a correction, it is a different sound.
            2.0f32.powf(((wanted - heard) / 12.0).clamp(-2.0, 2.0))
        })
        .collect()
}

/// The ratio at `frame` frames into the note, between readings.
fn ratio_at(ratios: &[f32], hop: usize, frame: f32) -> f32 {
    let place = (frame / hop as f32).clamp(0.0, (ratios.len() - 1) as f32);
    let low = place.floor() as usize;
    let high = (low + 1).min(ratios.len() - 1);
    ratios[low] + (ratios[high] - ratios[low]) * (place - low as f32)
}

/// The pitch at `frame` frames into the note, in hertz, between readings.
fn period_at(note: &PitchNote, frame: f32, rate: f32) -> f32 {
    let place = (frame / note.hop as f32).clamp(0.0, (note.curve.len() - 1) as f32);
    let near = place.round() as usize;
    let heard = note.curve[near]
        .or_else(|| note.curve.iter().flatten().next().copied())
        .unwrap_or(note.center);
    rate / (440.0 * 2.0f32.powf((heard - 69.0) / 12.0))
}

/// Frames of `samples` (absolute) where each period of the note starts to
/// repeat, each placed on the nearest strong peak of the waveform.
fn pitch_marks(samples: &[f32], note: &PitchNote, rate: f32) -> Vec<usize> {
    let mut marks = Vec::new();
    let mut at = note.start as f32;
    while (at as usize) < note.end {
        let period = period_at(note, at - note.start as f32, rate).max(2.0);
        let reach = (period / 4.0) as usize;
        let center = at as usize;
        let low = center.saturating_sub(reach).max(note.start);
        let high = (center + reach + 1).min(note.end);
        let peak = (low..high)
            .max_by(|&a, &b| samples[a].total_cmp(&samples[b]))
            .unwrap_or(center);
        if marks.last().is_none_or(|&last| peak > last) {
            marks.push(peak);
        }
        at = peak as f32 + period;
    }
    marks
}

/// Moves the note in `channel` by PSOLA: grains two periods long are taken
/// at the original marks and laid at marks `ratio` times closer or farther.
fn shift_note(channel: &mut [f32], note: &PitchNote, marks: &[usize], ratios: &[f32]) {
    if marks.len() < 2 || note.end > channel.len() {
        return;
    }
    let source: Vec<f32> = channel[note.start..note.end].to_vec();
    let length = source.len();
    let mut sum = vec![0.0f32; length];
    let mut weight = vec![0.0f32; length];
    let local: Vec<f32> = marks
        .iter()
        .map(|&mark| (mark - note.start) as f32)
        .collect();
    let mut place = local[0];
    let mut guard = 0usize;
    while (place as usize) < length && guard < length * 2 {
        guard += 1;
        let ratio = ratio_at(ratios, note.hop, place).max(0.1);
        // The original mark closest to this place in time.
        let nearest = local
            .partition_point(|&mark| mark < place)
            .min(local.len() - 1);
        let nearest = if nearest > 0 && (place - local[nearest - 1]) < (local[nearest] - place) {
            nearest - 1
        } else {
            nearest
        };
        let period = if nearest + 1 < local.len() {
            local[nearest + 1] - local[nearest]
        } else {
            local[nearest] - local[nearest - 1]
        }
        .max(2.0);
        let half = period.round() as isize;
        let (from, to) = (local[nearest] as isize, place as isize);
        for offset in -half..=half {
            let (read, write) = (from + offset, to + offset);
            if read < 0 || write < 0 || read as usize >= length || write as usize >= length {
                continue;
            }
            let hann = 0.5 + 0.5 * (std::f32::consts::PI * offset as f32 / half as f32).cos();
            sum[write as usize] += source[read as usize] * hann;
            weight[write as usize] += hann;
        }
        place += period / ratio;
    }
    // Fade the shifted note into the sound around it over its first and last
    // few milliseconds so no step is heard where it begins and ends.
    let fade = (length / 8).clamp(1, 256) as f32;
    for n in 0..length {
        if weight[n] > 1e-3 {
            let shifted = sum[n] / weight[n];
            let edge = ((n as f32 + 1.0) / fade)
                .min((length - n) as f32 / fade)
                .min(1.0);
            let value = source[n] + (shifted - source[n]) * edge;
            if value.is_finite() {
                channel[note.start + n] = value;
            }
        }
    }
}

#[cfg(test)]
#[path = "pitch_correction_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pitch_correction_voice_tests.rs"]
mod voice_tests;
