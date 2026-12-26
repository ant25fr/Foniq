//! The volume, the sample's life (load, unload, degenerate files), the output
//! layout, the voices a pad or a keyboard takes, and what moves the pitch
//! from outside: bend, wheel and LFO.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;

use super::*;
use crate::sampler_slices::SliceMap;
use crate::sampler_slices::MAX_PLAYHEADS;

const RATE: f32 = 48_000.0;
/// The default volume, which a constant sample of 0.5 comes out at 0.4 with.
const DEFAULT_VOLUME: f32 = 0.8;

fn audio(channels: Vec<Vec<f32>>) -> Arc<DecodedAudio> {
    Arc::new(DecodedAudio {
        channels,
        sample_rate: 48_000,
    })
}

fn constant() -> Arc<DecodedAudio> {
    audio(vec![vec![0.5; 96_000], vec![0.5; 96_000]])
}

fn sine(hz: f32) -> Arc<DecodedAudio> {
    let data: Vec<f32> = (0..96_000)
        .map(|i| (std::f32::consts::TAU * hz * i as f32 / RATE).sin())
        .collect();
    audio(vec![data.clone(), data])
}

fn sampler(sample: Arc<DecodedAudio>, edits: &[(usize, f32)]) -> Sampler {
    let mut sampler = Sampler::new(RATE);
    drop(sampler.load_sample(sample, "test.wav".into()));
    for &(index, value) in edits {
        sampler.set_param(index, value);
    }
    sampler
}

/// The left channel of `frames` rendered in stereo.
fn render(sampler: &mut Sampler, frames: usize) -> Vec<f32> {
    let mut buffer = vec![0.0; frames * 2];
    sampler.render(&mut buffer, 2);
    buffer.chunks(2).map(|frame| frame[0]).collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
}

fn rising_crossings(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
        .count()
}

fn active(sampler: &Sampler) -> usize {
    sampler.voices.iter().filter(|voice| voice.active()).count()
}

fn level_at_volume(volume: f32) -> f32 {
    let mut sampler = sampler(constant(), &[(param::VOLUME, volume)]);
    sampler.note_on(60, 127);
    render(&mut sampler, 4_800)[4_799]
}

#[test]
fn the_volume_scales_the_output_in_proportion() {
    for volume in [0.0, 0.25, DEFAULT_VOLUME, 1.0] {
        let level = level_at_volume(volume);
        assert!((level - 0.5 * volume).abs() < 1e-4, "{volume}: {level}");
    }
}

#[test]
fn the_volume_is_held_between_silence_and_unity() {
    let mut sampler = sampler(constant(), &[]);
    assert_eq!(sampler.get_param(param::VOLUME), DEFAULT_VOLUME);
    for (given, held) in [(-3.0, 0.0), (7.0, 1.0)] {
        assert!(sampler.set_param(param::VOLUME, given));
        assert_eq!(sampler.get_param(param::VOLUME), held);
    }
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(!sampler.set_param(param::VOLUME, bad));
        assert_eq!(sampler.get_param(param::VOLUME), 1.0);
    }
}

#[test]
fn a_volume_turned_under_a_held_note_glides_instead_of_clicking() {
    let mut sampler = sampler(constant(), &[(param::VOLUME, 1.0)]);
    sampler.note_on(60, 127);
    let before = render(&mut sampler, 4_800)[4_799];
    sampler.set_param(param::VOLUME, 0.0);

    let after = render(&mut sampler, 4_800);

    let mut last = before;
    for &sample in &after {
        assert!(
            (sample - last).abs() < 0.01,
            "a jump from {last} to {sample}"
        );
        last = sample;
    }
    assert!(after[4_799] < 1e-3, "it still arrives: {}", after[4_799]);
}

#[test]
fn render_adds_to_what_the_buffer_holds_and_leaves_extra_channels_alone() {
    let mut sampler = sampler(constant(), &[]);
    sampler.note_on(60, 127);
    let mut buffer = vec![0.25; 4 * 2_400];
    sampler.render(&mut buffer, 4);
    let last = &buffer[buffer.len() - 4..];
    assert!((last[0] - 0.65).abs() < 1e-3 && (last[1] - 0.65).abs() < 1e-3);
    assert_eq!(&last[2..], &[0.25, 0.25]);
}

#[test]
fn mono_and_no_channels_and_a_short_last_frame_are_safe() {
    let mut sampler = sampler(constant(), &[]);
    sampler.note_on(60, 127);
    let mut mono = vec![0.0; 2_400];
    sampler.render(&mut mono, 1);
    assert!((mono[2_399] - 0.4).abs() < 1e-3);
    let mut untouched = vec![0.25; 8];
    sampler.render(&mut untouched, 0);
    assert_eq!(untouched, vec![0.25; 8]);
    let mut uneven = vec![0.0; 7];
    sampler.render(&mut uneven, 2);
    assert_eq!(uneven[6], 0.0, "half a frame is left alone");
}

#[test]
fn a_mono_sample_sounds_on_both_sides() {
    let mut sampler = sampler(audio(vec![vec![0.5; 9_600]]), &[]);
    sampler.note_on(60, 127);
    let mut buffer = vec![0.0; 2_400];
    sampler.render(&mut buffer, 2);
    assert_eq!(buffer[2_398], buffer[2_399]);
    assert!((buffer[2_398] - 0.4).abs() < 1e-3);
}

#[test]
fn files_with_nothing_to_play_stay_silent() {
    for empty in [
        audio(Vec::new()),
        audio(vec![Vec::new()]),
        audio(vec![vec![0.5]]),
    ] {
        let frames = empty.num_frames();
        let mut sampler = sampler(empty, &[(param::LOOP, 1.0)]);
        sampler.note_on(60, 127);
        assert!(peak(&render(&mut sampler, 480)) <= 0.5, "{frames} frames");
    }
}

#[test]
fn an_end_at_or_before_the_start_plays_nothing() {
    for (start, end) in [(0.5, 0.5), (0.8, 0.2), (1.0, 1.0)] {
        let mut sampler = sampler(constant(), &[(param::START, start), (param::END, end)]);
        sampler.note_on(60, 127);
        assert_eq!(active(&sampler), 0, "{start} to {end}");
        assert_eq!(peak(&render(&mut sampler, 480)), 0.0);
    }
}

#[test]
fn a_loop_too_short_to_play_falls_back_to_the_whole_trim() {
    let mut sampler = sampler(
        audio(vec![vec![0.5; 1_000]]),
        &[
            (param::LOOP, 1.0),
            (param::LOOP_START, 0.5),
            (param::LOOP_END, 0.5),
        ],
    );
    sampler.note_on(60, 127);
    let out = render(&mut sampler, 9_600);
    assert!(
        (out[9_599] - 0.4).abs() < 1e-3,
        "still looping: {}",
        out[9_599]
    );
}

#[test]
fn loading_and_unloading_hand_the_old_sample_back() {
    let first = constant();
    let mut sampler = Sampler::new(RATE);
    assert!(sampler
        .load_sample(first.clone(), "first".into())
        .is_empty());
    sampler.note_on(60, 127);

    let retired = sampler.load_sample(constant(), "second".into());

    assert_eq!(retired.name.as_deref(), Some("first"));
    assert!(retired.sample.is_some_and(|old| Arc::ptr_eq(&old, &first)));
    assert!(!sampler.sounding(), "a new sample starts from silence");

    sampler.note_on(60, 127);
    let retired = sampler.unload();

    assert_eq!(retired.name.as_deref(), Some("second"));
    assert_eq!(sampler.sample_name(), None);
    sampler.note_on(60, 127);
    assert_eq!(peak(&render(&mut sampler, 480)), 0.0);
}

#[test]
fn a_rename_hands_back_the_old_name_and_keeps_the_sample() {
    let mut sampler = sampler(constant(), &[]);
    assert_eq!(
        sampler.rename(Some("new".into())).as_deref(),
        Some("test.wav")
    );
    assert_eq!(sampler.sample_name(), Some("new"));
    sampler.note_on(60, 127);
    assert!(peak(&render(&mut sampler, 480)) > 0.1);
}

#[test]
fn a_key_struck_again_takes_its_own_voice_over() {
    let mut sampler = sampler(constant(), &[]);
    for _ in 0..4 {
        sampler.note_on(60, 100);
    }
    assert_eq!(active(&sampler), 1);
}

#[test]
fn strikes_ring_together_up_to_the_voices_there_are_and_choke_stops_them() {
    let mut sampler = sampler(
        constant(),
        &[(param::ONE_SHOT, 1.0), (param::RELEASE, 0.01)],
    );
    sampler.strike(0);
    assert_eq!(active(&sampler), 0, "a velocity of zero is no hit");
    for _ in 0..MAX_VOICES * 2 {
        sampler.strike(100);
    }
    assert_eq!(active(&sampler), MAX_VOICES);
    sampler.note_off(PAD_NOTE);
    render(&mut sampler, 2_400);
    assert_eq!(active(&sampler), MAX_VOICES, "a one-shot ignores note-off");

    sampler.choke();
    render(&mut sampler, 2_400);

    assert_eq!(active(&sampler), 0);
}

#[test]
fn a_note_on_at_velocity_zero_releases() {
    let mut sampler = sampler(constant(), &[(param::RELEASE, 0.001)]);
    sampler.note_on(60, 100);
    render(&mut sampler, 480);
    sampler.note_on(60, 0);
    render(&mut sampler, 4_800);
    assert!(!sampler.sounding());
}

#[test]
fn the_pitch_bend_moves_a_held_note() {
    let mut sampler = sampler(sine(440.0), &[]);
    sampler.note_on(60, 127);
    sampler.set_pitch_bend(12.0);
    render(&mut sampler, 4_800);
    let crossings = rising_crossings(&render(&mut sampler, 24_000));
    assert!(
        (438..=442).contains(&crossings),
        "{crossings} in half a second"
    );
}

#[test]
fn the_wheel_and_the_lfo_bend_the_pitch_and_the_cutoff() {
    let take = |edits: &[(usize, f32)], wheel: f32| {
        let mut sampler = sampler(sine(440.0), edits);
        sampler.set_modulation(wheel);
        sampler.note_on(60, 127);
        render(&mut sampler, 24_000)
    };
    let plain = take(&[], 0.0);
    assert_ne!(take(&[], 1.0), plain, "the wheel");
    let pitch = [
        (param::LFO_TARGET, lfo_target::PITCH as f32),
        (param::LFO_AMOUNT, 1.0),
    ];
    assert_ne!(take(&pitch, 0.0), plain, "the LFO on pitch");
    let low_pass = [
        (param::FILTER_TYPE, filter_type::LP12 as f32),
        (param::CUTOFF, 440.0),
    ];
    let mut swept = low_pass.to_vec();
    swept.extend([
        (param::LFO_TARGET, lfo_target::CUTOFF as f32),
        (param::LFO_AMOUNT, 1.0),
    ]);
    assert_ne!(take(&swept, 0.0), take(&low_pass, 0.0), "the LFO on cutoff");
}

#[test]
fn an_unusable_host_rate_falls_back_to_48_khz() {
    for rate in [0.0, -44_100.0, f32::NAN, f32::INFINITY] {
        assert_eq!(Sampler::new(rate).activation_sample_rate(), Some(48_000));
    }
}

/// The level of a constant sample 0.05, 0.25 and 0.45 s into a note whose
/// envelope falls to nothing after its peak.
fn levels_with_hold(hold: f32) -> [f32; 3] {
    let mut sampler = sampler(
        constant(),
        &[
            (param::HOLD, hold),
            (param::DECAY, 0.05),
            (param::SUSTAIN, 0.0),
        ],
    );
    sampler.note_on(60, 127);
    let out = render(&mut sampler, 24_000);
    [out[2_400], out[12_000], out[21_600]]
}

#[test]
fn the_hold_keeps_the_peak_before_the_decay() {
    let [early, middle, late] = levels_with_hold(0.0);
    assert!(early < 0.01 && middle == 0.0 && late == 0.0, "{early}");

    let [early, middle, late] = levels_with_hold(0.3);

    assert!((early - 0.4).abs() < 1e-4, "at the peak: {early}");
    assert!((middle - 0.4).abs() < 1e-4, "still held: {middle}");
    assert!(late < 0.001, "then it decays: {late}");
}

#[test]
fn a_note_released_while_held_still_releases() {
    let mut sampler = sampler(constant(), &[(param::HOLD, 2.0), (param::RELEASE, 0.01)]);
    sampler.note_on(60, 127);
    render(&mut sampler, 480);
    sampler.note_off(60);
    render(&mut sampler, 4_800);
    assert!(!sampler.sounding());
}

#[test]
fn the_gain_is_in_decibels_above_and_below_the_volume() {
    for (db, factor) in [(0.0, 1.0), (6.0206, 2.0), (-6.0206, 0.5), (24.0, 15.849)] {
        let mut sampler = sampler(constant(), &[(param::GAIN, db)]);
        sampler.note_on(60, 127);
        let level = render(&mut sampler, 4_800)[4_799];
        assert!((level - 0.4 * factor).abs() < 1e-3, "{db} dB: {level}");
    }
}

#[test]
fn a_gain_turned_under_a_held_note_glides_instead_of_clicking() {
    let mut sampler = sampler(constant(), &[]);
    sampler.note_on(60, 127);
    let mut last = render(&mut sampler, 4_800)[4_799];
    sampler.set_param(param::GAIN, 12.0);
    for sample in render(&mut sampler, 4_800) {
        assert!(
            (sample - last).abs() < 0.02,
            "a jump from {last} to {sample}"
        );
        last = sample;
    }
    assert!((last - 0.4 * 3.981).abs() < 1e-2, "it arrives: {last}");
}

#[test]
fn a_project_saved_before_hold_and_gain_plays_as_it_did() {
    let old = sampler(constant(), &[]);
    assert_eq!(old.get_param(param::HOLD), 0.0);
    assert_eq!(old.get_param(param::GAIN), 0.0);
    assert_eq!(level_at_volume(DEFAULT_VOLUME), 0.5 * DEFAULT_VOLUME);
}

/// Four quarters of a second each, at 0.1, 0.2, 0.3 and 0.4.
fn quarters() -> Arc<DecodedAudio> {
    let data: Vec<f32> = (0..48_000).map(|i| (i / 12_000 + 1) as f32 * 0.1).collect();
    audio(vec![data.clone(), data])
}

fn sliced(edits: &[(usize, f32)]) -> Sampler {
    let mut sampler = sampler(
        quarters(),
        &[(param::SLICE_MODE, 2.0), (param::SLICE_COUNT, 4.0)],
    );
    for &(index, value) in edits {
        sampler.set_param(index, value);
    }
    sampler
}

/// The level 0.1 s into the note.
fn heard(sampler: &mut Sampler, note: u8) -> f32 {
    sampler.reset();
    sampler.note_on(note, 127);
    render(sampler, 4_800)[4_799]
}

#[test]
fn the_keys_from_the_root_each_play_their_slice_at_its_own_pitch() {
    let mut sampler = sliced(&[]);
    for (slice, note) in (60..64).enumerate() {
        let level = heard(&mut sampler, note);
        let expected = (slice + 1) as f32 * 0.1 * DEFAULT_VOLUME;
        assert!((level - expected).abs() < 1e-4, "{note}: {level}");
    }
    assert_eq!(heard(&mut sampler, 59), 0.0, "below the first slice");
    assert_eq!(heard(&mut sampler, 64), 0.0, "past the last one");
}

#[test]
fn a_slice_stops_where_the_next_begins_unless_it_loops() {
    let mut once = sliced(&[]);
    once.note_on(60, 127);
    let out = render(&mut once, 24_000);
    assert!(peak(&out[12_100..]) == 0.0, "it ran into the next slice");

    let mut looping = sliced(&[(param::LOOP, 1.0)]);
    looping.note_on(61, 127);
    let out = render(&mut looping, 48_000);
    assert!((out[47_999] - 0.2 * DEFAULT_VOLUME).abs() < 1e-4);
    assert!((peak(&out) - 0.2 * DEFAULT_VOLUME).abs() < 1e-4);
}

#[test]
fn slices_are_cut_inside_the_trim() {
    let mut sampler = sliced(&[(param::START, 0.5), (param::SLICE_COUNT, 2.0)]);
    let level = heard(&mut sampler, 60);
    assert!((level - 0.3 * DEFAULT_VOLUME).abs() < 1e-4, "{level}");
    assert_eq!(heard(&mut sampler, 62), 0.0);
}

#[test]
fn a_slice_taken_away_under_a_held_note_frees_its_voice() {
    let mut sampler = sliced(&[(param::LOOP, 1.0)]);
    sampler.note_on(63, 127);
    render(&mut sampler, 480);
    sampler.set_param(param::SLICE_COUNT, 2.0);
    assert_eq!(peak(&render(&mut sampler, 480)), 0.0);
    assert_eq!(active(&sampler), 0);
}

#[test]
fn a_map_of_another_sample_is_left_out() {
    let mut data = vec![0.0; 96_000];
    data[40_000..42_000].fill(0.9);
    let other = SliceMap::analyse(&audio(vec![data]));
    let mut sampler = sliced(&[(param::SLICE_MODE, 1.0)]);

    sampler.set_sample_slices(&other);

    assert!((heard(&mut sampler, 60) - 0.1 * DEFAULT_VOLUME).abs() < 1e-4);
    assert_eq!(heard(&mut sampler, 61), 0.0, "one slice: the whole sample");
}

#[test]
fn the_attacks_found_are_what_the_keys_play() {
    let mut data = vec![0.0; 48_000];
    for (start, level) in [(4_800, 0.9), (24_000, 0.6)] {
        for i in 0..4_000 {
            data[start + i] = level * (-(i as f32) / 800.0).exp() * (i as f32 * 0.7).cos();
        }
    }
    let sample = audio(vec![data]);
    let map = SliceMap::analyse(&sample);
    let mut sampler = sampler(sample, &[(param::SLICE_MODE, 1.0)]);
    sampler.set_sample_slices(&map);

    let mut first = |note| {
        sampler.reset();
        sampler.note_on(note, 127);
        peak(&render(&mut sampler, 2_400))
    };

    assert_eq!(first(60), 0.0, "what comes before the first attack");
    assert!(first(61) > 0.5);
    assert!(first(62) > 0.3);
}

fn stretched(speed: f32, edits: &[(usize, f32)]) -> Sampler {
    let mut all = vec![(param::STRETCH, 1.0), (param::SPEED, speed)];
    all.extend_from_slice(edits);
    sampler(sine(440.0), &all)
}

/// Seconds a note lasts on a two-second sample.
fn lasts(sampler: &mut Sampler, note: u8) -> f32 {
    sampler.note_on(note, 127);
    let mut frames = 0;
    while sampler.sounding() && frames < 1_000_000 {
        render(sampler, 480);
        frames += 480;
    }
    frames as f32 / RATE
}

#[test]
fn a_stretched_note_keeps_its_length_across_the_keys() {
    for note in [48, 60, 72] {
        let seconds = lasts(&mut stretched(1.0, &[]), note);
        assert!((seconds - 2.0).abs() < 0.02, "{note}: {seconds}");
    }
}

#[test]
fn the_speed_changes_the_length_and_not_the_pitch() {
    for (speed, expected) in [(0.5, 4.0), (2.0, 1.0)] {
        let seconds = lasts(&mut stretched(speed, &[]), 60);
        assert!((seconds - expected).abs() < 0.02, "{speed}: {seconds}");

        let mut sampler = stretched(speed, &[]);
        sampler.note_on(60, 127);
        let crossings = rising_crossings(&render(&mut sampler, 36_000));
        // 440 Hz over 0.75 s, give or take the grains' seams.
        assert!((300..=360).contains(&crossings), "{speed}: {crossings}");
    }
}

#[test]
fn an_octave_up_still_sounds_an_octave_up() {
    let mut sampler = stretched(1.0, &[]);
    sampler.note_on(72, 127);
    let crossings = rising_crossings(&render(&mut sampler, 36_000));
    assert!((600..=720).contains(&crossings), "{crossings}");
}

#[test]
fn at_its_own_speed_and_pitch_stretching_changes_nothing() {
    let mut plain = sampler(sine(440.0), &[]);
    let mut same = stretched(1.0, &[]);
    plain.note_on(60, 127);
    same.note_on(60, 127);
    let (a, b) = (render(&mut plain, 24_000), render(&mut same, 24_000));
    for (a, b) in a.iter().zip(&b) {
        assert!((a - b).abs() < 1e-5, "{a} and {b}");
    }
}

#[test]
fn a_stretched_loop_keeps_going_and_a_stretched_slice_keeps_to_itself() {
    let mut looping = stretched(4.0, &[(param::LOOP, 1.0), (param::LOOP_END, 0.01)]);
    looping.note_on(72, 127);
    render(&mut looping, 48_000);
    assert!(peak(&render(&mut looping, 4_800)) > 0.1);

    let mut slice = sliced(&[(param::STRETCH, 1.0), (param::SPEED, 0.5)]);
    slice.note_on(60, 127);
    let out = render(&mut slice, 48_000);
    assert!(
        (out[20_000] - 0.1 * DEFAULT_VOLUME).abs() < 1e-4,
        "half speed"
    );
    // Interpolation may touch the next slice's first frame, never more.
    assert!(
        peak(&out) < 0.16 * DEFAULT_VOLUME,
        "the next slice leaked in"
    );
}

#[test]
fn stretching_switched_under_a_held_note_carries_on() {
    let mut sampler = sampler(constant(), &[]);
    sampler.note_on(60, 127);
    for on in [1.0, 0.0, 1.0] {
        sampler.set_param(param::STRETCH, on);
        let out = render(&mut sampler, 4_800);
        assert!((out[4_799] - 0.4).abs() < 1e-4, "{on}: {}", out[4_799]);
    }
}

#[test]
fn a_frozen_note_holds_its_place_past_the_sample_and_ends_with_its_key() {
    for one_shot in [0.0, 1.0] {
        let mut sampler = sampler(
            quarters(),
            &[
                (param::FREEZE, 1.0),
                (param::POSITION, 0.6),
                (param::ONE_SHOT, one_shot),
                (param::RELEASE, 0.01),
            ],
        );
        sampler.note_on(60, 127);
        // Three times the sample's length, still in the third quarter.
        let out = render(&mut sampler, 144_000);
        assert!((out[143_999] - 0.3 * DEFAULT_VOLUME).abs() < 1e-4);
        sampler.note_off(60);
        render(&mut sampler, 4_800);
        assert!(!sampler.sounding(), "one-shot {one_shot}");
    }
}

#[test]
fn freezing_a_one_shot_already_let_go_lets_it_end() {
    let mut sampler = sampler(
        constant(),
        &[(param::ONE_SHOT, 1.0), (param::RELEASE, 0.01)],
    );
    sampler.note_on(60, 127);
    sampler.note_off(60);
    render(&mut sampler, 480);
    sampler.set_param(param::FREEZE, 1.0);
    render(&mut sampler, 4_800);
    assert!(!sampler.sounding());
}

#[test]
fn the_position_scrubs_a_held_frozen_note() {
    let mut sampler = sampler(quarters(), &[(param::FREEZE, 1.0)]);
    sampler.note_on(60, 127);
    for (position, level) in [(0.05, 0.1), (0.4, 0.2), (0.9, 0.4)] {
        sampler.set_param(param::POSITION, position);
        let out = render(&mut sampler, 9_600);
        assert!(
            (out[9_599] - level * DEFAULT_VOLUME).abs() < 1e-4,
            "{position}"
        );
    }
}

#[test]
fn motion_scatters_the_grains_the_same_way_each_time() {
    let play = |motion| {
        let mut sampler = sampler(
            sine(437.0),
            &[
                (param::FREEZE, 1.0),
                (param::POSITION, 0.5),
                (param::MOTION, motion),
            ],
        );
        sampler.note_on(60, 127);
        render(&mut sampler, 24_000)
    };
    assert_eq!(play(1.0), play(1.0), "a render must repeat");
    assert_ne!(play(1.0), play(0.0));
    assert!(peak(&play(1.0)) <= DEFAULT_VOLUME + 1e-4);
}

#[test]
fn a_denser_cloud_keeps_the_level_and_the_length() {
    for density in [2.0, 3.0, 5.0, 8.0] {
        let edits = [(param::STRETCH, 1.0), (param::DENSITY, density)];
        let mut steady = sampler(constant(), &edits);
        steady.note_on(60, 127);
        render(&mut steady, 4_800); // past the attack
        for sample in render(&mut steady, 24_000) {
            assert!((sample - 0.4).abs() < 1e-4, "{density}: {sample}");
        }
        let seconds = lasts(&mut sampler(sine(440.0), &edits), 72);
        assert!((seconds - 2.0).abs() < 0.02, "{density}: {seconds}");
    }
}

#[test]
fn density_and_grain_changed_under_a_held_note_do_not_jump_the_level() {
    let mut sampler = sampler(constant(), &[(param::STRETCH, 1.0)]);
    sampler.note_on(60, 127);
    render(&mut sampler, 4_800);
    for (density, grain) in [(8.0, 200.0), (3.0, 10.0), (2.0, 95.0), (7.0, 33.0)] {
        sampler.set_param(param::DENSITY, density);
        sampler.set_param(param::GRAIN, grain);
        for sample in render(&mut sampler, 2_000) {
            assert!((sample - 0.4).abs() < 1e-4, "{density} {grain}: {sample}");
        }
    }
}

#[test]
fn snapping_starts_the_note_on_a_crossing_and_leaves_the_control() {
    // Positive for 1000 frames, then negative: one crossing.
    let data: Vec<f32> = (0..48_000)
        .map(|i| if i < 1_000 { 0.5 } else { -0.5 })
        .collect();
    let at = 900.0 / 48_000.0;
    let first = |snap| {
        let edits = [(param::START, at), (param::SNAP, snap)];
        let mut sampler = sampler(audio(vec![data.clone()]), &edits);
        assert_eq!(sampler.get_param(param::START), at);
        sampler.note_on(60, 127);
        render(&mut sampler, 480)[50]
    };
    assert!(first(0.0) > 0.0);
    assert!(first(1.0) < 0.0);
}

#[test]
fn a_zone_moved_takes_its_new_keys_from_the_next_note() {
    let mut sampler = Sampler::new(RATE);
    let spec = SampleZoneSpec {
        root: 60,
        key_low: 0,
        key_high: 59,
        velocity_low: 1,
        velocity_high: 127,
    };
    drop(sampler.add_sample_zone(constant(), "a".into(), spec));
    sampler.note_on(72, 127);
    assert_eq!(peak(&render(&mut sampler, 480)), 0.0);
    sampler.set_sample_zone_spec(
        0,
        SampleZoneSpec {
            key_high: 127,
            ..spec
        },
    );
    sampler.note_on(72, 127);
    assert!(peak(&render(&mut sampler, 480)) > 0.1);
}

#[test]
fn the_read_heads_follow_the_sound_and_leave_with_it() {
    let mut plain = sampler(constant(), &[]);
    assert_eq!(plain.playheads().unwrap().get(), []);
    plain.note_on(60, 127);
    let mut at = |frames| {
        render(&mut plain, frames);
        plain.playheads().unwrap().get().to_vec()
    };
    let (early, late) = (at(4_800), at(4_800));
    assert_eq!(early.len(), 1);
    assert!(late[0].0 > early[0].0);

    let edits = [(param::STRETCH, 1.0), (param::DENSITY, 8.0)];
    let mut clouds = sampler(constant(), &edits);
    for pitch in 60..72 {
        clouds.note_on(pitch, 127);
    }
    render(&mut clouds, 4_800);
    let heads = clouds.playheads().unwrap();
    assert_eq!(heads.get().len(), MAX_PLAYHEADS);
    clouds.reset();
    assert_eq!(clouds.playheads().unwrap().get(), []);
}
