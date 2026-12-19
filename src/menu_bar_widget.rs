//! Wraps the menu bar and attaches the dropdown overlay under the open header.
//!
//! Header positions are read from the real layout (container -> row -> header buttons),
//! so menus line up with their titles regardless of font metrics.

use crate::menu_overlay::{MenuEntry, MenuOverlay};
use iced::advanced::layout;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget};
use iced::mouse;
use iced::{Element, Event, Length, Point, Rectangle, Size, Theme, Vector};

pub struct MenuBarWidget<'a, Message> {
    bar: Element<'a, Message, Theme, iced::Renderer>,
    /// Message that opens each header, in left-to-right order (must match the bar's first buttons).
    open_messages: Vec<Message>,
    /// Index of the open header and its entries.
    open: Option<(usize, Vec<MenuEntry<Message>>)>,
    selected_index: Option<usize>,
    on_close: Message,
}

impl<'a, Message: Clone + 'static> MenuBarWidget<'a, Message> {
    pub fn new(
        bar: impl Into<Element<'a, Message, Theme, iced::Renderer>>,
        open_messages: Vec<Message>,
        open: Option<(usize, Vec<MenuEntry<Message>>)>,
        selected_index: Option<usize>,
        on_close: Message,
    ) -> Self {
        Self {
            bar: bar.into(),
            open_messages,
            open,
            selected_index,
            on_close,
        }
    }
}

impl<'a, Message: Clone + 'static> Widget<Message, Theme, iced::Renderer>
    for MenuBarWidget<'a, Message>
{
    fn size(&self) -> Size<Length> {
        self.bar.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.bar
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        state: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.bar.as_widget().draw(
            &state.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.bar)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.bar));
    }

    fn operate(
        &mut self,
        state: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.bar
            .as_widget_mut()
            .operate(&mut state.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        state: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.bar.as_widget_mut().update(
            &mut state.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        state: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.bar.as_widget().mouse_interaction(
            &state.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        _state: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        // Note: iced may call this several times per frame, so clone rather than take().
        let (open_idx, entries) = self.open.as_ref()?;
        let bar = layout.bounds();
        let row = layout.children().next()?;
        let headers: Vec<Rectangle> = row
            .children()
            .take(self.open_messages.len())
            .map(|l| l.bounds())
            .collect();
        let header = *headers.get(*open_idx)?;
        let other_headers = headers
            .iter()
            .zip(&self.open_messages)
            .enumerate()
            .filter(|(i, _)| i != open_idx)
            .map(|(_, (r, m))| (*r, m.clone()))
            .collect();

        Some(overlay::Element::new(Box::new(MenuOverlay {
            position: Point::new(header.x, bar.y + bar.height) + translation,
            entries: entries.clone(),
            on_close: self.on_close.clone(),
            header,
            other_headers,
            selected_index: self.selected_index,
            on_right_click: None,
        })))
    }
}

impl<'a, Message: Clone + 'static> From<MenuBarWidget<'a, Message>>
    for Element<'a, Message, Theme, iced::Renderer>
{
    fn from(widget: MenuBarWidget<'a, Message>) -> Self {
        Element::new(widget)
    }
}

/// Hosts an optional right-click context menu overlay over any base element.
pub struct ContextMenuHost<'a, Message> {
    base: Element<'a, Message, Theme, iced::Renderer>,
    open: Option<(Point, Vec<MenuEntry<Message>>)>,
    on_close: Message,
    on_reopen: fn(Point) -> Message,
}

impl<'a, Message: Clone + 'static> ContextMenuHost<'a, Message> {
    pub fn new(
        base: impl Into<Element<'a, Message, Theme, iced::Renderer>>,
        open: Option<(Point, Vec<MenuEntry<Message>>)>,
        on_close: Message,
        on_reopen: fn(Point) -> Message,
    ) -> Self {
        Self {
            base: base.into(),
            open,
            on_close,
            on_reopen,
        }
    }
}

impl<'a, Message: Clone + 'static> Widget<Message, Theme, iced::Renderer>
    for ContextMenuHost<'a, Message>
{
    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.base
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        state: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.base.as_widget().draw(
            &state.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.base)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.base));
    }

    fn operate(
        &mut self,
        state: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.base
            .as_widget_mut()
            .operate(&mut state.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        state: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.base.as_widget_mut().update(
            &mut state.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        state: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.base
            .as_widget()
            .mouse_interaction(&state.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        state: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        if let Some((pos, ref entries)) = self.open {
            return Some(overlay::Element::new(Box::new(MenuOverlay {
                position: pos + translation,
                entries: entries.clone(),
                on_close: self.on_close.clone(),
                header: Rectangle::default(),
                other_headers: Vec::new(),
                selected_index: None,
                on_right_click: Some(self.on_reopen),
            })));
        }
        self.base
            .as_widget_mut()
            .overlay(&mut state.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'static> From<ContextMenuHost<'a, Message>>
    for Element<'a, Message, Theme, iced::Renderer>
{
    fn from(widget: ContextMenuHost<'a, Message>) -> Self {
        Element::new(widget)
    }
}
