//! Perform's header on the frame above its cards: the record status and the
//! record group, in as few rows as fit, and the Capture control.

use iced::widget::{button, column, container, horizontal_space, row, text, Row, Space};
use iced::{Alignment, Element, Length, Theme};

use crate::domains::perform::{CaptureMsg, CapturePhase, PerformMsg};
use crate::icons;
use crate::message::Message;
use crate::theme as th;
use crate::typography::PERFORM_TECH_STRONG;
use crate::widgets::help::help;
use crate::widgets::{control_style, segment_group};

use super::App;

/// The narrowest workspace, in interface pixels, that holds a readable
/// status beside the record group.
const ONE_ROW_MIN_WIDTH: f32 = 1_180.0;
const GAP: f32 = 12.0;
const RECORD_SPACING: f32 = 6.0;
const GROUP_SPACING: f32 = 4.0;
/// Room around a record control's label, so buttons and lists stand the
/// same height.
pub(super) const RECORD_CONTROL_PADDING: [f32; 2] = [6.0, 10.0];

/// What Perform records with: its status line and its controls.
pub(super) struct RecordGroup<'a> {
    pub status: Element<'a, Message>,
    pub controls: Vec<Element<'a, Message>>,
}

impl App {
    /// The header row above `workspace`, then the workspace's cards.
    pub(super) fn perform_cards<'a>(
        &'a self,
        record: RecordGroup<'a>,
        workspace: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        column![
            self.view_perform_header(record),
            Space::with_height(crate::shell_layout::PANE_GAP),
            workspace.into()
        ]
        .height(Length::Fill)
        .into()
    }

    fn view_perform_header<'a>(&'a self, record: RecordGroup<'a>) -> Element<'a, Message> {
        let status = container(record.status).clip(true);
        let record_group = Row::with_children(record.controls)
            .spacing(GROUP_SPACING)
            .align_y(Alignment::Center);
        let grouped = |content: Element<'a, Message>| {
            container(content)
                .padding(segment_group::GROUP_INSET)
                .style(segment_group::group)
        };
        if self.browser_workspace_width() >= ONE_ROW_MIN_WIDTH {
            row![status.width(Length::Fill), grouped(record_group.into())]
                .spacing(GAP)
                .align_y(Alignment::Center)
                .into()
        } else {
            column![status, grouped(record_group.wrap().into())]
                .spacing(RECORD_SPACING)
                .into()
        }
    }

    /// Starts and stops Capture, and says which state it is in.
    pub(super) fn capture_button(&self) -> Element<'_, Message> {
        let capture = &self.state.perform.capture;
        let active = capture.is_active();
        let button = button(capture_button_content(active))
            .on_press(Message::Perform(PerformMsg::Capture(CaptureMsg::Toggle)))
            .padding(RECORD_CONTROL_PADDING)
            .style(control_style::style(lit(
                capture.phase == CapturePhase::Recording,
                active,
            )));
        help(
            button,
            "Capture to Arrange: write what Perform plays into the timeline (F5)",
        )
    }

    /// Where Capture writes, and how far it has got.
    pub(super) fn capture_status(&self) -> String {
        let capture = &self.state.perform.capture;
        capture_destination_label(
            capture
                .arrange_start_samples()
                .unwrap_or(self.state.transport.position_samples),
            self.state.transport.sample_rate,
            capture.phase,
        )
    }
}

/// The fill of a record control: red while it records, the accent while it
/// is armed or finishing, and the plain control shade otherwise.
fn lit(recording: bool, active: bool) -> Option<iced::Color> {
    if recording {
        Some(th::danger())
    } else if active {
        Some(th::accent())
    } else {
        None
    }
}

fn capture_destination_label(
    arrange_samples: u64,
    sample_rate: u32,
    phase: CapturePhase,
) -> String {
    let seconds = if sample_rate == 0 {
        0.0
    } else {
        arrange_samples as f64 / f64::from(sample_rate)
    };
    let phase = match phase {
        CapturePhase::Idle => "READY",
        CapturePhase::Starting => "STARTING",
        CapturePhase::Recording => "CAPTURING",
        CapturePhase::Stopping => "STOPPING",
    };
    format!(
        "ARRANGE @ {} · {phase}",
        crate::state::AppState::format_time(seconds)
    )
}

fn capture_button_content(active: bool) -> Element<'static, Message> {
    let color = if active { th::bg_dark() } else { th::accent() };
    let capture_icon: Element<'static, Message> = if active {
        icons::icon(icons::STOP).size(11).color(color).into()
    } else {
        capture_to_arrange_icon()
    };
    row![
        capture_icon,
        text(if active {
            "STOP CAPTURE"
        } else {
            "CAPTURE → ARRANGE"
        })
        .font(PERFORM_TECH_STRONG)
        .size(9)
        .color(color),
        segment_group::shortcut("F5", color),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// Purpose-built Capture mark: a record source feeding linear timeline lanes.
/// It deliberately shares no glyph with the Arrange workspace or timeline
/// expansion controls.
fn capture_to_arrange_icon() -> Element<'static, Message> {
    let lane = || {
        container(horizontal_space())
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(1.0))
            .style(|_theme: &Theme| container::Style {
                background: Some(th::accent().into()),
                ..Default::default()
            })
    };
    let lanes = iced::widget::column![lane(), lane(), lane()]
        .spacing(2)
        .align_x(iced::Alignment::Start);

    row![
        icons::icon(icons::CIRCLE_DOT).size(10).color(th::danger()),
        text("›")
            .font(PERFORM_TECH_STRONG)
            .size(10)
            .color(th::accent()),
        lanes,
    ]
    .spacing(2)
    .align_y(iced::Alignment::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_label_keeps_the_fixed_arrange_destination_visible() {
        let label = capture_destination_label(96_000, 48_000, CapturePhase::Recording);
        assert!(label.starts_with("ARRANGE @ "));
        assert!(label.ends_with("CAPTURING"));
    }
}
