//! The Pitch view drawn for real, without a window, over the waveform of a
//! sung line. Set `FONIQ_PITCH_PNG` to a folder to keep the images.

use std::f32::consts::TAU;
use std::sync::Arc;

use iced::widget::canvas;
use iced::{mouse, Color, Element, Length, Rectangle, Renderer, Size, Theme};
use iced_runtime::user_interface::{Cache, UserInterface};

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::pitch_correction::analyze;

use crate::message::Message;
use crate::state::PitchShown;
use crate::widgets::audio_clip_detail::AudioClipDetailWidget;

const RATE: u32 = 44_100;
const WIDTH: u32 = 900;
const HEIGHT: u32 = 260;

/// Three notes between silences, with a vibrato on the last.
fn sung_line() -> DecodedAudio {
    let mut phase = 0.0f32;
    let samples = (0..(3.2 * RATE as f32) as usize)
        .map(|n| {
            let t = n as f32 / RATE as f32;
            let Some(&(midi, from, to)) = [(57.0, 0.1, 0.8), (59.0, 0.95, 1.6), (62.0, 1.75, 3.0)]
                .iter()
                .find(|(_, from, to)| t >= *from && t < *to)
            else {
                return 0.0;
            };
            let vibrato = if midi == 62.0 {
                0.35 * (TAU * 5.5 * t).sin()
            } else {
                0.0
            };
            let hertz = 440.0 * 2f32.powf((midi + vibrato - 69.0) / 12.0);
            phase = (phase + hertz / RATE as f32).fract();
            let envelope = ((t - from) / 0.05).min(1.0).min((to - t) / 0.08).max(0.0);
            envelope
                * 0.5
                * (1..=4)
                    .map(|h| (TAU * phase * h as f32).sin() / h as f32)
                    .sum::<f32>()
        })
        .collect();
    DecodedAudio {
        channels: vec![samples],
        sample_rate: RATE,
    }
}

/// The editor of `audio`, drawn as pixels.
fn render(audio: &Arc<DecodedAudio>, pitch: PitchShown) -> Vec<u8> {
    render_view(audio, pitch, None)
}

/// The same, with the view the producer left it at.
fn render_view(
    audio: &Arc<DecodedAudio>,
    pitch: PitchShown,
    view: Option<crate::widgets::clip_editor_view::StoredClipView>,
) -> Vec<u8> {
    let frames = audio.num_frames() as u64;
    let widget = AudioClipDetailWidget {
        wheel_zoom: Default::default(),
        location: foniq_project::TimelineLocation::Arrange,
        track_id: foniq_core::id::TrackId::new(),
        clip_id: foniq_core::id::ClipId::new(),
        audio: Arc::clone(audio),
        duration_samples: frames,
        source_offset: 0,
        start_marker: 0,
        sample_rate: RATE,
        bpm: 120.0,
        grid: Default::default(),
        track_color: Color::from_rgb(0.4, 0.7, 0.9),
        playhead_frame: None,
        loop_enabled: false,
        loop_start: 0,
        loop_end: frames,
        loop_content_end: frames,
        editor_frames: (0, frames),
        playback_direction: Default::default(),
        transient_markers: Default::default(),
        selected_transient_marker: None,
        warp_markers: Default::default(),
        selected_warp_marker: None,
        stretch: None,
        pitch,
        gain_envelope: Default::default(),
        envelope_gesture: Default::default(),
        view,
    };
    let view: Element<'_, Message> = canvas(widget)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    let mut renderer = Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let size = Size::new(WIDTH as f32, HEIGHT as f32);
    let mut interface = UserInterface::build(view, size, Cache::default(), &mut renderer);
    interface.draw(
        &mut renderer,
        &Theme::Dark,
        &iced::advanced::renderer::Style {
            text_color: Color::WHITE,
        },
        mouse::Cursor::Unavailable,
    );
    let Renderer::Secondary(software) = &mut renderer else {
        panic!("the software renderer");
    };
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    software.draw::<&str>(
        &mut tiny_skia::PixmapMut::from_bytes(&mut pixels, WIDTH, HEIGHT).unwrap(),
        &mut tiny_skia::Mask::new(WIDTH, HEIGHT).unwrap(),
        &iced_tiny_skia::graphics::Viewport::with_physical_size(Size::new(WIDTH, HEIGHT), 1.0),
        &[Rectangle::with_size(size)],
        Color::BLACK,
        &[],
    );
    pixels
}

fn keep(name: &str, pixels: &[u8]) {
    let Ok(folder) = std::env::var("FONIQ_PITCH_PNG") else {
        return;
    };
    let image = tiny_skia::Pixmap::from_vec(
        pixels.to_vec(),
        tiny_skia::IntSize::from_wh(WIDTH, HEIGHT).unwrap(),
    )
    .unwrap();
    image
        .save_png(std::path::Path::new(&folder).join(name))
        .unwrap();
}

fn differing(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(x, y)| x != y)
        .count()
}

#[test]
fn the_notes_are_drawn_over_the_waveform_and_only_while_shown() {
    let audio = Arc::new(sung_line());
    let notes = analyze(&audio);
    assert_eq!(notes.len(), 3, "{notes:?}");

    let plain = render(&audio, PitchShown::Off);
    let shown = render(&audio, PitchShown::Notes(Arc::new(notes)));
    let reading = render(&audio, PitchShown::Reading);
    keep("off.png", &plain);
    keep("notes.png", &shown);
    keep("reading.png", &reading);

    // Three bars and their curves are many pixels; the message is few.
    assert!(differing(&plain, &shown) > 2_000);
    assert!(differing(&plain, &reading) > 20);
    assert!(differing(&plain, &reading) < differing(&plain, &shown));
    // Off draws nothing of it.
    assert_eq!(differing(&plain, &render(&audio, PitchShown::Off)), 0);
}

#[test]
fn a_zoomed_editor_shows_its_scrollbar_and_a_framed_one_does_not() {
    use crate::timeline_geometry::TimelineViewport;
    use crate::widgets::clip_editor_view::StoredClipView;

    let audio = Arc::new(sung_line());
    let framed = render_view(&audio, PitchShown::Off, None);
    let zoomed = render_view(
        &audio,
        PitchShown::Off,
        Some(StoredClipView::Viewport(TimelineViewport::new(8.0, 0.0))),
    );
    keep("zoomed.png", &zoomed);

    // The strip along the bottom: only the zoomed editor has a bar there.
    let strip = |pixels: &[u8]| {
        let from =
            ((HEIGHT - crate::widgets::horizontal_bar::BAR_HEIGHT as u32) * WIDTH * 4) as usize;
        pixels[from..].to_vec()
    };
    assert!(differing(&strip(&framed), &strip(&zoomed)) > 500);
}
