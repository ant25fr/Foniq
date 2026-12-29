use foniq_core::effect::EffectType;

use crate::auto_pan::AutoPanEffect;
use crate::bitcrush::BitcrushEffect;
use crate::chorus::ChorusEffect;
use crate::compressor::CompressorEffect;
use crate::delay::DelayEffect;
use crate::drive::DriveEffect;
use crate::duck::DuckEffect;
use crate::echo::EchoEffect;
use crate::effect::AudioEffect;
use crate::eq::EqEffect;
use crate::exciter::ExciterEffect;
use crate::filter::FilterEffect;
use crate::flanger::FlangerEffect;
use crate::frequency_shifter::FrequencyShifterEffect;
use crate::gain::GainEffect;
use crate::gate::GateEffect;
use crate::imager::ImagerEffect;
use crate::limiter::LimiterEffect;
use crate::maximizer::MaximizerEffect;
use crate::microshift::MicroshiftEffect;
use crate::multiband_dynamics::MultibandDynamicsEffect;
use crate::phaser::PhaserEffect;
use crate::pitch_shifter::PitchShifterEffect;
use crate::reverb::ReverbEffect;
use crate::ring_modulator::RingModulatorEffect;
use crate::saturator::SaturatorEffect;
use crate::spyglass::SpyglassEffect;
use crate::stereo_widener::StereoWidenerEffect;
use crate::tape::TapeEffect;

/// Create an effect instance from its type.
pub fn create_effect(effect_type: EffectType, sample_rate: f32) -> Box<dyn AudioEffect> {
    match effect_type {
        EffectType::Gain => Box::new(GainEffect::new()),
        EffectType::Filter => Box::new(FilterEffect::new(sample_rate)),
        EffectType::Delay => Box::new(DelayEffect::new(sample_rate)),
        EffectType::Reverb => Box::new(ReverbEffect::new(sample_rate)),
        EffectType::Drive => Box::new(DriveEffect::new(sample_rate)),
        EffectType::Bitcrush => Box::new(BitcrushEffect::with_sample_rate(sample_rate)),
        EffectType::Compressor => Box::new(CompressorEffect::new(sample_rate)),
        EffectType::AutoPan => Box::new(AutoPanEffect::new(sample_rate)),
        EffectType::Gate => Box::new(GateEffect::new(sample_rate)),
        EffectType::Phaser => Box::new(PhaserEffect::new(sample_rate)),
        EffectType::Eq => Box::new(EqEffect::new(sample_rate)),
        EffectType::ParametricEq => {
            Box::new(crate::parametric_eq::ParametricEqEffect::new(sample_rate))
        }
        EffectType::Echo => Box::new(EchoEffect::new(sample_rate)),
        EffectType::Limiter => Box::new(LimiterEffect::new(sample_rate)),
        EffectType::Maximizer => Box::new(MaximizerEffect::new(sample_rate)),
        EffectType::Spyglass => Box::new(SpyglassEffect::new(sample_rate)),
        EffectType::Saturator => Box::new(SaturatorEffect::new(sample_rate)),
        EffectType::MultibandDynamics => Box::new(MultibandDynamicsEffect::new(sample_rate)),
        EffectType::Chorus => Box::new(ChorusEffect::new(sample_rate)),
        EffectType::Flanger => Box::new(FlangerEffect::new(sample_rate)),
        EffectType::StereoWidener => Box::new(StereoWidenerEffect::new(sample_rate)),
        EffectType::Imager => Box::new(ImagerEffect::new(sample_rate)),
        EffectType::KeyFinder => Box::new(crate::key_finder::KeyFinderEffect::new(sample_rate)),
        EffectType::KeyMatch => Box::new(crate::key_match::KeyMatchEffect::new(sample_rate)),
        EffectType::Distortion => Box::new(crate::distortion::DistortionEffect::new(sample_rate)),
        EffectType::PitchShifter => Box::new(PitchShifterEffect::new(sample_rate)),
        EffectType::RingModulator => Box::new(RingModulatorEffect::new(sample_rate)),
        EffectType::FrequencyShifter => Box::new(FrequencyShifterEffect::new(sample_rate)),
        EffectType::Tape => Box::new(TapeEffect::new(sample_rate)),
        EffectType::Exciter => Box::new(ExciterEffect::new(sample_rate)),
        EffectType::Microshift => Box::new(MicroshiftEffect::new(sample_rate)),
        EffectType::Duck => Box::new(DuckEffect::new(sample_rate)),
        EffectType::Vocoder => Box::new(crate::vocoder::VocoderEffect::new(sample_rate)),
        EffectType::Cabinet => Box::new(crate::cabinet::CabinetEffect::new(sample_rate)),
        EffectType::Tremolo => Box::new(crate::tremolo::TremoloEffect::new(sample_rate)),
        EffectType::DeEsser => Box::new(crate::de_esser::DeEsserEffect::new(sample_rate)),
        EffectType::TransientShaper => Box::new(
            crate::transient_shaper::TransientShaperEffect::new(sample_rate),
        ),
        EffectType::Convolution => {
            Box::new(crate::convolution::ConvolutionEffect::new(sample_rate))
        }
        EffectType::Vinyl => Box::new(crate::vinyl::VinylEffect::new(sample_rate)),
        EffectType::Grid => Box::new(crate::grid::GridEffect::new(
            &foniq_core::grid::GridPatch::effect(),
            sample_rate,
            &[],
        )),
        EffectType::Rack => Box::new(crate::rack::RackEffect::new(
            &Default::default(),
            sample_rate,
            &[],
        )),
    }
}

/// A built-in effect's parameter descriptors, without building one: each
/// type is made once, the first time any is asked for. Views read them every
/// frame, and some effects (the Convolution Reverb) cost to make.
pub fn param_descriptors(
    effect_type: EffectType,
) -> &'static [foniq_core::effect::ParamDescriptor] {
    use foniq_core::effect::ParamDescriptor;
    static TABLES: std::sync::OnceLock<Vec<(EffectType, &'static [ParamDescriptor])>> =
        std::sync::OnceLock::new();
    TABLES
        .get_or_init(|| {
            EffectType::all()
                .iter()
                .map(|&kind| (kind, create_effect(kind, 48_000.0).param_descriptors()))
                .collect()
        })
        .iter()
        .find(|(kind, _)| *kind == effect_type)
        .map_or(&[], |(_, descriptors)| descriptors)
}

/// The effect a saved built-in slot describes, with a rack's chains.
pub fn create_effect_from_info(
    info: &foniq_core::effect::EffectInfo,
    sample_rate: f32,
) -> Box<dyn AudioEffect> {
    match (&info.rack, &info.grid) {
        (Some(rack), _) if info.effect_type == EffectType::Rack => Box::new(
            crate::rack::RackEffect::new(rack, sample_rate, &info.params),
        ),
        (_, Some(patch)) if info.effect_type == EffectType::Grid => Box::new(
            crate::grid::GridEffect::new(patch, sample_rate, &info.params),
        ),
        _ => create_effect_with_params(info.effect_type, sample_rate, &info.params),
    }
}

/// Create an effect and restore saved parameters.
pub fn create_effect_with_params(
    effect_type: EffectType,
    sample_rate: f32,
    params: &[f32],
) -> Box<dyn AudioEffect> {
    let mut fx = create_effect(effect_type, sample_rate);
    for (i, &val) in params.iter().enumerate() {
        fx.set_param(i, val);
    }
    // A device whose settings need a stage of its own (the Parametric EQ's
    // Spectral bands) gets it here, on this thread, so it starts consistent
    // and reports its latency from the first block, and so an export can use
    // it.
    if fx.reconfiguration_requested() {
        let _ = fx.reconfigure_on_main_thread();
    }
    fx.settle();
    fx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_creates_all_types() {
        for &t in EffectType::all() {
            let fx = create_effect(t, 44100.0);
            assert_eq!(fx.effect_type(), t);
        }
    }

    #[test]
    fn cached_descriptors_are_the_effects_own() {
        for &t in EffectType::all() {
            let fx = create_effect(t, 44_100.0);
            assert!(
                std::ptr::eq(param_descriptors(t), fx.param_descriptors()),
                "{t:?}"
            );
        }
    }

    #[test]
    fn factory_with_params() {
        let fx = create_effect_with_params(EffectType::Gain, 44100.0, &[0.75]);
        assert!((fx.get_param(0) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn a_saved_spectral_band_comes_back_with_its_stage_and_latency() {
        use crate::parametric_eq::{band_param, field, spectral_param};
        let mut saved = vec![0.0; crate::parametric_eq::COUNT];
        saved[band_param(0, field::ENABLED)] = 1.0;
        saved[band_param(0, field::FREQUENCY)] = 1_000.0;
        saved[spectral_param(0)] = 1.0;
        let fx = create_effect_with_params(EffectType::ParametricEq, 48_000.0, &saved);
        assert!(!fx.reconfiguration_requested());
        assert_eq!(fx.latency_samples(), crate::parametric_eq_spectral::LATENCY);
    }

    #[test]
    fn factory_with_empty_params() {
        let fx = create_effect_with_params(EffectType::Delay, 44100.0, &[]);
        // Should use defaults
        assert!((fx.get_param(0) - 500.0).abs() < 1e-3);
    }

    #[test]
    fn factory_all_effects_process_without_panic() {
        for &t in EffectType::all() {
            let mut fx = create_effect(t, 44100.0);
            let mut buf = vec![0.5, -0.3, 0.8, -0.1];
            fx.process(&mut buf, 2);
            // Just verify no panic
        }
    }

    #[test]
    fn factory_all_effects_reset_without_panic() {
        for &t in EffectType::all() {
            let mut fx = create_effect(t, 44100.0);
            fx.reset();
        }
    }
}
