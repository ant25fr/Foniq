//! Tests of time signature maps.

use super::*;

fn signature(numerator: u8, denominator: u8) -> TimeSignature {
    TimeSignature::new(numerator, denominator).unwrap()
}

#[test]
fn only_musical_signatures_exist() {
    assert!(TimeSignature::new(0, 4).is_none());
    assert!(TimeSignature::new(33, 4).is_none());
    assert!(TimeSignature::new(4, 3).is_none());
    assert_eq!(TimeSignature::parse(" 7 / 8 "), Some(signature(7, 8)));
    assert_eq!(TimeSignature::parse("7"), None);
    assert_eq!(signature(7, 8).bar_length(), 3.5);
}

#[test]
fn bars_follow_the_signature_in_effect() {
    let mut map = MeterMap::default();
    assert!(map.set_change(2, signature(3, 4)));
    assert!(map.set_change(4, signature(7, 8)));
    assert_eq!(map.bar_start(2), 8.0);
    assert_eq!(map.bar_start(4), 14.0);
    assert_eq!(map.bar_start(6), 21.0);
    let position = map.position_at(17.5);
    assert_eq!((position.bar, position.start_beat), (5, 17.5));
    assert_eq!(map.position_at(13.999).bar, 3);
    assert!(map.is_bar_line(11.0));
    assert!(!map.is_bar_line(12.0));
}

#[test]
fn a_position_counts_the_signature_beats() {
    let mut map = MeterMap::default();
    assert_eq!(map.position_label(5.75), "2.2.4");
    map.set_change(0, signature(6, 8));
    // Three beats of an eighth, plus one sixteenth.
    assert_eq!(map.position_label(1.75), "1.4.2");
    assert_eq!(map.position_label(3.0), "2.1.1");
}

#[test]
fn changes_stay_sorted_unique_and_meaningful() {
    let mut map = MeterMap::default();
    assert!(!map.set_change(8, TimeSignature::default()));
    assert!(map.set_change(8, signature(3, 4)));
    assert!(map.set_change(4, signature(5, 4)));
    assert!(!map.set_change(4, signature(5, 4)));
    let bars: Vec<u32> = map.changes().iter().map(|change| change.bar).collect();
    assert_eq!(bars, vec![0, 4, 8]);
    assert!(!map.remove_change(0));
    assert!(map.remove_change(4));
    assert_eq!(map.signature_at_bar(7), TimeSignature::default());
    assert_eq!(map.signature_at_bar(8), signature(3, 4));
}

#[test]
fn a_full_map_refuses_a_new_bar() {
    let mut map = MeterMap::default();
    for bar in 1..MAX_METER_CHANGES as u32 {
        let numerator = if bar % 2 == 0 { 4 } else { 3 };
        assert!(map.set_change(bar, signature(numerator, 4)));
    }
    assert!(!map.set_change(100, signature(5, 4)));
    assert_eq!(map.changes().len(), MAX_METER_CHANGES);
}

#[test]
fn a_map_round_trips_and_rejects_bad_signatures() {
    let mut map = MeterMap::default();
    map.set_change(0, signature(3, 4));
    map.set_change(2, signature(12, 8));
    let json = serde_json::to_string(&map).unwrap();
    assert_eq!(serde_json::from_str::<MeterMap>(&json).unwrap(), map);
    assert!(serde_json::from_str::<MeterMap>(r#"[{"bar":0,"signature":[4,5]}]"#).is_err());
}

#[test]
fn counted_from_a_bar_keeps_the_later_changes_at_their_distance() {
    let three = signature(3, 4);
    let mut map = MeterMap::default();
    map.set_change(4, three);
    let local = map.counted_from(map.bar_start(2));
    assert_eq!(local.signature_at_bar(1), TimeSignature::FOUR_FOUR);
    assert_eq!(local.signature_at_bar(2), three);
    assert_eq!(map.counted_from(map.bar_start(5)), MeterMap::uniform(three));
}

#[test]
fn a_change_that_repeats_the_signature_in_effect_is_not_kept() {
    let four = TimeSignature::FOUR_FOUR;
    let three = TimeSignature::new(3, 4).unwrap();
    let mut map = MeterMap::default();
    assert!(map.set_change(4, three));
    assert!(map.set_change(8, four));
    // Bar 4 back to 4/4 leaves nothing to change at bar 8 or at bar 4.
    assert!(map.set_change(4, four));
    assert!(map.is_default());
    assert_eq!(map.changes().len(), 1);
    // Taking out the 3/4 between two 4/4 leaves one 4/4.
    assert!(map.set_change(2, three));
    assert!(map.set_change(6, four));
    assert!(map.remove_change(2));
    assert!(map.is_default());
    // A change at bar 0 that now matches the next one absorbs it.
    assert!(map.set_change(3, three));
    assert!(map.set_change(0, three));
    assert_eq!(map.changes().len(), 1);
    assert_eq!(map.signature_at_bar(10), three);
}

