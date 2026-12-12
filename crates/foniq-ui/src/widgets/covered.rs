//! A layer something is drawn over: its content stops seeing the pointer.
//!
//! An iced `stack` hides the pointer from the layers underneath only for the
//! wheel, so without this a view covered by an overlay would go on answering
//! the pointer passing over what lies on top.

use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{event, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

/// `content`, blind to the pointer while `hidden`. Wrapped either way, so
/// the content keeps its state when something comes over it.
pub fn covered<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    hidden: bool,
) -> Element<'a, Message> {
    Element::new(Covered {
        content: content.into(),
        hidden,
    })
}

struct Covered<'a, Message> {
    content: Element<'a, Message>,
    hidden: bool,
}

impl<Message> Covered<'_, Message> {
    fn seen(&self, cursor: mouse::Cursor) -> mouse::Cursor {
        if self.hidden {
            mouse::Cursor::Unavailable
        } else {
            cursor
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Covered<'_, Message> {
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget().layout(tree, renderer, limits)
    }

    fn operate(
        &self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget()
            .operate(tree, layout, renderer, operation);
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
        let cursor = self.seen(cursor);
        self.content.as_widget_mut().on_event(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        )
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            tree,
            layout,
            self.seen(cursor),
            viewport,
            renderer,
        )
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
        let cursor = self.seen(cursor);
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_covered_layer_sees_no_pointer() {
        let layer = |hidden| Covered::<()> {
            content: iced::widget::Space::new(10, 10).into(),
            hidden,
        };
        let over = mouse::Cursor::Available(iced::Point::new(1.0, 1.0));
        assert_eq!(layer(false).seen(over), over);
        assert_eq!(layer(true).seen(over), mouse::Cursor::Unavailable);
    }
}
