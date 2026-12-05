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
    .expect("never stopped")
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
        std::array::from_fn(|_| stems.next().expect("four stems"))
    }
}

#[cfg(test)]
#[path = "stems_stretch_tests.rs"]
mod stretch_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn energy(samples: &[f32]) -> f32 {
        samples.iter().map(|s| s * s).sum()
    }

    /// Two seconds: a kick-like click every half second, a 55 Hz bass, a
    /// 900 Hz tone in the centre and a 3 kHz tone on the sides only.
    fn mix() -> DecodedAudio {
        let frames = 2 * RATE as usize;
        let mut left = vec![0.0f32; frames];
        let mut right = vec![0.0f32; frames];
        for i in 0..frames {
            let t = i as f32 / RATE as f32;
            let bass = 0.3 * (std::f32::consts::TAU * 55.0 * t).sin();
            let centre = 0.2 * (std::f32::consts::TAU * 900.0 * t).sin();
            let side = 0.2 * (std::f32::consts::TAU * 3_000.0 * t).sin();
            let since_hit = i % (RATE as usize / 2);
            let click = if since_hit < 64 {
                0.8 * (if since_hit.is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                }) * (-(since_hit as f32) / 16.0).exp()
            } else {
                0.0
            };
            left[i] = bass + centre + side + click;
            right[i] = bass + centre - side + click;
        }
        DecodedAudio {
            channels: vec![left, right],
            sample_rate: RATE,
        }
    }

    /// The sung line, a note a beat.
    const MELODY: [f32; 8] = [220.0, 246.9, 261.6, 293.7, 329.6, 293.7, 261.6, 246.9];

    /// Four seconds of a song whose stems are known: a kit (kick, snare,
    /// hats) and a bass in the centre, a sung line with vibrato in the
    /// centre, chords spread to the sides.
    fn song() -> [DecodedAudio; 4] {
        let frames = 4 * RATE as usize;
        let rate = RATE as f32;
        let mut seed = 0x1234_5678u32;
        let mut white = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let beat = RATE as usize / 2;
        let mut stems: [Vec<[f32; 2]>; 4] = std::array::from_fn(|_| vec![[0.0; 2]; frames]);
        let tau = std::f32::consts::TAU;
        let (mut kick_phase, mut low, mut voice_phase) = (0.0f32, 0.0f32, 0.0f64);
        for i in 0..frames {
            let t = i as f32 / rate;
            // Drums.
            let since = (i % beat) as f32 / rate;
            let kick_hz = 50.0 * (1.0 + 3.0 * (-since / 0.03).exp());
            kick_phase = (kick_phase + kick_hz / rate).fract();
            let kick = (tau * kick_phase).sin() * (-since / 0.25).exp() * 0.7;
            let off = ((i + beat / 2) % beat) as f32 / rate;
            let noise = white();
            low += 0.3 * (noise - low);
            let snare = if (i / (beat / 2)) % 2 == 1 {
                (noise - low) * (-off / 0.08).exp() * 0.5
            } else {
                0.0
            };
            let quarter = (i % (beat / 2)) as f32 / rate;
            let hat = (noise - low) * (-quarter / 0.02).exp() * 0.15;
            let d = kick + snare + hat;
            stems[0][i] = [d, d];
            // Bass: a saw an octave below the line, changing each beat.
            let notes = [55.0, 55.0, 65.4, 49.0];
            let bass_hz = notes[(i / beat) % notes.len()];
            let mut b = 0.0;
            for k in 1..6 {
                b += (tau * bass_hz * k as f32 * t).sin() / k as f32;
            }
            b *= 0.25;
            stems[1][i] = [b, b];
            // Vocals: a voice with vibrato and its harmonics, note by note.
            let note = (i / beat) % MELODY.len();
            let vibrato = (tau * 5.5 * t).sin() * 0.015;
            let voice_hz = MELODY[note] * (1.0 + vibrato);
            // The phase follows the pitch, so the vibrato stays a vibrato.
            voice_phase = (voice_phase + f64::from(voice_hz) / f64::from(rate)).fract();
            let within = (i % beat) as f32 / beat as f32;
            let swell = (std::f32::consts::PI * within).sin().powf(0.5);
            let mut v = 0.0;
            for (k, level) in [1.0, 0.6, 0.45, 0.3, 0.2, 0.12].iter().enumerate() {
                v += level * (tau * (voice_phase * (k + 1) as f64).fract() as f32).sin();
            }
            v *= 0.12 * swell;
            stems[2][i] = [v, v];
            // Other: two chord voices on each side, held for two beats.
            let chords = [[392.0, 493.9, 587.3], [349.2, 440.0, 523.3]];
            let chord = chords[(i / (2 * beat)) % 2];
            let left = (tau * chord[0] * t).sin() + 0.7 * (tau * chord[1] * 2.0 * t).sin();
            let right = (tau * chord[2] * t).sin() + 0.7 * (tau * chord[1] * t).sin();
            // And keys in the centre, as a piano often sits: a struck chord
            // each two beats, above the voice.
            let since_chord = (i % (2 * beat)) as f32 / rate;
            let keys_chord = [[523.3, 659.3, 784.0], [587.3, 698.5, 880.0]][(i / (2 * beat)) % 2];
            let keys: f32 = keys_chord
                .iter()
                .map(|hz| (tau * hz * t).sin() + 0.3 * (tau * 2.0 * hz * t).sin())
                .sum::<f32>()
                * 0.03
                * (-since_chord / 0.6).exp();
            stems[3][i] = [0.08 * left + keys, 0.08 * right + keys];
        }
        stems.map(|stem| DecodedAudio {
            channels: vec![
                stem.iter().map(|s| s[0]).collect(),
                stem.iter().map(|s| s[1]).collect(),
            ],
            sample_rate: RATE,
        })
    }

    fn mixed(stems: &[DecodedAudio; 4]) -> DecodedAudio {
        let frames = stems[0].num_frames();
        DecodedAudio {
            channels: (0..2)
                .map(|c| {
                    (0..frames)
                        .map(|i| stems.iter().map(|s| s.channels[c][i]).sum())
                        .collect()
                })
                .collect(),
            sample_rate: RATE,
        }
    }

    /// Signal to distortion ratio of each estimated stem, in dB.
    fn sdr(truth: &[DecodedAudio; 4], estimate: &[DecodedAudio; 4]) -> [f32; 4] {
        std::array::from_fn(|stem| {
            let (mut signal, mut error) = (0.0f64, 0.0f64);
            for c in 0..2 {
                for (s, e) in truth[stem].channels[c]
                    .iter()
                    .zip(&estimate[stem].channels[c])
                {
                    signal += f64::from(s * s);
                    error += f64::from((s - e) * (s - e));
                }
            }
            (10.0 * (signal / error.max(1e-12)).log10()) as f32
        })
    }

    /// The settings of the first version, kept to measure against.
    const FIRST_VERSION: Settings = Settings {
        size: 2048,
        time_reach: 0.1,
        frequency_reach: 170.0,
        mask_power: 2.0,
        centre_power: 4,
        centre_reach: 0,
        bass_to: BASS_TO,
        bass_harmonics: 0,
        excess: 0.0,
        broadband: 0.0,
        wiener: false,
        wiener_power: 2.0,
        wiener_seconds: 0.0,
        voice_pitch: 0.0,
        voicing: 0.3,
        pitch_protect: 0.0,
    };

    #[test]
    fn the_excess_of_hit_frames_keeps_the_attacks_in_drums() {
        let truth = song();
        let mix = mixed(&truth);
        let base = Settings {
            wiener: false,
            ..Settings::for_rate(RATE)
        };
        let with = separate_with(&mix, base, |_| {});
        let without = separate_with(
            &mix,
            Settings {
                excess: 0.0,
                ..base
            },
            |_| {},
        );
        let [_, error, bleed] = attacks(&truth, &with);
        let [_, error_before, bleed_before] = attacks(&truth, &without);
        assert!(error < error_before - 0.3, "{error} {error_before}");
        assert!(bleed < bleed_before - 0.1, "{bleed} {bleed_before}");
        let (now, before) = (sdr(&truth, &with), sdr(&truth, &without));
        assert!(now[0] > before[0] + 0.3, "drums {now:?} {before:?}");
        assert!(now[1] > before[1] + 0.3, "bass {now:?} {before:?}");
        // The price: a little of the voice's vibrato.
        assert!(now[2] > before[2] - 0.2, "vocals {now:?} {before:?}");
    }

    #[test]
    fn the_wiener_filter_improves_every_stem_and_keeps_the_sum() {
        let truth = song();
        let mix = mixed(&truth);
        let base = Settings::for_rate(RATE);
        assert!(base.wiener);
        let with = separate_with(&mix, base, |_| {});
        let without = separate_with(
            &mix,
            Settings {
                wiener: false,
                ..base
            },
            |_| {},
        );
        let (now, before) = (sdr(&truth, &with), sdr(&truth, &without));
        for stem in 0..4 {
            assert!(
                now[stem] > before[stem] - 0.02,
                "{stem}: {now:?} {before:?}"
            );
        }
        // The image tells the sides (chords) from the centre (voice, keys).
        let mean = |stems: [f32; 4]| stems.iter().sum::<f32>() / 4.0;
        assert!(mean(now) > mean(before) + 0.3, "{now:?} {before:?}");
        assert!(now[3] > before[3] + 0.4, "other {now:?} {before:?}");
        let [_, error, bleed] = attacks(&truth, &with);
        let [_, error_before, bleed_before] = attacks(&truth, &without);
        assert!(error <= error_before + 0.05 && bleed <= bleed_before + 0.05);
    }

    #[test]
    fn the_settings_separate_better_than_the_first_version_on_every_stem() {
        let truth = song();
        let mix = mixed(&truth);
        let now = sdr(&truth, &separate(&mix, |_| {}));
        let before = sdr(&truth, &separate_with(&mix, FIRST_VERSION, |_| {}));
        for stem in 0..4 {
            assert!(now[stem] > before[stem], "{stem}: {now:?} {before:?}");
        }
        assert!(now.iter().sum::<f32>() / 4.0 > 2.4, "{now:?}");
    }

    #[test]
    #[ignore = "times three minutes of stereo; run with --ignored --nocapture"]
    fn time_three_minutes_of_stereo() {
        let short = mixed(&song());
        let repeats = 45;
        let long = DecodedAudio {
            channels: short
                .channels
                .iter()
                .map(|channel| channel.repeat(repeats))
                .collect(),
            sample_rate: RATE,
        };
        let started = std::time::Instant::now();
        let stems = separate(&long, |_| {});
        println!(
            "{:.0} s of stereo separated in {:.1} s",
            long.num_frames() as f32 / RATE as f32,
            started.elapsed().as_secs_f32()
        );
        assert_eq!(stems[0].num_frames(), long.num_frames());
    }

    /// Where the song's kick, snare and hats strike, in frames.
    fn hits() -> Vec<usize> {
        let quarter = RATE as usize / 8;
        (1..4 * RATE as usize / quarter)
            .map(|k| k * quarter)
            .collect()
    }

    /// How the estimate keeps the attacks, in dB against the hits' energy:
    /// the Drums stem's error in the 10 ms before each hit, its error in the
    /// 10 ms after (lower is a truer attack), and what the other stems carry
    /// there that is not theirs (lower is less bleed).
    fn attacks(truth: &[DecodedAudio; 4], estimate: &[DecodedAudio; 4]) -> [f32; 3] {
        let span = RATE as usize / 100;
        let (mut hit, mut before, mut error, mut bleed) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for at in hits() {
            for c in 0..2 {
                let truth_drums = &truth[0].channels[c];
                let drums = &estimate[0].channels[c];
                for i in at - span..at {
                    before += f64::from((drums[i] - truth_drums[i]).powi(2));
                }
                for i in at..at + span {
                    hit += f64::from(truth_drums[i].powi(2));
                    error += f64::from((drums[i] - truth_drums[i]).powi(2));
                    for stem in 1..4 {
                        let wrong = estimate[stem].channels[c][i] - truth[stem].channels[c][i];
                        bleed += f64::from(wrong.powi(2));
                    }
                }
            }
        }
        let db = |x: f64| (10.0 * (x / hit.max(1e-12)).log10()) as f32;
        [db(before), db(error), db(bleed)]
    }

    #[test]
    fn the_voice_pitch_is_found_on_every_note_of_the_song() {
        let truth = song();
        let voice = &truth[2].channels[0];
        let size = 2048;
        let fft = FftPlanner::<f32>::new().plan_fft_forward(size);
        let beat = RATE as usize / 2;
        for (note, sung) in MELODY.iter().enumerate() {
            let at = note * beat + beat / 2 - size / 2;
            let mut buffer: Vec<Complex32> = (0..size)
                .map(|i| {
                    let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos();
                    Complex32::new(voice[at + i] * w, 0.0)
                })
                .collect();
            fft.process(&mut buffer);
            let heard: Vec<f32> = buffer[..size / 2 + 1].iter().map(|c| c.norm()).collect();
            let bin_hz = RATE as f32 / size as f32;
            let found = voice_pitch(&heard, bin_hz).unwrap_or(0.0);
            assert!(
                (found / sung - 1.0).abs() < 0.03,
                "note {note}: {sung} -> {found}"
            );
            assert!(
                voice_comb(&heard, bin_hz, 0.3).is_some(),
                "note {note} not sung"
            );
        }
    }

    #[test]
    #[ignore = "compares settings; run with --ignored --nocapture"]
    fn compare_settings_on_a_song_with_known_stems() {
        let truth = song();
        let mix = mixed(&truth);
        let base = Settings::for_rate(RATE);
        let variants = [
            ("FONIQ", base),
            (
                "without the pitch",
                Settings {
                    voice_pitch: 0.0,
                    pitch_protect: 0.0,
                    ..base
                },
            ),
            (
                "without Wiener",
                Settings {
                    wiener: false,
                    ..base
                },
            ),
            (
                "without excess",
                Settings {
                    excess: 0.0,
                    ..base
                },
            ),
            (
                "without bass harmonics",
                Settings {
                    bass_harmonics: 0,
                    ..base
                },
            ),
            ("first version", FIRST_VERSION),
        ];
        for (name, settings) in variants {
            let estimate = separate_with(&mix, settings, |_| {});
            let got = sdr(&truth, &estimate);
            let mean = got.iter().sum::<f32>() / 4.0;
            let [before, error, bleed] = attacks(&truth, &estimate);
            println!(
                "{name:>18}: drums {:5.2} bass {:5.2} vocals {:5.2} other {:5.2} | mean {mean:5.2} | before {before:6.2} attack error {error:6.2} bleed {bleed:6.2}",
                got[0], got[1], got[2], got[3]
            );
        }
    }

    #[test]
    fn the_stems_add_up_to_the_source() {
        let source = mix();
        let stems = separate(&source, |_| {});
        for channel in 0..2 {
            let worst = (0..source.num_frames())
                .map(|i| {
                    let sum: f32 = stems.iter().map(|stem| stem.channels[channel][i]).sum();
                    (sum - source.channels[channel][i]).abs()
                })
                .fold(0.0f32, f32::max);
            assert!(worst < 1e-3, "{worst}");
        }
    }

    #[test]
    fn each_part_of_the_mix_lands_mostly_in_its_stem() {
        let source = mix();
        let stems = separate(&source, |_| {});
        let level = |stem: Stem, hz: f32| {
            let audio = &stems[Stem::ALL.iter().position(|s| *s == stem).unwrap()];
            let w = std::f32::consts::TAU * hz / RATE as f32;
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for (i, sample) in audio.channels[0].iter().enumerate() {
                re += sample * (w * i as f32).cos();
                im += sample * (w * i as f32).sin();
            }
            (re * re + im * im).sqrt()
        };
        let share = |hz: f32, stem: Stem| {
            let all: f32 = Stem::ALL.iter().map(|s| level(*s, hz)).sum();
            level(stem, hz) / all
        };
        assert!(
            share(55.0, Stem::Bass) > 0.6,
            "bass {}",
            share(55.0, Stem::Bass)
        );
        assert!(
            share(900.0, Stem::Vocals) > 0.6,
            "voice {}",
            share(900.0, Stem::Vocals)
        );
        assert!(
            share(3_000.0, Stem::Other) > 0.6,
            "sides {}",
            share(3_000.0, Stem::Other)
        );
        // The clicks: the drum stem is loud at each hit and quiet between.
        let hit = RATE as usize / 2;
        let at_hit = energy(&stems[0].channels[0][hit - 32..hit + 96]);
        let between = hit + RATE as usize / 4;
        let away = energy(&stems[0].channels[0][between - 32..between + 96]);
        assert!(at_hit > 4.0 * away, "{at_hit} {away}");
    }

    #[test]
    fn silence_and_nothing_separate_into_silence() {
        let silent = DecodedAudio {
            channels: vec![vec![0.0; 5_000]],
            sample_rate: RATE,
        };
        for stem in separate(&silent, |_| {}) {
            assert_eq!(stem.channels.len(), 1);
            assert!(stem.channels[0].iter().all(|sample| *sample == 0.0));
        }
        let none = DecodedAudio {
            channels: vec![],
            sample_rate: RATE,
        };
        assert_eq!(separate(&none, |_| {})[0].num_frames(), 0);
    }
}
