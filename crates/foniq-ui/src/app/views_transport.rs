//! The control bar's transport buttons and recessed position display.

use iced::widget::{
    button, canvas, column, container, mouse_area, pick_list, row, text, text_input,
};
use iced::{Alignment, Element, Length, Size};

use crate::domains::midi_recording::RecordGrid;
use crate::domains::perform::PerformMsg;
use crate::domains::transport::TransportMsg;

use crate::icons;
use crate::message::Message;
use crate::state::{AppState, Workspace};
use crate::theme as th;
use crate::typography;
use crate::widgets::swing_knob::{parse_swing_percent, SwingKnobWidget};

use super::views_control_bar_style as style;
use super::*;

const TRANSPORT_BUTTON_WIDTH: f32 = 34.0;
const PLAY_BUTTON_WIDTH: f32 = 38.0;
const TRANSPORT_BUTTON_HEIGHT: f32 = 30.0;
const POSITION_WIDTH: f32 = 100.0;
/// Wide enough for "PERFORMANCE TIME", so switching workspace never moves
/// the display's other fields.
const TIME_WIDTH: f32 = 96.0;
const BPM_INPUT_WIDTH: f32 = 40.0;
const METRONOME_BUTTON_WIDTH: f32 = 42.0;
/// The compact transport's Click and Map buttons and record grid.
const COMPACT_METRONOME_BUTTON_WIDTH: f32 = 34.0;
const COMPACT_QUANTIZE_GRID_WIDTH: f32 = 50.0;
const SWING_WIDTH: f32 = 86.0;
const SIGNATURE_WIDTH: f32 = 36.0;
const QUANTIZE_BUTTON_WIDTH: f32 = 28.0;
/// Room for "1/16T" and the menu's arrow.
const QUANTIZE_GRID_WIDTH: f32 = 60.0;

/// What the position display reads.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PositionReadout {
    pub position: String,
    pub time: String,
    pub time_label: &'static str,
}

/// Perform runs its own clock from zero, so the display follows that clock
/// there and the Arrange cursor everywhere else.
pub(super) fn position_readout(state: &AppState) -> PositionReadout {
    if state.view.workspace == Workspace::Perform {
        let seconds = if state.transport.sample_rate == 0 {
            0.0
        } else {
            state.perform.performance_position_samples as f64
                / f64::from(state.transport.sample_rate)
        };
        let beats = state.perform.performance_clock.beats_at(
            state.perform.performance_position_samples,
            state.transport.bpm,
            state.transport.sample_rate,
        );
        return PositionReadout {
            position: perform_position(state, beats),
            time: AppState::format_time(seconds),
            time_label: "PERFORMANCE TIME",
        };
    }
    let counted = state.position_seconds();
    let beat = counted * state.transport.bpm / 60.0;
    // An automated tempo makes elapsed time differ from the counted one.
    let seconds = match state.tempo_lane() {
        Some(lane) => {
            foniq_core::tempo::seconds_at(std::slice::from_ref(lane), beat, state.transport.bpm)
        }
        None => counted,
    };
    PositionReadout {
        position: state.transport.meter.position_label(beat),
        time: AppState::format_time(seconds),
        time_label: "TIME",
    }
}

fn transport_button<'a>(
    icon: char,
    width: f32,
    lit: Option<iced::Color>,
    message: Message,
    says: &'static str,
) -> Element<'a, Message> {
    let button = style::segment_button(
        icons::icon(icon).size(14),
        Size::new(width, TRANSPORT_BUTTON_HEIGHT),
        lit,
        message,
    );
    crate::widgets::help::help(button, says)
}

/// One field of the display: a value over its label.
fn display_field<'a>(
    value: impl Into<Element<'a, Message>>,
    label: &'a str,
    width: f32,
) -> Element<'a, Message> {
    container(
        column![value.into(), style::display_label(label, th::text_dim())]
            .spacing(1)
            .align_x(Alignment::Center),
    )
    .center_x(Length::Fixed(width))
    .center_y(Length::Fill)
    .into()
}

impl App {
    /// The transport, `compact` when the bar's one row is short of room:
    /// the elapsed time is left out and the buttons are narrower.
    pub(super) fn view_transport(&self, compact: bool) -> Element<'_, Message> {
        row![
            self.view_transport_buttons(compact),
            self.view_position_display(compact)
        ]
        .spacing(if compact { 6 } else { 10 })
        .align_y(Alignment::Center)
        .into()
    }

    fn view_transport_buttons(&self, compact: bool) -> Element<'_, Message> {
        let playing = self.state.transport.is_playing();
        let text_button_width = if compact {
            COMPACT_METRONOME_BUTTON_WIDTH
        } else {
            METRONOME_BUTTON_WIDTH
        };
        let buttons = row![
            transport_button(
                icons::SKIP_BACK,
                TRANSPORT_BUTTON_WIDTH,
                None,
                Message::Transport(TransportMsg::SeekToBeat(0.0)),
                "Back to the start of the song",
            ),
            transport_button(
                icons::STOP,
                TRANSPORT_BUTTON_WIDTH,
                None,
                Message::Transport(TransportMsg::Stop),
                "Stop · the song returns to where it started",
            ),
            transport_button(
                icons::PLAY,
                PLAY_BUTTON_WIDTH,
                playing.then(th::success),
                Message::Transport(if playing {
                    TransportMsg::Stop
                } else {
                    TransportMsg::Play
                }),
                "Play or stop · Space",
            ),
            transport_button(
                icons::CIRCLE,
                TRANSPORT_BUTTON_WIDTH,
                (self.state.audio_recording.is_recording()
                    || self.state.midi_recording.is_recording())
                .then(th::danger),
                Message::ToggleAudioRecording,
                "Record into the armed track: audio, or the notes played on a MIDI keyboard",
            ),
            self.view_record_quantize(compact),
            transport_button(
                icons::REPEAT,
                TRANSPORT_BUTTON_WIDTH,
                self.state.transport.loop_enabled.then(th::accent),
                Message::Transport(TransportMsg::ToggleArrangementLoop),
                "Loop the marked region of Arrange",
            ),
            crate::widgets::help::help(
                iced::widget::mouse_area(style::segment_button(
                    text("Click").font(typography::PERFORM_DISPLAY).size(11),
                    Size::new(text_button_width, TRANSPORT_BUTTON_HEIGHT),
                    self.state.transport.metronome.then(th::accent),
                    Message::Transport(TransportMsg::ToggleMetronome),
                ))
                .on_right_press(Message::View(ViewMsg::ShowContextMenu {
                    x: crate::domains::view::AT_POINTER,
                    y: crate::domains::view::AT_POINTER,
                    target: crate::state::ContextMenuTarget::Metronome,
                })),
                "Metronome on or off · right-click for the count-in",
            ),
            crate::widgets::help::help(
                style::segment_button(
                    text("Map").font(typography::PERFORM_DISPLAY).size(11),
                    Size::new(text_button_width, TRANSPORT_BUTTON_HEIGHT),
                    self.midi_learn.active.then(th::accent),
                    Message::MidiMap(super::midi_mapping::MidiMapMsg::ToggleLearn),
                ),
                "MIDI learn: click, move a control, then move your controller",
            ),
        ]
        .spacing(2);
        container(buttons)
            .padding(style::GROUP_INSET)
            .style(style::group)
            .into()
    }

    /// The Q switch of record quantization and the grid it uses, beside
    /// the record button.
    fn view_record_quantize(&self, compact: bool) -> Element<'_, Message> {
        let size = Size::new(QUANTIZE_BUTTON_WIDTH, TRANSPORT_BUTTON_HEIGHT);
        let lit = self.state.record_quantize.then(th::accent);
        let switch = style::segment_button(
            crate::widgets::foniq_logo::q_sign(size, lit),
            size,
            lit,
            Message::ToggleRecordQuantize,
        );
        let grid = pick_list(
            RecordGrid::ALL,
            Some(self.state.record_grid),
            Message::SetRecordGrid,
        )
        .width(Length::Fixed(if compact {
            COMPACT_QUANTIZE_GRID_WIDTH
        } else {
            QUANTIZE_GRID_WIDTH
        }))
        .padding([6, 4])
        .text_size(11)
        .style(style::group_pick_list)
        .menu_style(style::group_pick_list_menu);
        row![
            crate::widgets::help::help(
                switch,
                "Record quantization: move the notes of a MIDI take onto the grid",
            ),
            crate::widgets::help::help(grid, "Grid of record quantization"),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .into()
    }

    fn view_position_display(&self, compact: bool) -> Element<'_, Message> {
        let readout = position_readout(&self.state);
        let position = text(readout.position)
            .font(typography::PERFORM_TECH_STRONG)
            .size(19)
            .color(th::text());
        let time = text(readout.time)
            .font(typography::PERFORM_TECH)
            .size(14)
            .color(th::text());

        let mut fields = row![
            display_field(position, "BAR  BEAT  16TH", POSITION_WIDTH),
            style::display_divider(),
        ];
        if !compact {
            fields = fields
                .push(display_field(time, readout.time_label, TIME_WIDTH))
                .push(style::display_divider());
        }
        let fields = fields
            .extend([
                crate::widgets::help::help(
                    self.view_bpm_field(),
                    "Tempo · drag, type or nudge it; Tap sets it by tapping",
                ),
                style::display_divider(),
                crate::widgets::help::help(
                    self.view_signature_field(),
                    "Time signature · type one such as 7/8 and press Enter",
                ),
                style::display_divider(),
                crate::widgets::help::help(
                    self.view_key_field(),
                    "Key of the project, followed by the piano roll and Scale effects",
                ),
                style::display_divider(),
                crate::widgets::help::help(
                    self.view_swing_field(),
                    "Swing applied to generated notes",
                ),
            ])
            .height(Length::Fill)
            .align_y(Alignment::Center);

        container(fields)
            .height(Length::Fixed(style::DISPLAY_HEIGHT))
            .padding([0, 2])
            .style(style::display)
            .into()
    }

    /// The signature in effect at the playhead; typing one changes it from
    /// the bar of the play start. Perform shows the one its scenes set.
    fn view_signature_field(&self) -> Element<'_, Message> {
        if self.state.view.workspace == crate::state::Workspace::Perform
            && self.state.perform.layout == foniq_project::PerformLayout::Clips
        {
            let signature = self.state.perform.clip_editor.meter.signature;
            return crate::widgets::help::help(
                text(signature.to_string())
                    .font(typography::PERFORM_TECH)
                    .size(14)
                    .color(th::text())
                    .width(SIGNATURE_WIDTH),
                "Perform's signature · each scene may set its own",
            );
        }
        let transport = &self.state.transport;
        let current = transport
            .meter
            .position_at(transport.position_beats())
            .signature
            .to_string();
        let shown = transport.signature_text.clone().unwrap_or(current);
        let input = text_input("4/4", &shown)
            .on_input(|value| Message::Transport(TransportMsg::SignatureChanged(value)))
            .on_submit(Message::Transport(TransportMsg::SignatureSubmit))
            .font(typography::PERFORM_TECH)
            .size(14)
            .padding([0, 2])
            .width(Length::Fixed(SIGNATURE_WIDTH))
            .style(style::display_input);
        let input =
            crate::widgets::hint::with_hint(input, "Applies from the bar of the play start");
        container(
            column![input, style::display_label("SIG", th::text_dim())]
                .spacing(1)
                .align_x(Alignment::Center),
        )
        .padding([0, 6])
        .center_y(Length::Fill)
        .into()
    }

    fn view_bpm_field(&self) -> Element<'_, Message> {
        // An automated tempo is read from its lane and cannot be typed over.
        let automated = self.state.tempo_lane().map(|lane| {
            let transport = &self.state.transport;
            let bpm = foniq_core::tempo::bpm_at(
                std::slice::from_ref(lane),
                transport.position_beats(),
                transport.bpm,
            );
            format!("{bpm:.0}")
        });
        let label = if automated.is_some() {
            style::display_label("BPM AUTO", th::accent())
        } else {
            style::display_label("BPM", th::text_dim())
        };
        let shown = automated
            .clone()
            .unwrap_or_else(|| self.state.transport.bpm_text.clone());
        let bpm_input = text_input("BPM", &shown)
            .font(typography::PERFORM_TECH)
            .size(14)
            .padding([0, 2])
            .width(Length::Fixed(BPM_INPUT_WIDTH))
            .style(style::display_input);
        let bpm_input = if automated.is_some() {
            bpm_input
        } else {
            bpm_input
                .on_input(|t| Message::Transport(TransportMsg::BpmChanged(t)))
                .on_submit(Message::Transport(TransportMsg::BpmSubmit))
        };
        let nudge = |icon: char, delta: f64| {
            button(icons::icon(icon).size(8))
                .on_press(Message::Transport(TransportMsg::NudgeBpm(delta)))
                .padding([0, 3])
                .style(style::segment(None))
        };
        let nudges = column![
            nudge(icons::CHEVRON_UP, 1.0),
            nudge(icons::CHEVRON_DOWN, -1.0)
        ]
        .spacing(1);

        let value = column![bpm_input, label]
            .spacing(1)
            .align_x(Alignment::Center);
        // The wheel over the value turns the tempo, a BPM a notch, as in Live.
        let value: Element<'_, Message> = if automated.is_some() {
            value.into()
        } else {
            mouse_area(value)
                .on_scroll(|delta| {
                    Message::Transport(TransportMsg::NudgeBpm(wheel_bpm_steps(delta)))
                })
                .into()
        };
        container(
            row![
                value,
                nudges,
                button(text("Tap").font(typography::PERFORM_DISPLAY).size(10))
                    .on_press_with(|| {
                        Message::Transport(TransportMsg::TapTempo(std::time::Instant::now()))
                    })
                    .padding([2, 5])
                    .style(style::segment(None)),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        )
        .padding([0, 6])
        .center_y(Length::Fill)
        .into()
    }

    fn view_swing_field(&self) -> Element<'_, Message> {
        let project_swing = self.state.perform.project_swing();
        let locked = self.state.perform.capture.is_active();
        let submit = parse_swing_percent(self.state.perform.project_swing_input())
            .map(|swing| Message::Perform(PerformMsg::SetProjectSwing(swing.get())))
            .unwrap_or_else(|| {
                Message::Perform(PerformMsg::ProjectSwingInput(format!(
                    "{:.0}",
                    project_swing.get() * 100.0
                )))
            });
        let input = text_input("%", self.state.perform.project_swing_input())
            .font(typography::PERFORM_TECH)
            .size(14)
            .padding([0, 2])
            .width(Length::Fixed(34.0))
            .style(style::display_input);
        let input = if locked {
            input
        } else {
            input
                .on_input(|value| Message::Perform(PerformMsg::ProjectSwingInput(value)))
                .on_submit(submit)
        };
        let knob: Element<'_, Message> =
            canvas(SwingKnobWidget::project_locked(project_swing, locked))
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .into();
        let label = if locked {
            style::display_label("CAPTURE LOCK", th::accent())
        } else {
            style::display_label("SWING", th::text_dim())
        };

        container(
            column![
                row![knob, input].spacing(4).align_y(Alignment::Center),
                label
            ]
            .align_x(Alignment::Center),
        )
        .center_x(Length::Fixed(SWING_WIDTH))
        .center_y(Length::Fill)
        .into()
    }
}

/// "bar.beat.sixteenth" of Perform's beat `beats`, counted from the bar line
/// its signature began on.
/// Whole BPM a wheel turn asks for: one a notch up or down, and one per
/// 30 pixels of a touchpad's scroll.
fn wheel_bpm_steps(delta: iced::mouse::ScrollDelta) -> f64 {
    let steps = match delta {
        iced::mouse::ScrollDelta::Lines { y, .. } => y,
        iced::mouse::ScrollDelta::Pixels { y, .. } => y / 30.0,
    };
    f64::from(steps.round())
}

fn perform_position(state: &AppState, beats: f64) -> String {
    let meter = state.perform.clip_editor.meter;
    let signature = meter.signature;
    // A hair under a line counts as on it.
    let anchor = state.perform.performance_clock.beats_at(
        meter.anchor,
        state.transport.bpm,
        state.transport.sample_rate,
    );
    let since = (beats - anchor + 1e-6).max(0.0);
    let bar = (since / signature.bar_length()).floor();
    let within = since - bar * signature.bar_length();
    let beat = (within / signature.beat_length()).floor();
    let sixteenth = ((within - beat * signature.beat_length()) / 0.25).floor();
    format!(
        "{}.{}.{}",
        u64::from(meter.bar) + bar as u64 + 1,
        beat as u64 + 1,
        sixteenth as u64 + 1
    )
}

#[cfg(test)]
mod tests {
    use super::{position_readout, PositionReadout};
    use crate::state::{AppState, Workspace};

    #[test]
    fn perform_reads_its_own_zero_based_clock_in_the_display() {
        let mut state = AppState::default();
        state.view.workspace = Workspace::Perform;
        state.transport.sample_rate = 48_000;
        state.transport.bpm = 120.0;
        state.transport.position_samples = 480_000;
        state.perform.performance_position_samples = 156_000;

        assert_eq!(
            position_readout(&state),
            PositionReadout {
                position: "2.3.3".into(),
                time: "00:03.25".into(),
                time_label: "PERFORMANCE TIME",
            }
        );
    }

    #[test]
    fn a_tempo_change_does_not_move_the_bars_perform_already_played() {
        let mut state = AppState::default();
        state.view.workspace = Workspace::Perform;
        state.transport.sample_rate = 48_000;
        state.transport.bpm = 120.0;
        let clock = &mut state.perform.performance_clock;
        clock.observe(96_000, 120.0, 48_000);
        // Two seconds at 120 bpm are four beats; one more second at 60.
        clock.observe(96_001, 60.0, 48_000);
        clock.observe(144_000, 60.0, 48_000);
        state.transport.bpm = 60.0;
        state.perform.performance_position_samples = 144_000;

        // Five beats in 4/4: the second beat of bar 2. Counted all at 60 bpm
        // it would read 3 beats, the end of bar 1.
        assert_eq!(position_readout(&state).position, "2.2.1");
        assert_eq!(position_readout(&state).time, "00:03.00");
    }

    #[test]
    fn arrange_reads_its_cursor_as_bar_beat_sixteenth_and_time() {
        let mut state = AppState::default();
        state.view.workspace = Workspace::Arrange;
        state.transport.sample_rate = 48_000;
        state.transport.bpm = 120.0;
        state.transport.position_samples = 156_000;
        state.perform.performance_position_samples = 480_000;

        assert_eq!(
            position_readout(&state),
            PositionReadout {
                position: "2.3.3".into(),
                time: "00:03.25".into(),
                time_label: "TIME",
            }
        );
    }
}

#[cfg(test)]
mod wheel_tests {
    use iced::{mouse, Point};

    use crate::app::test_support::app;
    use crate::app::view_harness::events_at;
    use crate::domains::transport::TransportMsg;
    use crate::message::Message;

    /// The tempo a wheel notch over the control bar asks for, where any does.
    fn wheel_over_the_bar(app: &crate::app::App, notches: f32) -> Option<Message> {
        (300..1100).step_by(4).find_map(|x| {
            let point = Point::new(x as f32, 72.0);
            events_at(
                app,
                point,
                &[
                    iced::Event::Mouse(mouse::Event::CursorMoved { position: point }),
                    iced::Event::Mouse(mouse::Event::WheelScrolled {
                        delta: mouse::ScrollDelta::Lines { x: 0.0, y: notches },
                    }),
                ],
            )
            .into_iter()
            .find(|message| matches!(message, Message::Transport(TransportMsg::NudgeBpm(_))))
        })
    }

    #[test]
    fn the_wheel_over_the_tempo_turns_it_a_bpm_a_notch() {
        let mut app = app();
        app.state.view.window_width = 1_600.0;
        app.state.view.window_height = 900.0;
        let up = wheel_over_the_bar(&app, 1.0).expect("the tempo hears the wheel");
        assert!(matches!(up, Message::Transport(TransportMsg::NudgeBpm(step)) if step == 1.0));

        let before = app.state.transport.bpm;
        let _ = app.update(up);
        let _ = app.update(wheel_over_the_bar(&app, -3.0).unwrap());
        assert_eq!(app.state.transport.bpm, before - 2.0);
    }

    #[test]
    fn a_touchpad_moves_the_tempo_by_its_distance() {
        use super::wheel_bpm_steps;
        assert_eq!(
            wheel_bpm_steps(mouse::ScrollDelta::Pixels { x: 0.0, y: 10.0 }),
            0.0
        );
        assert_eq!(
            wheel_bpm_steps(mouse::ScrollDelta::Pixels { x: 0.0, y: -61.0 }),
            -2.0
        );
    }
}
