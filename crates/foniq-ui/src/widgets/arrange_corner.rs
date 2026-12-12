//! Labelled cells in the header column beside a timeline's ruler and minimap.

use foniq_core::meter::MeterMap;
use iced::widget::{container, horizontal_space, row, text};
use iced::{Element, Length, Theme};

use crate::message::Message;
use crate::theme as th;

/// A header-column cell with a title on the left and a detail on the right.
pub fn arrange_corner<'a>(
    title: String,
    detail: String,
    width: f32,
    height: f32,
) -> Element<'a, Message> {
    container(
        row![
            text(title)
                .size(11)
                .font(crate::typography::TRACK_TITLE)
                .color(th::text()),
            horizontal_space(),
            text(detail).size(11).color(th::text_dim()),
        ]
        .align_y(iced::Alignment::Center),
    )
    .padding([0, 12])
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .align_y(iced::alignment::Vertical::Center)
    .style(|_theme: &Theme| container::Style {
        background: Some(th::bg_surface().into()),
        ..Default::default()
    })
    .into()
}

/// Song length beside the minimap, in bars and minutes: `beats` long, which
/// last `seconds` once the tempo lane has had its say.
pub fn song_length_label(beats: f64, seconds: f64, meter: &MeterMap) -> String {
    if beats <= 0.0 || seconds <= 0.0 {
        return "Empty".into();
    }
    // A hair over a bar line, from rounding to samples, starts no new bar.
    let bars = u64::from(meter.position_at(beats - 4e-6).bar) + 1;
    let whole_seconds = seconds.round() as u64;
    format!(
        "{}, {}:{:02}",
        counted(bars as usize, "bar"),
        whole_seconds / 60,
        whole_seconds % 60
    )
}

/// The track and clip counts beside the ruler.
pub fn arrangement_size_labels(track_count: usize, clip_count: usize) -> (String, String) {
    (counted(track_count, "track"), counted(clip_count, "clip"))
}

/// `count` of `unit`, plural unless there is one.
pub fn counted(count: usize, unit: &str) -> String {
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use foniq_core::meter::TimeSignature;

    #[test]
    fn the_song_length_reads_in_whole_bars_and_minutes() {
        let meter = MeterMap::default();
        assert_eq!(song_length_label(280.0, 140.0, &meter), "70 bars, 2:20");
        assert_eq!(song_length_label(122.0, 61.0, &meter), "31 bars, 1:01");
        assert_eq!(song_length_label(4.0, 2.0, &meter), "1 bar, 0:02");
        let mut waltz = MeterMap::default();
        assert!(waltz.set_change(0, TimeSignature::new(3, 4).unwrap()));
        assert_eq!(song_length_label(12.0, 6.0, &waltz), "4 bars, 0:06");
    }

    #[test]
    fn track_and_clip_counts_read_singular_for_one() {
        assert_eq!(
            arrangement_size_labels(1, 1),
            ("1 track".into(), "1 clip".into())
        );
        assert_eq!(
            arrangement_size_labels(8, 0),
            ("8 tracks".into(), "0 clips".into())
        );
    }

    #[test]
    fn an_empty_song_has_no_length() {
        assert_eq!(song_length_label(0.0, 0.0, &MeterMap::default()), "Empty");
    }
}
