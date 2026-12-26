//! Prints the parameter numbers of every instrument and effect, for scripts.
use foniq_core::effect::EffectType;
use foniq_core::midi::InstrumentKind;

fn main() {
    for kind in InstrumentKind::all() {
        println!("# instrument {kind:?}");
        for (i, d) in foniq_instruments::descriptors_for(*kind).iter().enumerate() {
            println!(
                "{i}\t{}\t{}..{} def {} {}",
                d.name, d.min, d.max, d.default, d.unit
            );
        }
    }
    for effect in [
        EffectType::Eq,
        EffectType::Compressor,
        EffectType::MultibandDynamics,
        EffectType::Imager,
        EffectType::Maximizer,
        EffectType::Limiter,
        EffectType::Saturator,
        EffectType::Drive,
        EffectType::Filter,
        EffectType::Duck,
        EffectType::Reverb,
        EffectType::Exciter,
        EffectType::StereoWidener,
        EffectType::Echo,
        EffectType::TransientShaper,
    ] {
        println!("# effect {effect:?}");
        for (i, d) in foniq_dsp::factory::param_descriptors(effect)
            .iter()
            .enumerate()
        {
            println!(
                "{i}\t{}\t{}..{} def {} {}",
                d.name, d.min, d.max, d.default, d.unit
            );
        }
    }
}
