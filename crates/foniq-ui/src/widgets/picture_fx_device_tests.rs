//! Picture FX device tests.

use super::*;

#[test]
fn every_card_lays_out_its_device_s_parameters_once() {
    for (picture, count) in [
        (Picture::Vocoder, foniq_dsp::vocoder::param::COUNT),
        (Picture::Cabinet, foniq_dsp::cabinet::param::COUNT),
        (Picture::Vinyl, foniq_dsp::vinyl::param::COUNT),
        (Picture::Convolution, foniq_dsp::convolution::param::COUNT),
    ] {
        let mut indices: Vec<usize> = picture
            .rows()
            .iter()
            .flat_map(|row| row.iter().copied())
            .collect();
        indices.sort_unstable();
        assert_eq!(indices, (0..count).collect::<Vec<_>>(), "{picture:?}");
    }
}

#[test]
fn the_vocoder_bands_fill_as_far_as_the_device_measures_them() {
    use foniq_core::effect::{ScopeMeter, SCOPE_SLICES};
    let mut peaks = [0u8; SCOPE_SLICES];
    peaks[0] = 255;
    peaks[1] = 51;
    let scope = ScopeMeter { peaks, head: 16 };
    let fullness = band_fullness(Some(&scope), 16).expect("a reading");
    assert_eq!(fullness[0], 1.0);
    assert!((fullness[1] - 0.2).abs() < 1e-6);
    assert_eq!(fullness[2], 0.0);
    // No reading, or one made with another number of bands: none used.
    assert!(band_fullness(None, 16).is_none());
    assert!(band_fullness(Some(&scope), 12).is_none());
    // Out-of-range band counts read as the device clamps them.
    let wide = ScopeMeter { peaks, head: 32 };
    assert!(band_fullness(Some(&wide), 99).is_some());
    let narrow = ScopeMeter { peaks, head: 4 };
    assert!(band_fullness(Some(&narrow), 1).is_some());
}

#[test]
fn carrier_and_cabinet_model_are_picked_by_name_in_their_order() {
    use foniq_dsp::vocoder::carrier;
    assert_eq!(CARRIERS[carrier::NOISE], "Noise");
    assert_eq!(CARRIERS[carrier::SAW], "Saw");
    assert_eq!(CARRIERS[carrier::SIDECHAIN], "Sidechain");
    let carrier_range = &foniq_dsp::vocoder::VOCODER_PARAMS[foniq_dsp::vocoder::param::CARRIER];
    assert_eq!(carrier_range.max as usize + 1, CARRIERS.len());
    let model_range = &foniq_dsp::cabinet::CABINET_PARAMS[foniq_dsp::cabinet::param::MODEL];
    assert_eq!(
        model_range.max as usize + 1,
        foniq_dsp::cabinet::MODELS.len()
    );
    assert!(Picture::Vinyl
        .rows()
        .iter()
        .flat_map(|row| row.iter())
        .all(|&index| Picture::Vinyl.choices(index).is_none()));
    // The list's two columns widen the Vocoder's first row.
    assert_eq!(Picture::Vocoder.columns(Picture::Vocoder.rows()[0]), 6);
}

#[test]
fn dragging_the_microphone_sets_its_position_and_distance() {
    use crate::widgets::plot_points::PlotPoints;
    let size = Size::new(300.0, 120.0);
    for model in 0..foniq_dsp::cabinet::MODELS.len() {
        let cabinet = Cabinet {
            edit: Some((TrackId::new(), foniq_core::id::EffectId::new())),
            model,
            mic: 0.4,
            distance: 0.7,
            accent: Color::WHITE,
        };
        let at = cabinet.points(size)[0];
        let set = cabinet.dragged(size, 0, at);
        assert!((set[0].1 - 0.4).abs() < 1e-3, "{model}: {set:?}");
        assert!((set[1].1 - 0.7).abs() < 1e-3, "{model}: {set:?}");
    }
}

#[test]
fn the_frequency_scale_runs_left_to_right() {
    assert!(frequency_x(40.0, 100.0).abs() < 1e-3);
    assert!((frequency_x(18_000.0, 100.0) - 100.0).abs() < 1e-3);
    assert!(frequency_x(1_000.0, 100.0) > frequency_x(100.0, 100.0));
}
