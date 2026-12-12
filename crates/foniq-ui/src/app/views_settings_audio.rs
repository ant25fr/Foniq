//! Audio and MIDI hardware settings surface.

use iced::widget::{button, column, row, text};
use iced::{Element, Theme};

use crate::icons;
use crate::message::Message;
use crate::theme as th;
use crate::widgets::control_style;

use super::views_settings_rows::{
    action, group, hint, label_block, pick, setting_row, slider_control, status,
};
use super::*;
use crate::domains::transport::TransportMsg;
use crate::shortcuts::ShortcutAction;

const DEVICE_PICK_W: f32 = 260.0;
const SHORT_PICK_W: f32 = 140.0;

/// A status line with a dot coloured by how the hardware is doing.
fn health<'a>(dot: iced::Color, lit: bool, line: String) -> Element<'a, Message> {
    row![
        icons::icon(if lit {
            icons::CIRCLE_DOT
        } else {
            icons::CIRCLE
        })
        .size(9)
        .color(dot),
        hint(line),
    ]
    .spacing(5)
    .align_y(iced::Alignment::Center)
    .into()
}

impl App {
    pub(super) fn view_settings_audio_tab(&self) -> Element<'_, Message> {
        let settings = &self.state.audio_settings;
        let output_status = match &self.state.audio_stream_health {
            AudioStreamHealth::Running => {
                let active = settings
                    .active_output_name
                    .as_deref()
                    .unwrap_or("System Default");
                let backend = settings.active_backend.unwrap_or(settings.backend);
                health(
                    th::success(),
                    true,
                    format!("Running · {backend} · {active}"),
                )
            }
            AudioStreamHealth::Rebuilding => {
                health(th::accent(), false, "Applying configuration…".into())
            }
            AudioStreamHealth::Error(cause) => {
                health(th::danger(), false, format!("Output error · {cause}"))
            }
        };
        let has_input = settings.selected_input().is_some();
        let input_status = health(
            if has_input {
                th::success()
            } else {
                th::text_muted()
            },
            has_input,
            settings.input_description(),
        );
        let output_picker = pick(
            settings.output_choices(),
            Some(settings.selected_output_choice()),
            Message::SelectAudioOutput,
            DEVICE_PICK_W,
        );

        let mut hardware: Vec<Element<'_, Message>> = Vec::new();
        if foniq_audio_io::audio_host::AudioBackend::available().len() > 1 {
            hardware.push(setting_row(
                "Driver type",
                Some(hint("The audio system used for input and output.").into()),
                pick(
                    foniq_audio_io::audio_host::AudioBackend::available(),
                    Some(settings.backend),
                    Message::SelectAudioBackend,
                    SHORT_PICK_W,
                ),
            ));
        }
        if settings.backend == foniq_audio_io::audio_host::AudioBackend::Asio {
            hardware.push(setting_row(
                "Audio device",
                Some(column![output_status, input_status].spacing(3).into()),
                output_picker,
            ));
            hardware.push(label_block(
                "ASIO routing",
                Some(
                    hint(
                        "Choose speakers and headphones in the driver's control panel. \
                         ASIO4ALL exposes it from the Windows tray while running.",
                    )
                    .into(),
                ),
            ));
        } else {
            hardware.push(setting_row(
                "Output device",
                Some(output_status),
                output_picker,
            ));
            hardware.push(setting_row(
                "Input device",
                Some(input_status),
                pick(
                    settings.input_choices(),
                    Some(settings.selected_input_choice()),
                    Message::SelectAudioInput,
                    DEVICE_PICK_W,
                ),
            ));
        }
        hardware.push(setting_row(
            "Devices",
            Some(
                hint("Rescan after plugging hardware in; reconnect to restart the output.").into(),
            ),
            row![
                action("Rescan", Some(Message::RescanAudioDevices), false),
                action("Reconnect", Some(Message::ReconnectAudioOutput), true),
            ]
            .spacing(6),
        ));

        let mut buffers = row![].spacing(2);
        for size in settings.buffer_size_choices() {
            let chosen = settings.buffer_size == size;
            buffers = buffers.push(choice(
                size.to_string(),
                chosen,
                Message::SetBufferSize(size),
            ));
        }
        let buffer_latency_ms = settings.buffer_size as f64 / settings.sample_rate as f64 * 1_000.0;
        let mut engine_rows = vec![
            setting_row(
                "Sample rate",
                None,
                pick(
                    settings.sample_rate_choices(),
                    Some(crate::domains::audio_settings::AudioSampleRate(
                        settings.sample_rate,
                    )),
                    Message::SetAudioSampleRate,
                    SHORT_PICK_W,
                ),
            ),
            setting_row(
                "Buffer size",
                Some(
                    hint(format!(
                        "{buffer_latency_ms:.1} ms. Lower feels faster; higher leaves more CPU headroom."
                    ))
                    .into(),
                ),
                buffers,
            ),
        ];
        // ALSA, hence every Linux host here, is told how many periods to hold.
        if cfg!(target_os = "linux") {
            let mut periods = row![].spacing(2);
            for count in 1..=foniq_audio_io::MAX_OUTPUT_PERIODS {
                let chosen = settings.output_periods == count;
                periods = periods.push(choice(
                    count.to_string(),
                    chosen,
                    Message::SetOutputPeriods(count),
                ));
            }
            let held_ms = buffer_latency_ms * f64::from(settings.output_periods);
            engine_rows.push(setting_row(
                "Output periods",
                Some(
                    hint(format!(
                        "The output holds {held_ms:.1} ms. 1 answers soonest with no margin; \
                         each more adds a buffer of both."
                    ))
                    .into(),
                ),
                periods,
            ));
        }
        let engine = group(engine_rows);

        let volume = self.state.transport.metronome_volume;
        let on_macos = cfg!(target_os = "macos");
        let combo = |action: ShortcutAction| {
            self.shortcuts
                .combos_for(action)
                .first()
                .map_or_else(|| "unbound".to_string(), |combo| combo.label(on_macos))
        };
        let cores = foniq_engine::engine::AudioEngine::suggested_render_threads();
        let multicore = group([setting_row(
            "Multi-core processing",
            Some(
                hint(format!(
                    "Tracks that depend on no other render side by side on {} more \
                     core{} beside the audio thread; groups, returns and the master \
                     follow. Exports always use every core.",
                    cores,
                    if cores == 1 { "" } else { "s" }
                ))
                .into(),
            ),
            super::views_settings_rows::switch(self.state.multicore, Message::ToggleMulticore),
        )]);
        let loudness = group([setting_row(
            "Restart loudness on play",
            Some(
                hint(
                    "Playing from a stop starts the master's loudness, range and true \
                     peak again. Off, they run until clicked.",
                )
                .into(),
            ),
            super::views_settings_rows::switch(
                self.state.loudness_restarts,
                Message::ToggleLoudnessRestarts,
            ),
        )]);

        let metronome = group([setting_row(
            "Metronome volume",
            Some(
                hint(format!(
                    "On / off: {}. Louder: {}. Quieter: {}. Change them in Shortcuts.",
                    combo(ShortcutAction::ToggleMetronome),
                    combo(ShortcutAction::MetronomeLouder),
                    combo(ShortcutAction::MetronomeQuieter),
                ))
                .into(),
            ),
            slider_control(
                0.0..=2.0,
                volume,
                0.01,
                |volume| Message::Transport(TransportMsg::SetMetronomeVolume(volume)),
                format!("{:.0} %", volume * 100.0),
            ),
        )]);

        let mut body = column![].spacing(16);
        if let Some(error) = settings.catalog_error.as_ref() {
            body = body.push(status(format!("Device scan failed · {error}"), true));
        }
        body.push(group(hardware))
            .push(engine)
            .push(multicore)
            .push(metronome)
            .push(loudness)
            .into()
    }
}

/// One of a row of numbers, lit when it is the one in use.
fn choice<'a>(label: String, chosen: bool, press: Message) -> Element<'a, Message> {
    button(text(label).size(11))
        .on_press(press)
        .padding([4, 8])
        .style(move |_theme: &Theme, status| button::Style {
            border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..control_style::styled(chosen.then(th::accent), status)
        })
        .into()
}

#[cfg(test)]
mod multicore_tests {
    use crate::message::Message;

    #[test]
    fn multi_core_processing_is_on_by_default_and_kept_when_turned_off() {
        let mut app = super::super::test_support::app();
        assert!(app.state.multicore);
        let _ = app.update(Message::ToggleMulticore);
        assert!(!app.state.multicore);
        assert!(!app.ui_settings().multicore);
        // An older ui.json without the field turns it on.
        let old: crate::ui_settings::UiSettings = serde_json::from_str("{}").unwrap();
        assert!(old.multicore);
    }
}
