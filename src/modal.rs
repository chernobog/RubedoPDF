//! Generic modal: draws `content` centered above `base` as an overlay with a dimmed backdrop.
//! Unlike pushing a dialog into a column, this never shifts the underlying layout.
//! Pattern follows iced 0.10's `examples/modal`.

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::event::{self, Event};
use iced::mouse;
use iced::{Alignment, Background, Color, Element, Length, Point, Rectangle, Size, Theme};

type Renderer = iced::Renderer;

pub struct Modal<'a, Message> {
    base: Element<'a, Message, Renderer>,
    content: Element<'a, Message, Renderer>,
    /// Published when the user clicks the backdrop.
    on_blur: Option<Message>,
}

impl<'a, Message> Modal<'a, Message> {
    pub fn new(base: impl Into<Element<'a, Message, Renderer>>, content: impl Into<Element<'a, Message, Renderer>>) -> Self {
        Self { base: base.into(), content: content.into(), on_blur: None }
    }

    pub fn on_blur(mut self, message: Message) -> Self {
        self.on_blur = Some(message);
        self
    }
}

impl<'a, Message: Clone> Widget<Message, Renderer> for Modal<'a, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.base), Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.base, &self.content]);
    }

    fn width(&self) -> Length {
        self.base.as_widget().width()
    }

    fn height(&self) -> Length {
        self.base.as_widget().height()
    }

    fn layout(&self, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.base.as_widget().layout(renderer, limits)
    }

    fn on_event(
        &mut self,
        state: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        self.base.as_widget_mut().on_event(&mut state.children[0], event, layout, cursor, renderer, clipboard, shell, viewport)
    }

    fn draw(
        &self,
        state: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.base.as_widget().draw(&state.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        state: &'b mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
    ) -> Option<overlay::Element<'b, Message, Renderer>> {
        Some(overlay::Element::new(
            layout.position(),
            Box::new(ModalOverlay {
                content: &mut self.content,
                tree: &mut state.children[1],
                size: layout.bounds().size(),
                on_blur: self.on_blur.clone(),
            }),
        ))
    }

    fn mouse_interaction(
        &self,
        state: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.base.as_widget().mouse_interaction(&state.children[0], layout, cursor, viewport, renderer)
    }

    fn operate(&self, state: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation<Message>) {
        self.base.as_widget().operate(&mut state.children[0], layout, renderer, operation);
    }
}

struct ModalOverlay<'a, 'b, Message> {
    content: &'b mut Element<'a, Message, Renderer>,
    tree: &'b mut Tree,
    size: Size,
    on_blur: Option<Message>,
}

impl<'a, 'b, Message: Clone> overlay::Overlay<Message, Renderer> for ModalOverlay<'a, 'b, Message> {
    fn layout(&self, renderer: &Renderer, _bounds: Size, position: Point) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, self.size).width(Length::Fill).height(Length::Fill);
        let mut child = self.content.as_widget().layout(renderer, &limits);
        child.align(Alignment::Center, Alignment::Center, limits.max());
        let mut node = layout::Node::with_children(self.size, vec![child]);
        node.move_to(position);
        node
    }

    fn on_event(
        &mut self,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) -> event::Status {
        let Some(child) = layout.children().next() else {
            return event::Status::Ignored;
        };
        let content_bounds = child.bounds();
        if let Some(message) = self.on_blur.as_ref() {
            if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = &event {
                if !cursor.is_over(content_bounds) {
                    shell.publish(message.clone());
                    return event::Status::Captured;
                }
            }
        }
        self.content.as_widget_mut().on_event(
            self.tree,
            event,
            child,
            cursor,
            renderer,
            clipboard,
            shell,
            &layout.bounds(),
        )
    }

    fn draw(&self, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        use iced::advanced::Renderer as _;
        renderer.fill_quad(
            renderer::Quad { bounds: layout.bounds(), border_radius: 0.0.into(), border_width: 0.0, border_color: Color::TRANSPARENT },
            Background::Color(Color { a: 0.55, ..Color::BLACK }),
        );
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(self.tree, renderer, theme, style, child, cursor, &layout.bounds());
        }
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation<Message>) {
        // Lets text_input::focus reach inputs inside the dialog (e.g. the command palette).
        if let Some(child) = layout.children().next() {
            self.content.as_widget().operate(self.tree, child, renderer, operation);
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        match layout.children().next() {
            Some(child) => self.content.as_widget().mouse_interaction(self.tree, child, cursor, viewport, renderer),
            None => mouse::Interaction::Idle,
        }
    }

    fn overlay<'c>(&'c mut self, layout: Layout<'_>, renderer: &Renderer) -> Option<overlay::Element<'c, Message, Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(self.tree, child, renderer)
    }
}

impl<'a, Message: Clone + 'a> From<Modal<'a, Message>> for Element<'a, Message, Renderer> {
    fn from(modal: Modal<'a, Message>) -> Self {
        Element::new(modal)
    }
}
