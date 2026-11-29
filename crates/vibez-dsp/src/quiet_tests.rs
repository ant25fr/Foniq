//! A device that rested through a silence answers the next sound as one that
//! worked all the way through it.

use vibez_core::routing::{ExternalInputBlock, ExternalInputId};

use super::Quiet;
use crate::compressor::CompressorEffect;
use crate::effect::AudioEffect;
use crate::limiter::LimiterEffect;
use crate::maximizer::MaximizerEffect;
use crate::saturator::SaturatorEffect;
use crate::spyglass::SpyglassEffect;

const RATE: f32 = 48_000.0;

thread_local! {
    /// Set by a test for the device it compares a rested one with.
    pub(super) static KEPT_AWAKE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Interleaved stereo of a loud sine.
fn sound(frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|frame| {
            let sample = 0.9 * (frame as f32 * 0.03).sin();
            [sample, sample * 0.5]
        })
        .collect()
}

/// Plays sound, `seconds` of silence, then sound again, and returns the last.
fn after_a_gap(effect: &mut dyn AudioEffect, seconds: f32, kept_awake: bool) -> Vec<f32> {
    KEPT_AWAKE.set(kept_awake);
    effect.process(&mut sound(4_800), 2);
    for _ in 0..(seconds * RATE / 480.0) as usize {
        let mut gap = [0.0; 960];
        effect.process(&mut gap, 2);
    }
    let mut again = sound(4_800);
    effect.process(&mut again, 2);
    KEPT_AWAKE.set(false);
    again
}

fn same_after_resting(mut build: impl FnMut() -> Box<dyn AudioEffect>) {
    let rested = after_a_gap(build().as_mut(), 30.0, false);
    let worked = after_a_gap(build().as_mut(), 30.0, true);
    assert!(rested.iter().any(|sample| sample.abs() > 0.01));
    for (index, (a, b)) in rested.iter().zip(&worked).enumerate() {
        assert!((a - b).abs() < 1e-4, "sample {index}: {a} != {b}");
    }
}

#[test]
fn resting_changes_nothing_that_is_heard() {
    same_after_resting(|| {
        let mut effect = SaturatorEffect::new(RATE);
        // A bias leaves an offset to die away before the device may rest.
        effect.set_param(crate::saturator::param::BIAS, 0.8);
        effect.set_param(crate::saturator::param::DRIVE_DB, 18.0);
        Box::new(effect)
    });
    same_after_resting(|| Box::new(LimiterEffect::new(RATE)));
    same_after_resting(|| {
        let mut effect = MaximizerEffect::new(RATE);
        effect.set_param(crate::maximizer::param::THRESHOLD_DB, -18.0);
        effect.set_param(crate::maximizer::param::DENSITY, 1.0);
        Box::new(effect)
    });
    same_after_resting(|| {
        let mut effect = CompressorEffect::new(RATE);
        effect.set_param(crate::compressor::param::THRESHOLD, -30.0);
        effect.set_param(crate::compressor::param::RELEASE, 500.0);
        Box::new(effect)
    });
    same_after_resting(|| Box::new(SpyglassEffect::new(RATE)));
}

#[test]
fn a_rested_analyser_reads_what_a_working_one_reads() {
    let mut rested = SpyglassEffect::new(RATE);
    let mut worked = SpyglassEffect::new(RATE);
    // Fast enough for the bands to reach their floor within the gap.
    for effect in [&mut rested, &mut worked] {
        effect.set_param(crate::spyglass::param::SPEED, 1.0);
    }
    after_a_gap(&mut rested, 20.0, false);
    after_a_gap(&mut worked, 20.0, true);
    let (a, b) = (rested.reading(), worked.reading());
    assert!(
        (a.integrated_lufs - b.integrated_lufs).abs() < 0.01,
        "{a:?} {b:?}"
    );
    assert!((a.momentary_lufs - b.momentary_lufs).abs() < 0.01);
    assert_eq!(a.peak_db, b.peak_db);
}

#[test]
fn a_rested_device_leaves_a_faint_signal_as_it_is() {
    let mut effect = MaximizerEffect::new(RATE);
    effect.set_param(crate::maximizer::param::THRESHOLD_DB, -18.0);
    let mut silence = vec![0.0; 96_000];
    for _ in 0..20 {
        effect.process(&mut silence, 2);
    }
    // Working, it would delay these samples and raise them.
    let mut faint = [1e-12; 64];
    effect.process(&mut faint, 2);
    assert_eq!(faint, [1e-12; 64]);
}

#[test]
fn quiet_lasts_only_while_nothing_goes_in_or_out() {
    let mut quiet = Quiet::default();
    quiet.note(true, &[0.0; 200], 2);
    assert!(quiet.rests(true, 1.0, 100.0));
    assert!(!quiet.rests(false, 1.0, 100.0), "sound wakes it");
    quiet.note(true, &[0.0, 0.5], 2);
    assert!(!quiet.rests(true, 0.001, 100.0), "a tail still plays");
    quiet.note(true, &[0.0; 200], 2);
    quiet.wake();
    assert!(!quiet.rests(true, 1.0, 100.0));
    assert!(Quiet::silence(&[0.0, -0.0]));
    assert!(Quiet::silence(&[1e-12, -1e-20]));
    assert!(!Quiet::silence(&[0.0, 2e-9]));
    assert!(!Quiet::silence(&[0.0, f32::NAN]));
}

#[test]
fn a_playing_sidechain_keeps_the_compressor_awake() {
    let mut effect = CompressorEffect::new(RATE);
    effect.set_param(crate::compressor::param::THRESHOLD, -30.0);
    let mut silence = vec![0.0; 96_000];
    for _ in 0..20 {
        effect.process(&mut silence, 2);
    }
    effect.take_dynamics_meter();
    let detector = sound(4_800);
    let input = ExternalInputBlock {
        id: ExternalInputId(0),
        channels: 2,
        samples: &detector,
        connected: true,
    };
    effect.process_with_inputs(&mut silence[..9_600], 2, &[input]);
    let meter = effect.take_dynamics_meter().unwrap();
    assert!(meter.peak_reduction_db[0] > 3.0, "{meter:?}");
}

#[test]
fn a_tail_or_an_oscillator_is_where_it_would_have_been_after_a_rest() {
    use crate::auto_pan::AutoPanEffect;
    use crate::chorus::ChorusEffect;
    use crate::delay::DelayEffect;
    use crate::echo::EchoEffect;
    use crate::flanger::FlangerEffect;
    use crate::phaser::PhaserEffect;
    use crate::reverb::ReverbEffect;

    // The oscillators must have kept time: their sound depends on it.
    same_after_resting(|| Box::new(PhaserEffect::new(RATE)));
    same_after_resting(|| Box::new(ChorusEffect::new(RATE)));
    same_after_resting(|| Box::new(FlangerEffect::new(RATE)));
    same_after_resting(|| Box::new(AutoPanEffect::new(RATE)));
    // The tails have died away well within the gap.
    same_after_resting(|| Box::new(ReverbEffect::new(RATE)));
    same_after_resting(|| Box::new(DelayEffect::new(RATE)));
    same_after_resting(|| {
        let mut effect = EchoEffect::new(RATE);
        // No wear: no hiss, and a tape that runs true.
        effect.set_param(crate::echo::param::WEAR, 0.0);
        effect.set_param(crate::echo::param::WOW, 0.0);
        effect.set_param(crate::echo::param::FLUTTER, 0.0);
        Box::new(effect)
    });
}

#[test]
fn a_tail_hidden_by_the_mix_is_not_cut_short() {
    use crate::delay::{param, DelayEffect};

    // The echoes go on unheard through a long silence, then the mix is
    // raised: they are as faded as the time says, not frozen as they were.
    let unheard = |kept_awake| {
        KEPT_AWAKE.set(kept_awake);
        let mut effect = DelayEffect::new(RATE);
        effect.set_param(param::MIX, 0.0);
        effect.set_param(param::FEEDBACK, 0.95);
        effect.process(&mut sound(4_800), 2);
        for _ in 0..30 * 100 {
            effect.process(&mut [0.0; 960], 2);
        }
        effect.set_param(param::MIX, 1.0);
        let mut tail = vec![0.0; 96_000];
        effect.process(&mut tail, 2);
        KEPT_AWAKE.set(false);
        tail
    };
    let rested = unheard(false);
    assert!(
        rested.iter().any(|sample| sample.abs() > 1e-4),
        "still ringing"
    );
    assert_eq!(rested, unheard(true));
}

#[test]
fn the_other_effects_rest_without_changing_what_is_heard() {
    use crate::drive::DriveEffect;
    use crate::exciter::ExciterEffect;
    use crate::frequency_shifter::FrequencyShifterEffect;
    use crate::gain::GainEffect;
    use crate::gate::GateEffect;
    use crate::multiband_dynamics::MultibandDynamicsEffect;
    use crate::ring_modulator::RingModulatorEffect;
    use crate::stereo_widener::StereoWidenerEffect;
    use crate::tape::TapeEffect;

    same_after_resting(|| Box::new(DriveEffect::new(RATE)));
    same_after_resting(|| Box::new(ExciterEffect::new(RATE)));
    same_after_resting(|| Box::new(FrequencyShifterEffect::new(RATE)));
    same_after_resting(|| Box::new(GainEffect::new()));
    same_after_resting(|| Box::new(GateEffect::new(RATE)));
    same_after_resting(|| Box::new(MultibandDynamicsEffect::new(RATE)));
    same_after_resting(|| Box::new(RingModulatorEffect::new(RATE)));
    same_after_resting(|| Box::new(StereoWidenerEffect::new(RATE)));
    same_after_resting(|| Box::new(TapeEffect::new(RATE)));
}
