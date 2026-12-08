//! A menu that hangs off the control that opened it.
//!
//! iced has no dropdown that takes arbitrary rows: `pick_list` gives its one
//! selection fill to whatever the pointer is over (see `control::option_row`),
//! and `float` still occupies its place in the layout. This draws the menu as
//! an overlay, so it sits over the rows below rather than pushing them down.

use crate::Message;
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{keyboard, Element, Event, Length, Point, Rectangle, Size, Vector};

/// Between the anchor's edge and the menu's.
const GAP: f32 = 4.0;

/// `menu` is drawn under `anchor`, right edges aligned, or above it when the
/// window has no room below. `open` false is a menu fading out: still drawn,
/// but clicks go through it.
pub(crate) fn anchored<'a>(
    anchor: impl Into<Element<'a, Message>>,
    menu: Option<Element<'a, Message>>,
    open: bool,
    on_dismiss: Message,
) -> Element<'a, Message> {
    Element::new(Anchored {
        anchor: anchor.into(),
        menu,
        open,
        on_dismiss,
    })
}

struct Anchored<'a> {
    anchor: Element<'a, Message>,
    menu: Option<Element<'a, Message>>,
    open: bool,
    on_dismiss: Message,
}

impl Anchored<'_> {
    fn elements(&self) -> Vec<&Element<'_, Message>> {
        std::iter::once(&self.anchor).chain(&self.menu).collect()
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Anchored<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }
    fn children(&self) -> Vec<Tree> {
        self.elements().into_iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.elements());
    }
    fn size(&self) -> Size<Length> {
        self.anchor.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.anchor
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.anchor.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.anchor.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.anchor
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.anchor.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let menu = self.menu.as_mut()?;
        Some(overlay::Element::new(Box::new(Menu {
            menu,
            tree: &mut tree.children[1],
            anchor: layout.bounds() + translation,
            open: self.open,
            on_dismiss: self.on_dismiss.clone(),
        })))
    }
}

struct Menu<'a, 'b> {
    menu: &'a mut Element<'b, Message>,
    tree: &'a mut Tree,
    anchor: Rectangle,
    open: bool,
    on_dismiss: Message,
}

impl overlay::Overlay<Message, iced::Theme, iced::Renderer> for Menu<'_, '_> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let node = self.menu.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        let size = node.size();
        let below = self.anchor.y + self.anchor.height + GAP;
        let y = if below + size.height <= bounds.height {
            below
        } else {
            (self.anchor.y - GAP - size.height).max(0.0)
        };
        let x = (self.anchor.x + self.anchor.width - size.width).max(0.0);
        node.move_to(Point::new(x, y))
    }
    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.menu.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }
    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        if !self.open {
            return;
        }
        self.menu.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &layout.bounds(),
        );
        // Not captured, so the click that closes the menu still lands on
        // whatever it was aimed at. The anchor is left out because it toggles
        // the menu itself, and closing here as well would reopen it.
        let outside = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(_)) | Event::Touch(_)
        ) && !cursor.is_over(layout.bounds())
            && !cursor.is_over(self.anchor);
        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
        );
        if outside || escape {
            shell.publish(self.on_dismiss.clone());
        }
    }
    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        // Anything but `None` tells iced the pointer is on the overlay, which
        // is what keeps the row underneath from lighting up through the menu.
        if !self.open || !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        match self.menu.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &layout.bounds(),
            renderer,
        ) {
            mouse::Interaction::None => mouse::Interaction::Idle,
            interaction => interaction,
        }
    }
}
