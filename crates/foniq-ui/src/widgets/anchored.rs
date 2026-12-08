//! A popup laid out at a point, from the room it really has.
//!
//! A context menu opens below the pointer, as in Live and Bitwig; when it
//! does not fit below, it opens above; when it fits neither way it keeps to
//! the window. The room is the layout's own, not a window size kept in the
//! state, which an interface scale change or a missed resize leaves stale.

use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{event, Element, Event, Length, Point, Rectangle, Size, Vector};

pub struct Anchored<'a, Message, Theme = iced::Theme, Renderer = iced::Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    at: Point,
    width: f32,
    slide: bool,
}

/// `content` at `at`, at most `width` wide.
pub fn anchored<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    at: Point,
    width: f32,
) -> Anchored<'a, Message, Theme, Renderer> {
    Anchored {
        content: content.into(),
        at,
        width,
        slide: false,
    }
}

/// As [`anchored`], for a menu whose first rows are the ones wanted: short of
/// room below the pointer it slides up only as far as it must, so its top
/// stays as near the pointer as the window allows, instead of opening wholly
/// above it, which puts its first rows far from the click.
pub fn anchored_sliding<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    at: Point,
    width: f32,
) -> Anchored<'a, Message, Theme, Renderer> {
    Anchored {
        slide: true,
        ..anchored(content, at, width)
    }
}

/// The room a popup keeps from the window's edges.
const EDGE: f32 = 4.0;

/// Where a popup `size` goes for a pointer at `at` in `area`.
pub fn origin(at: Point, size: Size, area: Size) -> Point {
    // A point that is no number places nothing out of the window.
    let at = Point::new(
        if at.x.is_finite() { at.x } else { 0.0 },
        if at.y.is_finite() { at.y } else { 0.0 },
    );
    let x = at.x.min(area.width - size.width - EDGE).max(0.0);
    let y = if at.y + size.height <= area.height - EDGE {
        at.y
    } else if at.y - size.height >= EDGE {
        at.y - size.height
    } else {
        (area.height - size.height - EDGE).max(0.0)
    };
    Point::new(x, y.max(0.0))
}

/// Where a popup `size` goes for a pointer at `at` in `area`, its top kept as
/// near the pointer as the window allows.
pub fn origin_sliding(at: Point, size: Size, area: Size) -> Point {
    let at = Point::new(
        if at.x.is_finite() { at.x } else { 0.0 },
        if at.y.is_finite() { at.y } else { 0.0 },
    );
    let x = at.x.min(area.width - size.width - EDGE).max(0.0);
    let y = at.y.min(area.height - size.height - EDGE).max(0.0);
    Point::new(x, y)
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Anchored<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let area = limits.max();
        let room = Size::new(self.width.min(area.width), area.height);
        let child = self.content.as_widget().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::ZERO, room),
        );
        let place = if self.slide {
            origin_sliding(self.at, child.size(), area)
        } else {
            origin(self.at, child.size(), area)
        };
        layout::Node::with_children(area, vec![child.move_to(place)])
    }

    fn operate(
        &self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget()
                .operate(&mut tree.children[0], child, renderer, operation);
        }
    }

    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        let Some(child) = layout.children().next() else {
            return event::Status::Ignored;
        };
        let status = self.content.as_widget_mut().on_event(
            &mut tree.children[0],
            event.clone(),
            child,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        // A press on the menu stays with it, never with what lies beneath.
        let pressed = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));
        if pressed && cursor.is_over(child.bounds()) {
            return event::Status::Captured;
        }
        status
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map_or_else(Default::default, |child| {
                self.content.as_widget().mouse_interaction(
                    &tree.children[0],
                    child,
                    cursor,
                    viewport,
                    renderer,
                )
            })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child,
                cursor,
                viewport,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], child, renderer, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<Anchored<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: 'a + renderer::Renderer,
{
    fn from(widget: Anchored<'a, Message, Theme, Renderer>) -> Self {
        Element::new(widget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Size = Size::new(1000.0, 700.0);

    #[test]
    fn a_menu_opens_below_the_pointer_when_it_fits() {
        let at = Point::new(300.0, 400.0);
        assert_eq!(origin(at, Size::new(200.0, 250.0), AREA), at);
    }

    #[test]
    fn a_menu_without_room_below_opens_above_the_pointer() {
        let at = Point::new(300.0, 600.0);
        let placed = origin(at, Size::new(200.0, 250.0), AREA);
        assert_eq!(placed, Point::new(300.0, 350.0));
    }

    #[test]
    fn a_sliding_menu_keeps_its_top_as_near_the_pointer_as_the_window_allows() {
        let size = Size::new(200.0, 250.0);
        assert_eq!(
            origin_sliding(Point::new(300.0, 400.0), size, AREA),
            Point::new(300.0, 400.0)
        );
        // Short of room, it moves up by the overflow only, not wholly above.
        assert_eq!(
            origin_sliding(Point::new(300.0, 600.0), size, AREA),
            Point::new(300.0, 446.0)
        );
        assert_eq!(
            origin_sliding(Point::new(10.0, 300.0), Size::new(200.0, 900.0), AREA).y,
            0.0
        );
        assert_eq!(
            origin_sliding(Point::new(f32::NAN, f32::NAN), size, AREA),
            Point::new(0.0, 0.0)
        );
    }

    #[test]
    fn a_menu_too_tall_either_way_and_one_at_the_right_edge_keep_inside() {
        let placed = origin(Point::new(950.0, 300.0), Size::new(200.0, 500.0), AREA);
        assert_eq!(placed, Point::new(796.0, 196.0));
        let huge = origin(Point::new(10.0, 300.0), Size::new(200.0, 900.0), AREA);
        assert_eq!(huge.y, 0.0);
    }
}
