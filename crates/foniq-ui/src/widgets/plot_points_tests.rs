//! Every plot's points: taken without moving, they keep what the knobs
//! set; a drag sends its values in one undo step.

use super::*;
use foniq_core::effect::ParamDescriptor;
use foniq_core::id::{EffectId, TrackId};
use iced::widget::canvas::Program;

const SIZE: Size = Size::new(320.0, 120.0);

fn edit() -> Edit {
    Some((TrackId::new(), EffectId::new()))
}

fn defaults(descriptors: &[ParamDescriptor]) -> Vec<f32> {
    descriptors.iter().map(|d| d.default).collect()
}

/// Takes each point where it is drawn and checks the values a drag there
/// gives are the plot's own, within `share` of each parameter's range.
fn holds_still<P: PlotPoints>(
    plot: &P,
    params: &[f32],
    descriptors: &[ParamDescriptor],
    share: f32,
) {
    let points = plot.points(SIZE);
    assert!(!points.is_empty(), "the plot offers a point");
    for (index, point) in points.into_iter().enumerate() {
        for (param, value) in plot.dragged(SIZE, index, point) {
            let range = &descriptors[param];
            let span = (range.max - range.min).abs().max(1e-6);
            assert!(
                (value - params[param]).abs() <= share * span,
                "point {index}, {}: {value} for {}",
                range.name,
                params[param]
            );
            assert!(value >= range.min - 1e-4 && value <= range.max + 1e-4);
        }
    }
}

#[test]
fn points_taken_without_moving_keep_their_values() {
    use crate::widgets::simple_fx_display::{Delayed, Shifting};
    let accent = iced::Color::WHITE;

    let p = defaults(foniq_dsp::phaser::PHASER_PARAMS);
    let plot = crate::widgets::phaser_display::ResponsePlot {
        edit: edit(),
        params: &p,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::phaser::PHASER_PARAMS, 0.02);

    let mut p = defaults(foniq_dsp::echo::ECHO_PARAMS);
    p[foniq_dsp::echo::param::TIME_MS] = 250.0;
    p[foniq_dsp::echo::param::SYNC] = 0.0;
    let plot = crate::widgets::echo_display::TapsPlot {
        edit: edit(),
        params: &p,
        bpm: 120.0,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::echo::ECHO_PARAMS, 0.02);

    let mut p = defaults(foniq_dsp::auto_pan::AUTO_PAN_PARAMS);
    p[foniq_dsp::auto_pan::param::DEPTH] = 0.6;
    let plot = crate::widgets::auto_pan_display::GainPlot {
        edit: edit(),
        params: &p,
        bpm: 120.0,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::auto_pan::AUTO_PAN_PARAMS, 0.03);

    let mut p = defaults(foniq_dsp::drive::DRIVE_PARAMS);
    p[foniq_dsp::drive::param::AMOUNT] = 0.5;
    let plot = crate::widgets::drive_display::TransferCurve {
        edit: edit(),
        params: &p,
        input_peak: 0.0,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::drive::DRIVE_PARAMS, 0.02);

    let mut p = defaults(foniq_dsp::duck::DUCK_PARAMS);
    p[foniq_dsp::duck::param::TRIGGER] = foniq_dsp::duck::trigger::SYNC as f32;
    let plot = crate::widgets::duck_display::DuckPlot {
        edit: edit(),
        params: &p,
        bpm: 120.0,
        accent,
        scope: None,
    };
    holds_still(&plot, &p, foniq_dsp::duck::DUCK_PARAMS, 0.02);

    let mut p = defaults(foniq_dsp::bitcrush::BITCRUSH_PARAMS);
    p[foniq_dsp::bitcrush::param::SR_REDUCE] = 8.0;
    let plot = crate::widgets::bitcrush_display::Scope {
        edit: edit(),
        params: &p,
        host_rate: 48_000,
        input_peak: 0.0,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::bitcrush::BITCRUSH_PARAMS, 0.04);

    for (kind, descriptors) in [
        (Delayed::Chorus, foniq_dsp::chorus::CHORUS_PARAMS),
        (Delayed::Flanger, foniq_dsp::flanger::FLANGER_PARAMS),
    ] {
        let p = defaults(descriptors);
        let plot = crate::widgets::simple_fx_display::DelaySweepPlot {
            edit: edit(),
            kind,
            params: &p,
            accent,
        };
        holds_still(&plot, &p, descriptors, 0.02);
    }

    let mut p = defaults(foniq_dsp::pitch_shifter::PITCH_SHIFTER_PARAMS);
    p[0] = 7.0;
    let plot = crate::widgets::simple_fx_display::PitchPlot {
        edit: edit(),
        params: &p,
        accent,
    };
    holds_still(
        &plot,
        &p,
        foniq_dsp::pitch_shifter::PITCH_SHIFTER_PARAMS,
        0.01,
    );

    for (kind, descriptors) in [
        (
            Shifting::Ring,
            foniq_dsp::ring_modulator::RING_MODULATOR_PARAMS,
        ),
        (
            Shifting::Frequency,
            foniq_dsp::frequency_shifter::FREQUENCY_SHIFTER_PARAMS,
        ),
    ] {
        let mut p = defaults(descriptors);
        p[0] = 400.0;
        p[1] = 0.6;
        let plot = crate::widgets::simple_fx_display::SidebandPlot {
            edit: edit(),
            kind,
            params: &p,
            accent,
        };
        holds_still(&plot, &p, descriptors, 0.02);
    }

    let mut p = defaults(foniq_dsp::tape::TAPE_PARAMS);
    p[foniq_dsp::tape::param::DRIVE_DB] = 6.0;
    let plot = crate::widgets::color_fx_display::TapeCurvePlot {
        edit: edit(),
        params: &p,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::tape::TAPE_PARAMS, 0.02);

    let mut p = defaults(foniq_dsp::exciter::EXCITER_PARAMS);
    p[foniq_dsp::exciter::param::AMOUNT] = 0.5;
    let plot = crate::widgets::color_fx_display::HarmonicsPlot {
        edit: edit(),
        params: &p,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::exciter::EXCITER_PARAMS, 0.03);

    let p = defaults(foniq_dsp::microshift::MICROSHIFT_PARAMS);
    let plot = crate::widgets::color_fx_display::VoicesPlot {
        edit: edit(),
        params: &p,
        accent,
    };
    holds_still(&plot, &p, foniq_dsp::microshift::MICROSHIFT_PARAMS, 0.02);
}

#[test]
fn the_vocoder_s_edges_and_formant_hold_still() {
    use foniq_dsp::vocoder::{param, VOCODER_PARAMS};
    let mut p = defaults(VOCODER_PARAMS);
    p[param::FORMANT] = 3.0;
    let plot = crate::widgets::picture_fx_device::VocoderBands {
        edit: edit(),
        bands: p[param::BANDS].round() as usize,
        low: p[param::LOW],
        high: p[param::HIGH],
        formant: p[param::FORMANT],
        scope: None,
        accent: iced::Color::WHITE,
    };
    holds_still(&plot, &p, VOCODER_PARAMS, 0.02);
}

#[test]
fn a_plot_without_a_device_offers_no_point() {
    let p = defaults(foniq_dsp::phaser::PHASER_PARAMS);
    let plot = crate::widgets::phaser_display::ResponsePlot {
        edit: None,
        params: &p,
        accent: iced::Color::WHITE,
    };
    let bounds = Rectangle::new(Point::ORIGIN, SIZE);
    let at = plot.points(SIZE)[0];
    let mut state = PointDrag::default();
    let (status, message) = update(
        &plot,
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(at),
    );
    assert_eq!(status, canvas::event::Status::Ignored);
    assert!(message.is_none());
}

#[test]
fn a_drag_sends_its_values_in_one_undo_step() {
    let p = defaults(foniq_dsp::phaser::PHASER_PARAMS);
    let plot = crate::widgets::phaser_display::ResponsePlot {
        edit: edit(),
        params: &p,
        accent: iced::Color::WHITE,
    };
    let bounds = Rectangle::new(Point::new(10.0, 20.0), SIZE);
    let at = plot.points(SIZE)[0];
    let on_screen = Point::new(at.x + bounds.x, at.y + bounds.y);
    let mut state = PointDrag::default();
    let press = update(
        &plot,
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(on_screen),
    );
    assert_eq!(press.0, canvas::event::Status::Captured);
    assert_eq!(
        plot.mouse_interaction(&state, bounds, mouse::Cursor::Available(on_screen)),
        mouse::Interaction::Grabbing
    );
    let mut gestures = Vec::new();
    for dx in [10.0, 30.0] {
        let moved = update(
            &plot,
            &mut state,
            canvas::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(on_screen.x + dx, on_screen.y - 10.0),
            }),
            bounds,
            mouse::Cursor::Available(Point::new(on_screen.x + dx, on_screen.y - 10.0)),
        );
        match moved.1 {
            Some(Message::UndoGesture { id, edit }) => {
                gestures.push(id);
                assert!(matches!(
                    *edit,
                    Message::Devices(crate::domains::devices::DevicesMsg::SetEffectParams(..))
                ));
            }
            other => panic!("expected a gesture, got {other:?}"),
        }
    }
    assert_eq!(gestures[0], gestures[1], "one undo step for the whole drag");
    let release = update(
        &plot,
        &mut state,
        canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(on_screen),
    );
    assert_eq!(release.0, canvas::event::Status::Captured);
    assert!(state.dragging().is_none());
}

#[test]
fn value_and_fraction_are_inverse_on_both_scales() {
    let range = &foniq_dsp::phaser::PHASER_PARAMS[foniq_dsp::phaser::param::CENTRE];
    for log in [false, true] {
        for value in [50.0, 300.0, 4000.0] {
            let back = value_at(range, fraction_of(range, value, log), log);
            assert!((back - value).abs() / value < 1e-3, "{value} -> {back}");
        }
    }
    assert_eq!(fraction_of(range, f32::NAN, false), 0.0);
}
