//! Per-device view cache of the shared core routing choices.
pub use foniq_core::routing::InputSourceChoice;
use foniq_core::{
    id::EffectId,
    routing::{ExternalInputId, RoutingChannel},
};
use std::collections::HashMap;
pub type SidechainChoiceCache = HashMap<(EffectId, ExternalInputId), Vec<InputSourceChoice>>;

pub fn input_source_choices(channels: &[RoutingChannel]) -> SidechainChoiceCache {
    channels
        .iter()
        .flat_map(|receiver| {
            receiver.effects.iter().flat_map(move |effect| {
                effect
                    .inputs
                    .iter()
                    .filter(|input| input.supported())
                    .map(move |input| {
                        (
                            (effect.id, input.id),
                            foniq_core::routing::input_source_choices(
                                channels,
                                receiver.id,
                                effect.id,
                                input.id,
                            ),
                        )
                    })
            })
        })
        .collect()
}
