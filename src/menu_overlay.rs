//! Opaque, floating dropdown menu drawn as an iced overlay (SumatraPDF/Win32 style).
//!
//! Drawn with solid quads, so it never inherits PickList's translucent menu styling, and
//! since it's an overlay it floats above the document without shifting the layout.

use iced::advanced::renderer;
use iced::advanced::text::{LineHeight, Renderer as TextRenderer, Shaping, Text};
use iced::advanced::{layout, Clipboard, Layout, Shell};
use iced::alignment::{Horizontal, Vertical};
use iced::event::{self, Event};
use iced::{mouse, Background, Color, Point, Rectangle, Size, Theme};

#[derive(Debug, Clone)]
pub enum MenuEntry<Message> {
    Item {
        label: String,
        shortcut: String,
        checked: bool,
        message: Message,
    },
    Separator,
}

impl<Message> MenuEntry<Message> {
    pub fn item(label: impl Into<String>, shortcut: impl Into<String>, message: Message) -> Self {
        MenuEntry::Item { label: label.into(), shortcut: shortcut.into(), checked: false, message }
    }

    pub fn check(label: impl Into<String>, shortcut: impl Into<String>, checked: bool, message: Message) -> Self {
        MenuEntry::Item { label: label.into(), shortcut: shortcut.into(), checked, message }
    }

    fn height(&self) -> f32 {
        match self {
            MenuEntry::Item { .. } => ITEM_HEIGHT,
            MenuEntry::Separator => SEPARATOR_HEIGHT,
        }
    }
}

const ITEM_HEIGHT: f32 = 24.0;
const SEPARATOR_HEIGHT: f32 = 9.0;
const PADDING: f32 = 4.0;
const CHECK_COLUMN: f32 = 24.0;
const COLUMN_GAP: f32 = 36.0;
const RIGHT_MARGIN: f32 = 12.0;
const MIN_WIDTH: f32 = 180.0;
const TEXT_SIZE: f32 = 13.0;

const BACKGROUND: Color = Color { r: 0.11, g: 0.11, b: 0.13, a: 1.0 };
const BORDER: Color = Color { r: 0.32, g: 0.32, b: 0.38, a: 1.0 };
const HOVER: Color = Color { r: 0.16, g: 0.36, b: 0.68, a: 1.0 };
const TEXT: Color = Color { r: 0.92, g: 0.92, b: 0.94, a: 1.0 };
const SHORTCUT_TEXT: Color = Color { r: 0.60, g: 0.60, b: 0.65, a: 1.0 };
const SEPARATOR: Color = Color { r: 0.25, g: 0.25, b: 0.30, a: 1.0 };

pub struct MenuOverlay<Message> {
    pub entries: Vec<MenuEntry<Message>>,
    pub on_close: Message,
    /// Header button of the open menu; clicking it again closes the menu.
    pub header: Rectangle,
    /// Other headers and the message that opens each, for hover switching.
    pub other_headers: Vec<(Rectangle, Message)>,
    /// Optional keyboard-selected entry index.
    pub selected_index: Option<usize>,
}

impl<Message> MenuOverlay<Message> {
    fn column_widths<R: TextRenderer>(&self, renderer: &R) -> (f32, f32) {
        let font = renderer.default_font();
        self.entries.iter().fold((0.0f32, 0.0f32), |(lw, sw), e| match e {
            MenuEntry::Item { label, shortcut, .. } => (
                lw.max(renderer.measure_width(label, TEXT_SIZE, font, Shaping::Advanced)),
                sw.max(renderer.measure_width(shortcut, TEXT_SIZE, font, Shaping::Advanced)),
            ),
            MenuEntry::Separator => (lw, sw),
        })
    }

    /// Bounds of each entry, top to bottom, inside the menu at `bounds`.
    fn entry_rects(&self, bounds: Rectangle) -> impl Iterator<Item = (Rectangle, &MenuEntry<Message>)> {
        let mut y = bounds.y + PADDING;
        self.entries.iter().map(move |e| {
            let r = Rectangle { x: bounds.x + PADDING, y, width: bounds.width - PADDING * 2.0, height: e.height() };
            y += e.height();
            (r, e)
        })
    }
}

impl<Message: Clone, R> iced::advanced::Overlay<Message, R> for MenuOverlay<Message>
where
    R: renderer::Renderer<Theme = Theme> + TextRenderer,
{
    fn layout(&self, renderer: &R, bounds: Size, position: Point) -> layout::Node {
        let (label_w, shortcut_w) = self.column_widths(renderer);
        let gap = if shortcut_w > 0.0 { COLUMN_GAP } else { 0.0 };
        let width = (PADDING * 2.0 + CHECK_COLUMN + label_w + gap + shortcut_w + RIGHT_MARGIN).max(MIN_WIDTH);
        let height = PADDING * 2.0 + self.entries.iter().map(MenuEntry::height).sum::<f32>();

        // iced hands us the anchor; we must place the node ourselves. Keep it inside the window.
        let x = position.x.min((bounds.width - width).max(0.0));
        let mut node = layout::Node::new(Size::new(width, height));
        node.move_to(Point::new(x, position.y));
        node
    }

    fn draw(&self, renderer: &mut R, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        let bounds = layout.bounds();
        let font = renderer.default_font();
        let is_light = matches!(theme, Theme::Light);

        let (bg, border, hover, text_col, shortcut_col, sep_col) = if is_light {
            (
                Color::from_rgb(0.97, 0.97, 0.98),
                Color::from_rgb(0.74, 0.74, 0.80),
                Color::from_rgb(0.18, 0.44, 0.80),
                Color::from_rgb(0.10, 0.10, 0.12),
                Color::from_rgb(0.38, 0.38, 0.44),
                Color::from_rgb(0.84, 0.84, 0.88),
            )
        } else {
            (BACKGROUND, BORDER, HOVER, TEXT, SHORTCUT_TEXT, SEPARATOR)
        };

        renderer.fill_quad(
            renderer::Quad { bounds, border_radius: 3.0.into(), border_width: 1.0, border_color: border },
            Background::Color(bg),
        );

        for (idx, (rect, entry)) in self.entry_rects(bounds).enumerate() {
            match entry {
                MenuEntry::Separator => {
                    let line = Rectangle { x: rect.x + 6.0, y: rect.center_y(), width: rect.width - 12.0, height: 1.0 };
                    renderer.fill_quad(
                        renderer::Quad { bounds: line, border_radius: 0.0.into(), border_width: 0.0, border_color: Color::TRANSPARENT },
                        Background::Color(sep_col),
                    );
                }
                MenuEntry::Item { label, shortcut, checked, .. } => {
                    let hovered = cursor.is_over(rect) || self.selected_index == Some(idx);
                    if hovered {
                        renderer.fill_quad(
                            renderer::Quad { bounds: rect, border_radius: 2.0.into(), border_width: 0.0, border_color: Color::TRANSPARENT },
                            Background::Color(hover),
                        );
                    }
                    let item_text = if hovered { Color::WHITE } else { text_col };
                    let item_shortcut = if hovered { Color::WHITE } else { shortcut_col };
                    if *checked {
                        renderer.fill_quad(
                            renderer::Quad {
                                bounds: Rectangle {
                                    x: rect.x + 8.0,
                                    y: rect.center_y() - 3.0,
                                    width: 6.0,
                                    height: 6.0,
                                },
                                border_radius: 3.0.into(),
                                border_width: 0.0,
                                border_color: Color::TRANSPARENT,
                            },
                            Background::Color(item_text),
                        );
                    }
                    let mut draw_text = |content: &str, x: f32, color: Color, align: Horizontal| {
                        renderer.fill_text(Text {
                            content,
                            bounds: Rectangle { x, y: rect.center_y(), width: rect.width, height: rect.height },
                            size: TEXT_SIZE,
                            line_height: LineHeight::default(),
                            font,
                            color,
                            horizontal_alignment: align,
                            vertical_alignment: Vertical::Center,
                            shaping: Shaping::Advanced,
                        });
                    };
                    draw_text(label, rect.x + CHECK_COLUMN, item_text, Horizontal::Left);
                    if !shortcut.is_empty() {
                        draw_text(shortcut, rect.x + rect.width - RIGHT_MARGIN + PADDING, item_shortcut, Horizontal::Right);
                    }
                }
            }
        }
    }

    fn on_event(
        &mut self,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) -> event::Status {
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((_, open)) = self.other_headers.iter().find(|(r, _)| r.contains(position)) {
                    shell.publish(open.clone());
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(pos) = cursor.position() else { return event::Status::Ignored };
                if bounds.contains(pos) {
                    let hit = self.entry_rects(bounds).find(|(r, _)| r.contains(pos)).map(|(_, e)| e.clone());
                    if let Some(MenuEntry::Item { message, .. }) = hit {
                        shell.publish(self.on_close.clone());
                        shell.publish(message);
                    }
                    return event::Status::Captured;
                }
                shell.publish(self.on_close.clone());
                // Clicking the open header just closes; any other click also reaches the UI
                // underneath (e.g. another header opens its menu, like a native menu bar).
                return if self.header.contains(pos) { event::Status::Captured } else { event::Status::Ignored };
            }
            Event::Keyboard(iced::keyboard::Event::KeyPressed { key_code: iced::keyboard::KeyCode::Escape, .. }) => {
                shell.publish(self.on_close.clone());
                return event::Status::Captured;
            }
            _ => {}
        }
        event::Status::Ignored
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &R) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) { mouse::Interaction::Pointer } else { mouse::Interaction::Idle }
    }
}
