//! Stem separation without a trained model: an audio file into drums, bass,
//! vocals and other, by what each sounds like in the spectrum.
//!
//! - **Drums** are what is short in time and wide in frequency: the
//!   harmonic/percussive split of Fitzgerald's median filtering gives them,
//!   and in a frame that holds a hit, what rises over the tonal estimate,
//!   so the attacks stay with the drums.
//! - **Bass** is the harmonic part under about 150 Hz, and the first
//!   harmonics of the bass note found there.
//! - **Vocals** are the harmonic part in the voice's range that sits in the
//!   centre of a stereo mix, where a lead voice is mixed, and, in a sung
//!   frame, on the harmonics of the voice's pitch: found frame by frame, it
//!   keeps a centred piano out of Vocals and the voice's harmonics out of
//!   the bass's.
//! - **Other** is the rest of the harmonic part.
//!
//! A multichannel Wiener filter then refines the masks of a stereo clip:
//! each stem's stereo image per band is learnt over stretches of a few
//! seconds (with the whole clip's as a prior, and blended from one stretch
//! to the next), so an instrument that moves is followed, and
//! every bin is shared by each stem's mask and image (Nugraha, Liutkus and
//! Vincent, as `norbert` does). The masks keep their proportions, so
//! stems with the same image share as before and the image alone helps.
//!
//! The shares add up to one in every bin, so the four stems added
//! together give the source back. Past two channels, each pair (and a last
//! odd channel alone) is separated on its own. A trained model (Demucs and the like)
//! separates far better; none comes with code and weights under terms that
//! FONIQ's GPL allows, so this one needs none.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

/// The stems, in the order [`separate`] returns them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stem {
    Drums,
    Bass,
    Vocals,
    Other,
}

impl Stem {
    pub const ALL: [Stem; 4] = [Stem::Drums, Stem::Bass, Stem::Vocals, Stem::Other];

    pub fn name(self) -> &'static str {
        match self {
            Stem::Drums => "Drums",
            Stem::Bass => "Bass",
            Stem::Vocals => "Vocals",
            Stem::Other => "Other",
        }
    }
}

/// How the separation listens. [`Settings::for_rate`] gives FONIQ's; the
/// tests compare others against it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// FFT length in samples; the hop is a quarter of it.
    pub size: usize,
    /// Seconds either side of a frame that its harmonic median spans.
    pub time_reach: f32,
    /// Hz either side of a bin that its percussive median spans.
    pub frequency_reach: f32,
    /// The power the harmonic and percussive estimates are raised to before
    /// they share a bin: 2 is a Wiener mask, higher splits harder.
    pub mask_power: f32,
    /// How sharply a bin must sit in the centre to count as the voice.
    pub centre_power: i32,
    /// Bins either side whose mid and side are pooled to judge the centre,
    /// so a bin's share does not flicker with its phase.
    pub centre_reach: usize,
    /// Where the bass's own band ends, in Hz.
    pub bass_to: f32,
    /// Harmonics of the frame's bass note, above its band, also given to
    /// the bass: none leaves the band alone.
    pub bass_harmonics: usize,
    /// A bin louder than this many times its tonal estimate (its median over
    /// time) gives the excess to Drums: the part of a hit the frequency
    /// median misses when a hit is not flat across the spectrum. 0 leaves
    /// the median alone.
    pub excess: f32,
    /// The share of a frame's bins that must jump over their tonal estimate
    /// for the frame to hold a hit, and the excess rule to apply: a hit
    /// rises across the spectrum, a voice's vibrato in a few bins. 0 applies
    /// it in every frame.
    pub broadband: f32,
    /// Refine the masks with a multichannel Wiener filter: each stem's
    /// stereo image per band is learnt over the whole clip in a first pass,
    /// then every bin is shared by each stem's power and image instead of
    /// its mask alone. A mono clip gets the single-channel Wiener gain.
    pub wiener: bool,
    /// The power each stem's mask is raised to for its share of a bin's
    /// energy in the Wiener filter: 2 is the textbook filter, 1 keeps the
    /// masks' proportions between stems that share a stereo image, so only
    /// the image changes anything.
    pub wiener_power: f32,
    /// Seconds of each stretch whose stereo image the Wiener filter learns
    /// on its own; 0 learns one image over the whole clip.
    pub wiener_seconds: f32,
    /// How strictly Vocals keeps to the harmonics of the voice's pitch,
    /// found frame by frame in the centre of the mix: 0 ignores the pitch,
    /// 1 gives Vocals nothing between the harmonics of a sung frame.
    pub voice_pitch: f32,
    /// The share of the centre's energy the harmonics of a pitch must hold
    /// for a frame to count as sung.
    pub voicing: f32,
    /// How much a harmonic of the voice's pitch is kept from the bass's
    /// harmonics: 1 gives the bass none of a sung harmonic.
    pub pitch_protect: f32,
}

impl Settings {
    /// FONIQ's settings for `sample_rate`: the same spans in time and in Hz
    /// at any rate. Chosen on a song with known stems (see the tests), each
    /// kept only for what it adds there: the mean signal to distortion ratio
    /// is 4.4 dB against 2.8 dB for the first version, every stem better.
    /// The voice's pitch adds 0.85 dB (Vocals 4.2 to 7.6 dB), the Wiener
    /// filter 0.4, the bass's harmonics 0.5, the excess of hit frames 0.2.
    pub fn for_rate(sample_rate: u32) -> Self {
        let size = if sample_rate > 60_000 { 4096 } else { 2048 };
        Self {
            size,
            time_reach: 0.2,
            frequency_reach: 170.0,
            mask_power: 1.0,
            bass_to: BASS_TO,
            bass_harmonics: 3,
            centre_power: 4,
            centre_reach: 0,
            excess: 1.2,
            broadband: 0.2,
            wiener: true,
            wiener_power: 1.0,
            wiener_seconds: WIENER_SECONDS,
            voice_pitch: 1.0,
            voicing: 0.3,
            pitch_protect: 1.0,
        }
    }
}

/// The stretch, in seconds, over which a stem's stereo image is learnt.
const WIENER_SECONDS: f32 = 8.0;

/// Where bass gives way to the rest, in Hz, and how wide the crossing is.
const BASS_FROM: f32 = 110.0;
const BASS_TO: f32 = 190.0;
/// The voice's range, in Hz, with soft edges.
const VOICE_LOW: (f32, f32) = (160.0, 260.0);
const VOICE_HIGH: (f32, f32) = (7_000.0, 10_000.0);

/// A rise from 0 below `from` to 1 above `to`.
fn ramp(value: f32, from: f32, to: f32) -> f32 {
    ((value - from) / (to - from)).clamp(0.0, 1.0)
}

fn median(values: &mut [f32]) -> f32 {
    let middle = values.len() / 2;
    *values
        .select_nth_unstable_by(middle, |a, b| a.total_cmp(b))
        .1
}

/// `audio` as four stems of its length and channels: drums, bass, vocals
/// and other. `progress` hears the share done, 0 to 1.
pub fn separate(audio: &DecodedAudio, progress: impl FnMut(f32)) -> [DecodedAudio; 4] {
    separate_with(audio, Settings::for_rate(audio.sample_rate), progress)
}

/// [`separate`] with chosen `settings`.
pub fn separate_with(
    audio: &DecodedAudio,
    settings: Settings,
    mut progress: impl FnMut(f32),
) -> [DecodedAudio; 4] {
    separate_until(audio, settings, |done| {
        progress(done);
        true
    })
    // Never stopped, so always `Some`; silence of the same shape otherwise.
    .unwrap_or_else(|| {
        std::array::from_fn(|_| DecodedAudio {
            channels: audio
                .channels
                .iter()
                .map(|channel| vec![0.0; channel.len()])
                .collect(),
            sample_rate: audio.sample_rate,
        })
    })
}

/// [`separate_with`] that stops, giving `None`, as soon as `progress`
/// answers `false`: it hears the share done, 0 to 1, many times a second.
pub fn separate_until(
    audio: &DecodedAudio,
    settings: Settings,
    mut progress: impl FnMut(f32) -> bool,
) -> Option<[DecodedAudio; 4]> {
    let count = audio.channels.len();
    if count <= 2 {
        return separate_pair(audio, settings, &mut progress);
    }
    // Each pair of channels, and a last odd one, on its own.
    let pairs: Vec<std::ops::Range<usize>> = (0..count)
        .step_by(2)
        .map(|first| first..(first + 2).min(count))
        .collect();
    let mut stems: [Vec<Vec<f32>>; 4] = std::array::from_fn(|_| Vec::with_capacity(count));
    for (index, pair) in pairs.iter().enumerate() {
        let part = DecodedAudio {
            channels: audio.channels[pair.clone()].to_vec(),
            sample_rate: audio.sample_rate,
        };
        let share = pairs.len() as f32;
        let separated = separate_pair(&part, settings, &mut |done| {
            progress((index as f32 + done) / share)
        })?;
        for (stem, part) in stems.iter_mut().zip(separated) {
            stem.extend(part.channels);
        }
    }
    Some(stems.map(|channels| DecodedAudio {
        channels,
        sample_rate: audio.sample_rate,
    }))
}

/// One or two channels into four stems.
fn separate_pair(
    audio: &DecodedAudio,
    settings: Settings,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Option<[DecodedAudio; 4]> {
    let channels = audio.channels.len().clamp(1, 2);
    let frames = audio.num_frames();
    let empty = || DecodedAudio {
        channels: vec![vec![0.0; frames]; audio.channels.len().max(1)],
        sample_rate: audio.sample_rate,
    };
    if frames == 0 || audio.channels.is_empty() {
        return Some([empty(), empty(), empty(), empty()]);
    }
    let size = settings.size.max(64);
    let hop = size / 4;
    let bins = size / 2 + 1;
    let rate = audio.sample_rate.max(1) as f32;
    let time_reach = ((settings.time_reach * rate / hop as f32).round() as usize).max(1);
    let frequency_reach = ((settings.frequency_reach * size as f32 / rate).round() as usize).max(1);
    let mut planner = FftPlanner::<f32>::new();
    let forward: Arc<dyn Fft<f32>> = planner.plan_fft_forward(size);
    let inverse: Arc<dyn Fft<f32>> = planner.plan_fft_inverse(size);
    let window: Vec<f32> = (0..size)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos())
        .collect();
    // Hann windows at a quarter hop sum, squared, to 1.5.
    let gain = 1.0 / 1.5;
    let pad = size;
    let padded = frames + 2 * pad;
    let input = |channel: usize, at: usize| -> f32 {
        let channel = channel.min(audio.channels.len() - 1);
        at.checked_sub(pad)
            .and_then(|index| audio.channels[channel].get(index))
            .copied()
            .filter(|sample| sample.is_finite())
            .unwrap_or(0.0)
    };
    let hz = |bin: usize| bin as f32 * rate / size as f32;
    let bass_from = BASS_FROM.min(settings.bass_to - 20.0);
    let bass_weight: Vec<f32> = (0..bins)
        .map(|bin| 1.0 - ramp(hz(bin), bass_from, settings.bass_to))
        .collect();
    // The bins a bass note can have its fundamental in.
    let lowest_note = ((30.0 * size as f32 / rate).round() as usize).max(1);
    let highest_note = ((settings.bass_to * size as f32 / rate).round() as usize).min(bins - 1);
    let mut note_weight = vec![0.0f32; bins];
    let voice_weight: Vec<f32> = (0..bins)
        .map(|bin| {
            ramp(hz(bin), VOICE_LOW.0, VOICE_LOW.1)
                * (1.0 - ramp(hz(bin), VOICE_HIGH.0, VOICE_HIGH.1))
        })
        .collect();
    let split = |strong: f32, weak: f32| -> f32 {
        let (a, b) = (
            strong.powf(settings.mask_power),
            weak.powf(settings.mask_power),
        );
        if a + b > 1e-30 {
            a / (a + b)
        } else {
            0.0
        }
    };

    let count = padded.saturating_sub(size) / hop + 1;
    let mut out: Vec<Vec<Vec<f32>>> = vec![vec![vec![0.0; padded]; channels]; 4];
    let mut scratch = vec![Complex32::default(); size];
    let mut column = Vec::with_capacity(2 * time_reach + 1);
    let mut row = Vec::with_capacity(2 * frequency_reach + 1);
    let mut mid = vec![0.0f32; bins];
    let mut side = vec![0.0f32; bins];
    // Each stem's stereo image per band and per stretch, learnt in the
    // first pass.
    let stereo_wiener = settings.wiener && channels == 2;
    let stretch = if settings.wiener_seconds > 0.0 {
        ((settings.wiener_seconds * rate) as usize).max(size)
    } else {
        padded
    };
    let stretches = if stereo_wiener {
        padded.div_ceil(stretch).max(1)
    } else {
        1
    };
    let mut images = vec![vec![[Image::default(); 4]; bins]; stretches];
    let mut blended = vec![[Image::default(); 4]; bins];
    let passes = if stereo_wiener { 2 } else { 1 };
    for pass in 0..passes {
        let learning = pass + 1 < passes;
        // Every frame's spectra, held only as long as the harmonic median needs.
        let mut spectra: std::collections::VecDeque<(usize, Vec<Vec<Complex32>>, Vec<f32>)> =
            std::collections::VecDeque::new();
        let mut next = 0;
        for done in 0..count {
            // Read frames until the one `done` has its whole neighbourhood.
            while next < count && next <= done + time_reach {
                let start = next * hop;
                let mut per_channel = Vec::with_capacity(channels);
                for channel in 0..channels {
                    let mut buffer: Vec<Complex32> = (0..size)
                        .map(|i| Complex32::new(input(channel, start + i) * window[i], 0.0))
                        .collect();
                    forward.process(&mut buffer);
                    buffer.truncate(bins);
                    per_channel.push(buffer);
                }
                let magnitude: Vec<f32> = (0..bins)
                    .map(|bin| {
                        per_channel
                            .iter()
                            .map(|spectrum| spectrum[bin].norm())
                            .sum::<f32>()
                            / channels as f32
                    })
                    .collect();
                spectra.push_back((next, per_channel, magnitude));
                next += 1;
            }
            while spectra
                .front()
                .is_some_and(|(index, _, _)| index + time_reach < done)
            {
                spectra.pop_front();
            }
            let Some(position) = spectra.iter().position(|(index, _, _)| *index == done) else {
                continue;
            };
            let (_, spectrum, magnitude) = &spectra[position];
            if channels == 2 {
                for bin in 0..bins {
                    let (l, r) = (spectrum[0][bin], spectrum[1][bin]);
                    mid[bin] = (l + r).norm_sqr();
                    side[bin] = (l - r).norm_sqr();
                }
            }
            // The bass note: the loudest tonal bin of the bass band, whose
            // harmonics above the band are the bass's too.
            note_weight.fill(0.0);
            if settings.bass_harmonics > 0 && highest_note > lowest_note {
                let mut tonal_low = (0.0f32, 0usize);
                for bin in lowest_note..=highest_note {
                    column.clear();
                    column.extend(spectra.iter().map(|(_, _, m)| m[bin]));
                    let level = median(&mut column);
                    if level > tonal_low.0 {
                        tonal_low = (level, bin);
                    }
                }
                let (level, note) = tonal_low;
                if level > 1e-6 {
                    for harmonic in 2..=settings.bass_harmonics + 1 {
                        let centre = (note * harmonic) as f32;
                        // Two bins either side: the window's main lobe.
                        for offset in -2i32..=2 {
                            let bin = (centre as i32 + offset).max(0) as usize;
                            if bin < bins {
                                let weight = 1.0 - offset.unsigned_abs() as f32 / 3.0;
                                note_weight[bin] = note_weight[bin].max(weight);
                            }
                        }
                    }
                }
            }
            // Every bin's tonal estimate, and whether the frame holds a hit.
            let mut harmonics = vec![0.0f32; bins];
            for (bin, harmonic) in harmonics.iter_mut().enumerate() {
                column.clear();
                column.extend(spectra.iter().map(|(_, _, m)| m[bin]));
                *harmonic = median(&mut column);
            }
            let hit_frame = settings.excess > 0.0 && {
                let (low, high) = (
                    ((200.0 * size as f32 / rate) as usize).min(bins - 1),
                    ((10_000.0 * size as f32 / rate) as usize).min(bins - 1),
                );
                let over = (low..=high)
                    .filter(|&bin| magnitude[bin] > settings.excess * harmonics[bin] + 1e-9)
                    .count();
                over as f32 >= settings.broadband * (high - low + 1) as f32
            };
            // How much of each bin is in the centre: all of it for mono.
            let centres: Vec<f32> = (0..bins)
                .map(|bin| {
                    if channels == 2 {
                        let low = bin.saturating_sub(settings.centre_reach);
                        let high = (bin + settings.centre_reach).min(bins - 1);
                        let m: f32 = mid[low..=high].iter().sum();
                        let s: f32 = side[low..=high].iter().sum();
                        if m + s > 1e-20 {
                            (m / (m + s)).powi(settings.centre_power)
                        } else {
                            0.0
                        }
                    } else {
                        1.0
                    }
                })
                .collect();
            // The voice's harmonics, when the frame is sung.
            let comb = if settings.voice_pitch > 0.0 || settings.pitch_protect > 0.0 {
                // What could be the voice: centred, in its band, not the
                // bass's, and tonal (its median over time).
                let heard: Vec<f32> = (0..bins)
                    .map(|bin| {
                        harmonics[bin].min(magnitude[bin])
                            * centres[bin]
                            * voice_weight[bin]
                            * (1.0 - bass_weight[bin])
                    })
                    .collect();
                voice_comb(&heard, rate / size as f32, settings.voicing)
            } else {
                None
            };
            let mut masks = vec![[0.0f32; 4]; bins];
            for bin in 0..bins {
                let harmonic = harmonics[bin];
                row.clear();
                let low = bin.saturating_sub(frequency_reach);
                let high = (bin + frequency_reach).min(bins - 1);
                row.extend_from_slice(&magnitude[low..=high]);
                let percussive = median(&mut row);
                let mut drums = split(percussive, harmonic);
                // In a frame that holds a hit, what rises over the tonal
                // estimate is the hit's: the frequency median misses it when a
                // hit is not flat across the spectrum.
                if hit_frame && magnitude[bin] > 1e-12 {
                    let over = (magnitude[bin] - settings.excess * harmonic) / magnitude[bin];
                    drums = drums.max(over.clamp(0.0, 1.0));
                }
                let tonal = 1.0 - drums;
                // A sung harmonic is kept from the bass's harmonics.
                let protect = comb
                    .as_ref()
                    .map_or(0.0, |comb| settings.pitch_protect * comb[bin]);
                let bass = tonal * bass_weight[bin].max(note_weight[bin] * (1.0 - protect));
                let upper = tonal - bass;
                let centre = centres[bin];
                let on_pitch = comb.as_ref().map_or(1.0, |comb| {
                    1.0 - settings.voice_pitch + settings.voice_pitch * comb[bin]
                });
                let vocals = upper * voice_weight[bin] * centre * on_pitch;
                masks[bin] = [drums, bass, vocals, upper - vocals];
            }
            let share = |done: usize| (pass * count + done) as f32 / (passes * count) as f32;
            // The middle of the frame, in the padded clip.
            let middle = done * hop + size / 2;
            if learning {
                let here = &mut images[(middle / stretch).min(stretches - 1)];
                for (bin, mask) in masks.iter().enumerate() {
                    let (x0, x1) = (spectrum[0][bin], spectrum[1][bin]);
                    for (stem, image) in here[bin].iter_mut().enumerate() {
                        image.learn(x0 * mask[stem], x1 * mask[stem]);
                    }
                }
                if done % 64 == 0 && !progress(share(done)) {
                    return None;
                }
                continue;
            }
            if stereo_wiener {
                // Between the middles of two stretches, their images blend.
                let place = (middle as f32 / stretch as f32 - 0.5).max(0.0);
                let first = (place as usize).min(stretches - 1);
                let second = (first + 1).min(stretches - 1);
                let along = (place - first as f32).clamp(0.0, 1.0);
                for (bin, blend) in blended.iter_mut().enumerate() {
                    for stem in 0..4 {
                        blend[stem] =
                            images[first][bin][stem].blend(&images[second][bin][stem], along);
                    }
                }
            }
            // Each stem's share of every bin, per channel.
            let mut estimates = vec![[[Complex32::default(); 2]; 4]; bins];
            for (bin, estimate) in estimates.iter_mut().enumerate() {
                let mask = masks[bin];
                if stereo_wiener {
                    let x = [spectrum[0][bin], spectrum[1][bin]];
                    *estimate = wiener_stereo(&blended[bin], mask, settings.wiener_power, x);
                } else if settings.wiener {
                    // One channel: the Wiener gain of each stem's power.
                    let powers = mask.map(|m| m.powf(settings.wiener_power));
                    let total: f32 = powers.iter().sum();
                    for stem in 0..4 {
                        let gain = if total > 1e-20 {
                            powers[stem] / total
                        } else {
                            mask[stem]
                        };
                        estimate[stem][0] = spectrum[0][bin] * gain;
                    }
                } else {
                    for stem in 0..4 {
                        for channel in 0..channels {
                            estimate[stem][channel] = spectrum[channel][bin] * mask[stem];
                        }
                    }
                }
            }
            let start = done * hop;
            for (stem, out_stem) in out.iter_mut().enumerate() {
                for (channel, out_channel) in out_stem.iter_mut().enumerate() {
                    for (bin, value) in scratch.iter_mut().enumerate() {
                        // The upper half mirrors the lower, for a real result.
                        let source = if bin < bins { bin } else { size - bin };
                        let mut coefficient = estimates[source][stem][channel];
                        if bin >= bins {
                            coefficient = coefficient.conj();
                        }
                        *value = coefficient;
                    }
                    inverse.process(&mut scratch);
                    for (i, value) in scratch.iter().enumerate() {
                        out_channel[start + i] += value.re / size as f32 * window[i] * gain;
                    }
                }
            }
            if done % 64 == 0 && !progress(share(done)) {
                return None;
            }
        }
        if learning {
            // The whole clip's image, as much as one stretch's, is each
            // stretch's prior: a stem a stretch barely hears keeps it.
            let mut whole = vec![[Image::default(); 4]; bins];
            for stretch in &images {
                for (bin, band) in stretch.iter().enumerate() {
                    for stem in 0..4 {
                        whole[bin][stem].add(&band[stem], 1.0);
                    }
                }
            }
            let prior = 0.1 / stretches as f32;
            for stretch in &mut images {
                for (bin, band) in stretch.iter_mut().enumerate() {
                    for (stem, image) in band.iter_mut().enumerate() {
                        image.add(&whole[bin][stem], prior);
                        image.settle();
                    }
                }
            }
        }
    }
    progress(1.0);
    Some(out.map_stems(|channels_out| {
        DecodedAudio {
            channels: (0..audio.channels.len())
                .map(|channel| channels_out[channel.min(channels - 1)][pad..pad + frames].to_vec())
                .collect(),
            sample_rate: audio.sample_rate,
        }
    }))
}

/// The voice's pitch range, in Hz, and the highest harmonic looked at.
const PITCH_LOW: f32 = 100.0;
const PITCH_HIGH: f32 = 1_000.0;
const PITCH_TOP: f32 = 5_000.0;
const PITCH_HARMONICS: usize = 10;

/// Each bin's closeness to a harmonic of the voice's pitch in this frame,
/// 1 on a harmonic and 0 between, or `None` when the frame is not sung.
/// `heard` is what of each bin could be the voice.
/// The pitch is [`voice_pitch`]'s; the frame is sung when its harmonics
/// hold at least `voicing` of the energy heard.
fn voice_comb(heard: &[f32], bin_hz: f32, voicing: f32) -> Option<Vec<f32>> {
    let bins = heard.len();
    let top = ((PITCH_TOP / bin_hz) as usize).min(bins - 1);
    let centred = &heard[..=top];
    let peak = peak_near(centred, bin_hz);
    let low = (PITCH_LOW / bin_hz) as usize;
    let total: f32 = centred[low.min(top)..=top].iter().map(|m| m * m).sum();
    // The share of what is heard on the harmonics of `pitch`.
    let on_harmonics = |pitch: f32| -> f32 {
        let mut on = 0.0;
        let mut harmonic = 1;
        while pitch * harmonic as f32 <= top as f32 * bin_hz {
            on += peak(pitch * harmonic as f32).powi(2);
            harmonic += 1;
        }
        if total > 1e-20 {
            on / total
        } else {
            0.0
        }
    };
    let pitch = voice_pitch(heard, bin_hz).filter(|&pitch| on_harmonics(pitch) >= voicing)?;
    let mut comb = vec![0.0f32; bins];
    for harmonic in 1.. {
        let place = pitch * harmonic as f32 / bin_hz;
        if place > top as f32 {
            break;
        }
        let centre = place.round() as i32;
        for offset in -3i32..=3 {
            let bin = centre + offset;
            if bin < 0 || bin as usize >= bins {
                continue;
            }
            // The window's main lobe holds most of a harmonic within 1.5
            // bins of it; the comb is flat there and falls to nothing at 3.
            let closeness = (2.0 - (bin as f32 - place).abs() / 1.5).clamp(0.0, 1.0);
            comb[bin as usize] = comb[bin as usize].max(closeness);
        }
    }
    Some(comb)
}

/// The loudest of `heard` within a bin of `hz`.
fn peak_near(heard: &[f32], bin_hz: f32) -> impl Fn(f32) -> f32 + '_ {
    move |hz: f32| {
        let top = heard.len() - 1;
        let at = (hz / bin_hz).round() as usize;
        let (low, high) = (at.saturating_sub(1), (at + 1).min(top));
        if low > high {
            return 0.0;
        }
        heard[low..=high].iter().copied().fold(0.0, f32::max)
    }
}

/// The pitch, between 100 Hz and 1 kHz, whose harmonics weighted down as
/// they rise hold the most of `heard` against what lies half way between
/// them (subharmonic summation, less the halves, so a pitch an octave too
/// low loses). `None` for silence.
fn voice_pitch(heard: &[f32], bin_hz: f32) -> Option<f32> {
    let top = ((PITCH_TOP / bin_hz) as usize).min(heard.len().checked_sub(1)?);
    let peak = peak_near(&heard[..=top], bin_hz);
    let mut best = (0.0f32, 0.0f32);
    let mut pitch = PITCH_LOW;
    while pitch <= PITCH_HIGH {
        let mut score = 0.0;
        let mut weight = 1.0;
        for harmonic in 1..=PITCH_HARMONICS {
            let hz = pitch * harmonic as f32;
            if hz > PITCH_TOP {
                break;
            }
            score += weight * (peak(hz) - peak(hz + 0.5 * pitch));
            weight *= 0.8;
        }
        if score > best.1 {
            best = (pitch, score);
        }
        pitch *= 2f32.powf(1.0 / 48.0);
    }
    (best.1 > 0.0).then_some(best.0)
}

/// A stem's stereo image in one band: the covariance of its left and right
/// over the clip, normalised by its power. Learnt sums first, then settled.
#[derive(Debug, Clone, Copy, Default)]
struct Image {
    left: f32,
    right: f32,
    cross: Complex32,
    power: f32,
}

impl Image {
    fn learn(&mut self, left: Complex32, right: Complex32) {
        let (l, r) = (left.norm_sqr(), right.norm_sqr());
        self.left += l;
        self.right += r;
        self.cross += left * right.conj();
        self.power += 0.5 * (l + r);
    }

    /// Adds `other`'s sums, `weight` times.
    fn add(&mut self, other: &Image, weight: f32) {
        self.left += other.left * weight;
        self.right += other.right * weight;
        self.cross += other.cross * weight;
        self.power += other.power * weight;
    }

    /// A settled image `along` the way to `other`'s.
    fn blend(&self, other: &Image, along: f32) -> Image {
        let keep = 1.0 - along;
        Image {
            left: self.left * keep + other.left * along,
            right: self.right * keep + other.right * along,
            cross: self.cross * keep + other.cross * along,
            power: self.power * keep + other.power * along,
        }
    }

    /// Divides the sums by the power, with a little of the identity so the
    /// image is never singular; a stem never heard here is centred.
    fn settle(&mut self) {
        if self.power > 1e-20 {
            self.left /= self.power;
            self.right /= self.power;
            self.cross /= self.power;
        } else {
            *self = Self {
                left: 1.0,
                right: 1.0,
                cross: Complex32::new(1.0, 0.0),
                power: 0.0,
            };
        }
        let loading = 1e-3 * (self.left + self.right);
        self.left += loading;
        self.right += loading;
    }
}

/// One bin shared between the stems by the multichannel Wiener filter:
/// each stem's power `v` (from its mask) and image `R` give it
/// `v R (sum of v R)^-1 x`, so the shares still add up to `x`.
fn wiener_stereo(
    images: &[Image; 4],
    mask: [f32; 4],
    power: f32,
    x: [Complex32; 2],
) -> [[Complex32; 2]; 4] {
    let mix_power = 0.5 * (x[0].norm_sqr() + x[1].norm_sqr());
    let powers = mask.map(|m| m.powf(power) * mix_power);
    let (mut c00, mut c11, mut c01) = (0.0f32, 0.0f32, Complex32::default());
    for (image, v) in images.iter().zip(powers) {
        c00 += v * image.left;
        c11 += v * image.right;
        c01 += image.cross * v;
    }
    let regular = 1e-9 * (c00 + c11) + 1e-24;
    c00 += regular;
    c11 += regular;
    let det = c00 * c11 - c01.norm_sqr();
    let mut shares = [[Complex32::default(); 2]; 4];
    if det <= 1e-30 {
        for (stem, share) in shares.iter_mut().enumerate() {
            *share = [x[0] * mask[stem], x[1] * mask[stem]];
        }
        return shares;
    }
    // y = C^-1 x
    let y = [
        (x[0] * c11 - c01 * x[1]) / det,
        (x[1] * c00 - c01.conj() * x[0]) / det,
    ];
    for (stem, share) in shares.iter_mut().enumerate() {
        let (image, v) = (images[stem], powers[stem]);
        *share = [
            (y[0] * image.left + image.cross * y[1]) * v,
            (image.cross.conj() * y[0] + y[1] * image.right) * v,
        ];
    }
    shares
}

trait MapStems {
    fn map_stems(self, f: impl FnMut(Vec<Vec<f32>>) -> DecodedAudio) -> [DecodedAudio; 4];
}

impl MapStems for Vec<Vec<Vec<f32>>> {
    fn map_stems(self, mut f: impl FnMut(Vec<Vec<f32>>) -> DecodedAudio) -> [DecodedAudio; 4] {
        let mut stems = self.into_iter().map(&mut f);
        std::array::from_fn(|_| {
                stems.next().unwrap_or(DecodedAudio {
                    channels: Vec::new(),
                    sample_rate: 0,
                })
            })
    }
}

#[cfg(test)]
#[path = "stems_stretch_tests.rs"]
mod stretch_tests;

#[cfg(test)]
#[path = "stems_tests.rs"]
mod tests;
