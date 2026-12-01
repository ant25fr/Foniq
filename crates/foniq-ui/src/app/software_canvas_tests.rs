//! The software renderer draws canvas shapes wherever the canvas sits: see
//! `third_party/iced_tiny_skia/VENDORED.md`.

use iced::widget::{canvas, column, row, scrollable, Space};
use iced::{mouse, Color, Element, Rectangle, Renderer, Size, Theme};
use iced_runtime::user_interface::{Cache, UserInterface};

/// A canvas filled with white.
struct White;

impl canvas::Program<()> for White {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(iced::Point::ORIGIN, bounds.size(), Color::WHITE);
        vec![frame.into_geometry()]
    }
}

#[test]
fn a_canvas_in_a_clipped_area_away_from_the_corner_is_drawn() {
    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;
    // A scrolling area, which draws in a clipping layer of its own, well away
    // from the window's corner, holding a canvas smaller than that distance.
    let view: Element<'_, ()> = column![
        Space::with_height(200),
        row![
            Space::with_width(300),
            scrollable(column![
                canvas(White).width(40).height(40),
                Space::with_height(100),
            ])
            .width(60)
            .height(60),
        ],
    ]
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

    let middle = ((220 * WIDTH + 320) * 4) as usize;
    assert_eq!(&pixels[middle..middle + 3], &[255, 255, 255]);
}
