//! Keeping a position inside a drawing that may be smaller than its margins.

/// `value` held between `low` and `high`. Where a small display makes the two
/// cross, `low` wins: `f32::clamp` would stop the app there.
pub(crate) fn within(value: f32, low: f32, high: f32) -> f32 {
    value.min(high).max(low)
}

#[cfg(test)]
mod tests {
    use super::within;

    #[test]
    fn a_display_too_small_for_its_margins_does_not_stop_the_app() {
        assert_eq!(within(50.0, 10.0, 90.0), 50.0);
        assert_eq!(within(5.0, 10.0, 90.0), 10.0);
        assert_eq!(within(95.0, 10.0, 90.0), 90.0);
        // An EQ graph 100 px wide keeps its readout 60 in and 80 from the end.
        assert_eq!(within(50.0, 60.0, 20.0), 60.0);
    }
}
