//! A synth with no voice sounding skips its samples, and plays on as though
//! it had worked them all out.

use super::*;

const RATE: f32 = 48_000.0;

/// Each synth with an LFO slow and deep enough to tell where it stands, and
/// the index of the control that sets its depth.
fn synths() -> Vec<(Box<dyn Instrument>, usize, usize)> {
    vec![
        (
            Box::new(synth::SubtractiveSynth::new(RATE)),
            synth_params::param::LFO_AMOUNT,
            synth_params::param::LFO_RATE,
        ),
        (
            Box::new(wavetable::WavetableSynth::new(RATE)),
            wavetable::param::LFO_AMOUNT,
            wavetable::param::LFO_RATE,
        ),
        (
            Box::new(fm::FmSynth::new(RATE)),
            fm_params::param::MOTION,
            fm_params::param::LFO_RATE,
        ),
    ]
}

fn played(instrument: &mut dyn Instrument) -> Vec<f32> {
    instrument.note_on(57, 100);
    let mut buffer = vec![0.0; 4_800];
    instrument.render(&mut buffer, 2);
    buffer
}

#[test]
fn a_rest_keeps_the_lfo_in_time_however_it_is_cut() {
    for ((mut whole, depth, rate), (mut cut, ..)) in synths().into_iter().zip(synths()) {
        for synth in [&mut whole, &mut cut] {
            synth.set_param(depth, 1.0);
            synth.set_param(rate, 1.3);
        }
        let mut silence = vec![0.0; 2 * 12_345];
        whole.render(&mut silence, 2);
        for block in silence.chunks_mut(2 * 61) {
            cut.render(block, 2);
        }
        assert!(silence.iter().all(|&sample| sample == 0.0));
        let (whole, cut) = (played(whole.as_mut()), played(cut.as_mut()));
        assert!(whole.iter().any(|&sample| sample.abs() > 0.01));
        for (a, b) in whole.iter().zip(&cut) {
            assert!((a - b).abs() < 1e-4, "{a} != {b}");
        }
    }
    for ((mut rested, depth, rate), (mut fresh, ..)) in synths().into_iter().zip(synths()) {
        for synth in [&mut rested, &mut fresh] {
            synth.set_param(depth, 1.0);
            synth.set_param(rate, 1.3);
        }
        rested.render(&mut vec![0.0; 2 * 12_345], 2);
        let (rested, fresh) = (played(rested.as_mut()), played(fresh.as_mut()));
        assert!(
            rested.iter().zip(&fresh).any(|(a, b)| (a - b).abs() > 0.01),
            "the LFO stood still during the rest"
        );
    }
}

#[test]
fn a_knob_turned_during_a_rest_applies_from_the_next_note() {
    for ((mut turned, depth, _), (mut set, ..)) in synths().into_iter().zip(synths()) {
        // A first frame starts the smoothing a knob then moves through.
        turned.render(&mut [0.0; 2], 2);
        turned.set_param(depth, 0.0);
        set.set_param(depth, 0.0);
        turned.render(&mut [0.0; 2], 2);
        set.render(&mut [0.0; 2], 2);
        turned.render(&mut [0.0; 2], 2);
        set.render(&mut [0.0; 2], 2);
        set.render(&mut [0.0; 2], 2);
        assert_eq!(played(turned.as_mut()), played(set.as_mut()));
    }
}
