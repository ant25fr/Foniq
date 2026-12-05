//! Project persistence preferences.

use iced::widget::text_input;
use iced::Element;

use crate::message::Message;

use super::views_settings_rows::{group, hint, setting_row, slider_control, switch};
use super::*;

impl App {
    pub(super) fn view_settings_project_tab(&self) -> Element<'_, Message> {
        group([
            setting_row(
                "Auto save named projects",
                Some(
                    hint(
                        "Saves to the project's own file two seconds after editing stops. \
                         Untitled projects wait for Save As.",
                    )
                    .into(),
                ),
                switch(self.state.auto_save_enabled, Message::ToggleAutoSave),
            ),
            setting_row(
                "New track volume",
                Some(
                    hint(
                        "The fader level of a track you add or that an import makes. \
                         Bounces, stems and frozen tracks keep their source's level.",
                    )
                    .into(),
                ),
                slider_control(
                    crate::ui_settings::NEW_TRACK_VOLUME_DB,
                    self.state.new_track_volume_db,
                    0.5,
                    Message::SetNewTrackVolumeDb,
                    format_track_db(self.state.new_track_volume_db),
                ),
            ),
            setting_row(
                "Artist",
                Some(hint("Written into exported audio files, with their title.").into()),
                text_input("None", &self.state.export_artist)
                    .on_input(Message::SetExportArtist)
                    .size(12)
                    .width(200),
            ),
            setting_row(
                "Reduced latency monitoring",
                Some(
                    hint(
                        "Monitored tracks wait less for delay compensation. Their clips \
                         share the earlier timing; sends and returns stay active.",
                    )
                    .into(),
                ),
                switch(
                    self.state.project_tracks.reduced_latency_monitoring,
                    Message::SetReducedLatencyMonitoring(
                        !self.state.project_tracks.reduced_latency_monitoring,
                    ),
                ),
            ),
        ])
    }
}

/// `+1.5 dB`, `0.0 dB`, `-6.0 dB`.
fn format_track_db(db: f32) -> String {
    if db > 0.0 {
        format!("+{db:.1} dB")
    } else {
        format!("{db:.1} dB")
    }
}
