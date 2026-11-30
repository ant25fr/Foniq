//! What a native Maximizer is for the device chain, and the names of its
//! switches.

pub const SWITCH_NAMES: [&str; 2] = ["Off", "On"];

#[cfg(test)]
mod tests {
    #[test]
    fn the_character_is_named_like_the_limiter_s_styles() {
        let max =
            foniq_dsp::maximizer::MAXIMIZER_PARAMS[foniq_dsp::maximizer::param::CHARACTER].max;
        assert_eq!(crate::domains::limiter::STYLE_NAMES.len(), max as usize + 1);
    }
}
