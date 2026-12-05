//! The control bar's right side: grid snap, the output meter, audio health
//! and CPU load.

use iced::widget::{canvas, column, container, pick_list, row, text};
use iced::{Alignment, Color, Element, Length, Size};

use crate::domains::view::{GridTarget, ViewMsg};

use crate::icons;
use crate::message::Message;
use crate::state::{AudioStreamHealth, GridCommand};
use crate::theme as th;
use crate::typography;
use crate::widgets::hint::with_hint;
use crate::widgets::vu_meter::HorizontalVuMeterWidget;

use super::views_control_bar_style as style;
use super::*;

const SNAP_BUTTON_WIDTH: f32 = 30.0;
const SNAP_BUTTON_HEIGHT: f32 = 26.0;
const GRID_MENU_WIDTH: f32 = 92.0;
const OUTPUT_METER_WIDTH: f32 = 56.0;
const OUTPUT_METER_HEIGHT: f32 = 9.0;
const AUDIO_CPU_INDICATOR_WIDTH: f32 = 54.0;
const AUDIO_CPU_VALUE_WIDTH: f32 = 28.0;
/// Names the audio health column, for tests to find it in the laid-out view.
pub(super) const AUDIO_HEALTH_ID: &str = "audio-health";

fn audio_stream_indicator(health: &AudioStreamHealth) -> Element<'_, Message> {
    let (color, description) = match health {
        AudioStreamHealth::Running => (th::success(), health.description().to_string()),
        AudioStreamHealth::Rebuilding => (th::meter_yellow(), health.description().to_string()),
        AudioStreamHealth::Error(cause) => (th::danger(), format!("Audio stream error: {cause}")),
    };
    let control = row![
        icons::icon(icons::CIRCLE_DOT).size(8).color(color),
        text("Audio")
            .font(typography::PERFORM_DISPLAY)
            .size(10)
            .color(th::text_dim()),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    with_hint(control, description)
}

fn audio_cpu_value(displayed: u32, color: Color) -> Element<'static, Message> {
    container(
        text(format!("{displayed}%"))
            .wrapping(text::Wrapping::None)
            .font(typography::PERFORM_TECH)
            .size(10)
            .color(color),
    )
    .width(Length::Fixed(AUDIO_CPU_VALUE_WIDTH))
    .align_x(iced::alignment::Horizontal::Right)
    .into()
}

/// The load indicator, red for a moment after a dropout, whose count its
/// hint gives.
fn audio_cpu_indicator(
    load_percent: f32,
    dropouts: u32,
    dropped_out: bool,
) -> Element<'static, Message> {
    let color = if dropped_out || load_percent >= 85.0 {
        th::danger()
    } else if load_percent >= 60.0 {
        th::meter_yellow()
    } else {
        th::success()
    };
    let displayed = load_percent.round().clamp(0.0, 999.0) as u32;
    let control = container(
        row![
            text("CPU")
                .font(typography::PERFORM_DISPLAY)
                .size(10)
                .color(th::text_dim()),
            audio_cpu_value(displayed, color),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .width(Length::Fixed(AUDIO_CPU_INDICATOR_WIDTH))
    .align_x(iced::alignment::Horizontal::Right);
    let mut hint = String::from(
        "Audio processing time used per buffer. Red means the audio deadline is at risk.",
    );
    if dropouts > 0 {
        hint.push_str(&format!(" Dropouts so far: {dropouts}."));
    }
    with_hint(control, hint)
}

/// What the output meter says under the pointer: the peak it holds.
fn output_hint(held: Option<f32>) -> String {
    match held {
        Some(peak) => format!(
            "Output peak: {:+.1} dBFS",
            foniq_core::level::amplitude_to_db(peak)
        ),
        None => "Output level".into(),
    }
}

fn snap_button<'a>(
    content: impl Into<Element<'a, Message>>,
    on: bool,
    command: GridCommand,
) -> Element<'a, Message> {
    style::segment_button(
        content,
        Size::new(SNAP_BUTTON_WIDTH, SNAP_BUTTON_HEIGHT),
        on.then(th::accent),
        Message::View(ViewMsg::Grid(GridTarget::Arrange, command)),
    )
}

impl App {
    pub(super) fn view_control_status(&self) -> Element<'_, Message> {
        let now = std::time::Instant::now();
        let held = self.state.output_hold.value(now);
        let master_clipped = self.track_clipped(foniq_core::id::TrackId::MASTER, now);
        let meter = crate::widgets::vu_meter::clears_witness(
            canvas(
                HorizontalVuMeterWidget::new(
                    self.state.peak_l,
                    self.state.peak_r,
                    th::meter_green(),
                )
                .clipped(master_clipped)
                .held(held),
            )
            .width(Length::Fixed(OUTPUT_METER_WIDTH))
            .height(Length::Fixed(OUTPUT_METER_HEIGHT)),
            master_clipped,
            foniq_core::id::TrackId::MASTER,
        );
        let meter = with_hint(meter, output_hint(held));
        let health = column![
            audio_stream_indicator(&self.state.audio_stream_health),
            audio_cpu_indicator(
                self.state.audio_cpu_load_percent,
                self.state.audio_dropouts,
                self.state.audio_dropped_out(std::time::Instant::now()),
            ),
        ]
        .spacing(2)
        .align_x(Alignment::End);

        let health = container(health).id(container::Id::new(AUDIO_HEALTH_ID));

        let snap = crate::widgets::help::help(
            self.view_snap_group(),
            "Snap to the grid, its size, and triplets",
        );
        // Panic, as Cubase's MIDI Reset: every note still sounding let go.
        let panic = crate::widgets::help::help(
            container(style::segment_button(
                icons::icon(icons::BAN).size(14),
                Size::new(28.0, 24.0),
                None,
                Message::Panic,
            ))
            .padding(style::GROUP_INSET)
            .style(style::group),
            format!(
                "Panic · stops every note still sounding, a stuck one too, and puts the pitch and modulation wheels back at rest ({})",
                self.shortcuts
                    .combos_for(crate::shortcuts::ShortcutAction::Panic)
                    .first()
                    .map_or_else(
                        || "no shortcut".to_string(),
                        |combo| combo.label(crate::app::ON_MACOS)
                    )
            ),
        );
        row![snap, panic, meter, health]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
    }

    fn view_snap_group(&self) -> Element<'_, Message> {
        let grid = self.state.view.arrange_grid;
        let pixels_per_beat = self.timeline_pixels_per_beat();
        let grid_menu = pick_list(
            grid.choices(pixels_per_beat),
            Some(grid.choice(pixels_per_beat)),
            |choice| {
                Message::View(ViewMsg::Grid(
                    GridTarget::Arrange,
                    GridCommand::Choose(choice),
                ))
            },
        )
        .width(Length::Fixed(GRID_MENU_WIDTH))
        .padding([5, 8])
        .text_size(12)
        .style(style::group_pick_list)
        .menu_style(style::group_pick_list_menu);

        let group = row![
            snap_button(
                icons::icon(icons::MAGNET).size(14),
                grid.snap_enabled,
                GridCommand::ToggleSnap,
            ),
            grid_menu,
            snap_button(
                text("3").font(typography::PERFORM_LABEL).size(12),
                grid.selected.is_triplet(),
                GridCommand::ToggleTriplet,
            ),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        container(group)
            .padding(style::GROUP_INSET)
            .style(style::group)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        audio_cpu_indicator, audio_cpu_value, AUDIO_CPU_INDICATOR_WIDTH, AUDIO_CPU_VALUE_WIDTH,
    };
    use iced::{Color, Length};

    #[test]
    fn cpu_value_box_absorbs_every_supported_digit_count() {
        for displayed in [5, 13, 100, 999] {
            let value = audio_cpu_value(displayed, Color::WHITE);
            assert_eq!(
                value.as_widget().size().width,
                Length::Fixed(AUDIO_CPU_VALUE_WIDTH)
            );
        }
    }

    #[test]
    fn the_control_bar_leaves_the_cpu_load_its_whole_width() {
        let mut app = super::super::test_support::app();
        app.state.audio_cpu_load_percent = 100.0;
        // The longest names the bar's key menu shows.
        app.state.transport.bpm = 172.0;
        std::sync::Arc::make_mut(&mut app.state.project_tracks).key =
            Some(foniq_core::scale::Scale {
                root: 1,
                kind: foniq_core::scale::ScaleKind::HarmonicMinor,
            });
        // One row, then one with the compact transport from its narrowest,
        // then two rows. The bar must not lean
        // on the width of the machine's own font, so a far wider one than
        // any sans serif stands in too.
        for default in [iced::Font::DEFAULT, iced::Font::MONOSPACE] {
            for width in [
                1776.0, 1920.0, 1775.0, 1700.0, 1640.0, 1639.0, 1280.0, 960.0,
            ] {
                app.state.view.window_width = width;
                app.state.view.window_height = 900.0;
                let bounds = super::super::view_harness::container_bounds_in(
                    &app,
                    super::AUDIO_HEALTH_ID,
                    default,
                )
                .unwrap();
                assert_eq!(
                    bounds.width, AUDIO_CPU_INDICATOR_WIDTH,
                    "{default:?} {width}: {bounds:?}"
                );
                assert!(bounds.x + bounds.width <= width, "{width}: {bounds:?}");
            }
        }
    }

    #[test]
    fn a_dropout_is_said_once_and_shown_for_a_moment() {
        let mut state = crate::state::AppState::default();
        let now = std::time::Instant::now();
        state.observe_audio_dropouts(0, now);
        assert!(!state.audio_dropped_out(now));
        state.observe_audio_dropouts(2, now);
        assert!(state.status_text.starts_with("Audio dropout (2 so far)"));
        assert!(state.audio_dropped_out(now));
        state.status_text = "Saved".into();
        let later = now + std::time::Duration::from_secs(4);
        state.observe_audio_dropouts(2, later);
        assert_eq!(state.status_text, "Saved");
        assert!(!state.audio_dropped_out(later));
    }

    #[test]
    fn cpu_indicator_keeps_its_fixed_toolbar_footprint() {
        assert_eq!(
            audio_cpu_indicator(13.0, 0, false).as_widget().size().width,
            Length::Fixed(AUDIO_CPU_INDICATOR_WIDTH)
        );
    }
}
