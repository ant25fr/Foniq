//! Theme tests.

use super::*;

const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1.0 }
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color { r, g, b, a }
}

#[test]
fn hex_roundtrip() {
    for c in [
        rgb(0.102, 0.102, 0.102),
        rgb(1.0, 0.549, 0.0),
        rgba(1.0, 1.0, 1.0, 0.8),
    ] {
        let s = hex::to_hex(&c);
        let back = hex::parse(&s).unwrap();
        let [r1, g1, b1, a1] = c.into_rgba8();
        let [r2, g2, b2, a2] = back.into_rgba8();
        assert_eq!((r1, g1, b1, a1), (r2, g2, b2, a2), "{s}");
    }
    assert!(hex::parse("#12345").is_none());
    assert!(hex::parse("nope").is_none());
}

#[test]
fn palette_serializes_as_vzt_json_and_loads_back() {
    let p = crate::themes::charcoal();
    let accent = hex::to_hex(&p.accent);
    let json = serde_json::to_string_pretty(&p).unwrap();
    assert!(json.contains(&format!("\"accent\": \"{accent}\"")));
    let back: ThemePalette = serde_json::from_str(&json).unwrap();
    assert_eq!(back.name, "Charcoal");
    assert_eq!(hex::to_hex(&back.accent), accent);
    assert_eq!(back.track_colors.len(), 8);
}

#[test]
fn a_theme_file_without_clip_style_loads_with_the_dark_style() {
    let mut json = serde_json::to_value(crate::themes::charcoal()).unwrap();
    json.as_object_mut().unwrap().remove("clip_style");

    let palette: ThemePalette = serde_json::from_value(json).unwrap();

    assert_eq!(palette.clip_style, ClipStyle::DARK);
}

#[test]
fn a_theme_file_without_lane_style_loads_with_the_dark_style() {
    let mut json = serde_json::to_value(crate::themes::charcoal()).unwrap();
    json.as_object_mut().unwrap().remove("lane_style");

    let palette: ThemePalette = serde_json::from_value(json).unwrap();

    assert_eq!(palette.lane_style, LaneStyle::DARK);
}

#[test]
fn a_theme_file_without_a_control_fill_fills_controls_with_its_raised_shade() {
    let mut json = serde_json::to_value(crate::themes::charcoal()).unwrap();
    json.as_object_mut().unwrap().remove("control");

    let palette: ThemePalette = serde_json::from_value(json).unwrap();

    assert_eq!(palette.control(), palette.bg_elevated);
}

#[test]
fn a_theme_file_keeps_its_control_fill() {
    let mut authored = crate::themes::charcoal();
    authored.control = Some(Color::from_rgb8(0x32, 0x34, 0x37));
    let json = serde_json::to_string(&authored).unwrap();

    let palette: ThemePalette = serde_json::from_str(&json).unwrap();

    assert_eq!(hex::to_hex(&palette.control()), "#323437");
}

fn default_track_colours() -> Vec<Color> {
    ["Charcoal", "Porcelain"]
        .into_iter()
        .flat_map(|name| crate::themes::builtin_by_name(name).unwrap().track_colors)
        .collect()
}

#[test]
fn vivid_shows_track_colours_as_the_theme_authored_them() {
    for color in default_track_colours() {
        assert_eq!(ColourStrength::Vivid.track(color), color);
    }
}

#[test]
fn medium_and_soft_desaturate_track_colours_keeping_their_lightness() {
    for color in default_track_colours() {
        let [soft, medium, vivid] = [
            ColourStrength::Soft,
            ColourStrength::Medium,
            ColourStrength::Vivid,
        ]
        .map(|strength| Hsl::of(strength.track(color)));

        assert!(
            soft.saturation < medium.saturation && medium.saturation < vivid.saturation,
            "{color:?}: soft {soft:?} medium {medium:?} vivid {vivid:?}"
        );
        for hsl in [soft, medium] {
            assert!(hsl.saturation > 0.0, "{color:?} keeps some colour");
            assert!((hsl.lightness - vivid.lightness).abs() < 0.01, "{color:?}");
        }
    }
}

#[test]
fn medium_shows_the_authored_clip_style_and_vivid_bodies_are_the_most_solid() {
    for authored in [ClipStyle::DARK, ClipStyle::LIGHT] {
        let [soft, medium, vivid] = [
            ColourStrength::Soft,
            ColourStrength::Medium,
            ColourStrength::Vivid,
        ]
        .map(|strength| strength.clip_style(authored));

        assert_eq!(medium, authored);
        assert!(soft.body_opacity < medium.body_opacity);
        assert!(medium.body_opacity < vivid.body_opacity);
        assert!(vivid.body_toward_lane < medium.body_toward_lane);
        assert!(medium.body_toward_lane < soft.body_toward_lane);
        assert_eq!((soft.ink, vivid.ink), (authored.ink, authored.ink));
    }
}

#[test]
fn oklch_converts_to_srgb_as_the_mockup_generator_does() {
    for (oklch, expected) in [
        (Oklch::new(0.215, 0.006, 260.0), "#181a1c"),
        (Oklch::new(0.74, 0.175, 55.0), "#fc871e"),
        (Oklch::new(0.60, 0.19, 29.0), "#da4336"),
        (Oklch::new(0.965, 0.004, 85.0), "#f5f3f0"),
    ] {
        assert_eq!(hex::to_hex(&oklch.color()), expected, "{oklch:?}");
    }
}

#[test]
fn oklch_reads_back_the_lightness_chroma_and_hue_it_was_built_from() {
    let authored = Oklch::new(0.72, 0.11, 165.0);
    let read = Oklch::of(authored.color());
    assert!((read.lightness - 0.72).abs() < 0.005, "{read:?}");
    assert!((read.chroma - 0.11).abs() < 0.005, "{read:?}");
    assert!((read.hue - 165.0).abs() < 1.0, "{read:?}");
}

#[test]
fn fitting_oklch_into_srgb_lowers_only_the_chroma() {
    let wanted = Oklch::new(0.78, 0.25, 246.0);

    let fitted = Oklch::of(wanted.fitted().color());

    assert!(fitted.chroma < wanted.chroma, "{fitted:?}");
    assert!(
        fitted.chroma > 0.08,
        "keeps as much colour as fits: {fitted:?}"
    );
    assert!(
        (fitted.lightness - wanted.lightness).abs() < 0.005,
        "{fitted:?}"
    );
    assert!((fitted.hue - wanted.hue).abs() < 2.0, "{fitted:?}");
    let inside = Oklch::new(0.6, 0.1, 30.0);
    assert_eq!(inside.fitted(), inside);
}

#[test]
fn missing_field_is_a_load_error_not_a_panic() {
    let result = serde_json::from_str::<ThemePalette>("{\"name\": \"Broken\"}");
    assert!(result.is_err());
}
