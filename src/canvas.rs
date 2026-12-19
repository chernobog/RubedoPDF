use crate::layout::ViewMode;
use crate::pdf_backend::{
    apply_sepia_tint_rgba, invert_lightness_rgba, PageLinkTarget, PdfDocumentBackend,
};
use iced::advanced::layout as iced_layout;
use iced::advanced::renderer::{self as iced_renderer, Quad, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget};
use iced::mouse;
use iced::widget::operation;
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::{column, container, image, row, scrollable, Id, Space};
use iced::{Alignment, Background, Border, Color, Element, Event, Length, Point, Rectangle, Shadow, Size, Task, Theme};
use pdfium_render::prelude::PdfPageRenderRotation;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// Padding around the whole page column inside the scroll area.
const OUTER_PADDING: f32 = 20.0;
/// Each page sits in a 1px bordered container.
const PAGE_BORDER: f32 = 2.0;
/// Rows on each side of the current row that get rasterized in continuous mode.
const RENDER_WINDOW_ROWS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageRotation {
    None,
    Degrees90,
    Degrees180,
    Degrees270,
}

impl PageRotation {
    pub fn to_pdfium(self) -> PdfPageRenderRotation {
        match self {
            PageRotation::None => PdfPageRenderRotation::None,
            PageRotation::Degrees90 => PdfPageRenderRotation::Degrees90,
            PageRotation::Degrees180 => PdfPageRenderRotation::Degrees180,
            PageRotation::Degrees270 => PdfPageRenderRotation::Degrees270,
        }
    }

    pub fn to_degrees(self) -> i32 {
        match self {
            PageRotation::None => 0,
            PageRotation::Degrees90 => 90,
            PageRotation::Degrees180 => 180,
            PageRotation::Degrees270 => 270,
        }
    }

    pub fn from_degrees(d: i32) -> Self {
        match d.rem_euclid(360) {
            90 => PageRotation::Degrees90,
            180 => PageRotation::Degrees180,
            270 => PageRotation::Degrees270,
            _ => PageRotation::None,
        }
    }

    fn is_sideways(self) -> bool {
        matches!(self, PageRotation::Degrees90 | PageRotation::Degrees270)
    }
}

pub struct RenderedPage {
    pub image_handle: image::Handle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HighlightRect {
    pub page: usize,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub has_note: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSelection {
    pub page: usize,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

#[derive(Debug, Clone)]
pub enum CanvasMessage {
    /// Absolute horizontal and vertical scroll offsets reported by the page scroll area.
    Scrolled(f32, f32),
    /// Window-space cursor drag delta `(dx, dy)` for hand-tool panning.
    PanDelta(f32, f32),
    /// Normalized `(u, v)` click coordinates inside `page` for link activation.
    PageClicked { page: usize, u: f32, v: f32 },
    /// Drag-box text selection updated or cleared.
    SelectionUpdated(Option<PageSelection>),
    /// Middle-click tap toggled Pan <-> Text Select mode.
    ToggleTextSelectMode,
    /// Right-click tap (without drag) requested a context menu at `(x, y)`.
    ContextMenuRequested(f32, f32),
    /// Double-click in Text Select mode requested word selection at `(u, v)`.
    WordSelectAt { page: usize, u: f32, v: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomMode {
    Custom,
    FitWidth,
    FitPage,
}

pub struct DocumentCanvas {
    backend: Option<Arc<PdfDocumentBackend>>,
    pub page_sizes: Vec<(f32, f32)>,
    pub scale: f32,
    zoom_mode: ZoomMode,
    view_mode: ViewMode,
    continuous: bool,
    pub page_spacing: f32,
    search_query: Option<String>,
    pub rotation: PageRotation,
    invert_lightness: bool,
    sepia_tint: bool,
    cache: RefCell<HashMap<usize, Arc<RenderedPage>>>,
    scroll_id: Id,
    scroll_x: Cell<f32>,
    scroll_y: Cell<f32>,
    selection: Option<PageSelection>,
    selection_rects: Vec<(f32, f32, f32, f32)>,
    selection_text: Option<String>,
}

impl DocumentCanvas {
    pub fn new(spacing: f32) -> Self {
        Self {
            backend: None,
            page_sizes: Vec::new(),
            scale: 1.0,
            zoom_mode: ZoomMode::Custom,
            view_mode: ViewMode::Single,
            continuous: true,
            page_spacing: spacing,
            search_query: None,
            rotation: PageRotation::None,
            invert_lightness: false,
            sepia_tint: false,
            cache: RefCell::new(HashMap::new()),
            scroll_id: Id::unique(),
            scroll_x: Cell::new(0.0),
            scroll_y: Cell::new(0.0),
            selection: None,
            selection_rects: Vec::new(),
            selection_text: None,
        }
    }

    pub fn load_document(&mut self, backend: Arc<PdfDocumentBackend>) {
        self.page_sizes = (0..backend.page_count())
            .map(|i| backend.page_info(i).map(|p| (p.width, p.height)).unwrap_or((612.0, 792.0)))
            .collect();
        self.backend = Some(backend);
        self.rotation = PageRotation::None;
        self.selection = None;
        self.invalidate();
    }

    /// Reloads a modified PDF on disk while preserving zoom, rotation, view mode, and search.
    pub fn reload_document(&mut self, backend: Arc<PdfDocumentBackend>) {
        self.page_sizes = (0..backend.page_count())
            .map(|i| backend.page_info(i).map(|p| (p.width, p.height)).unwrap_or((612.0, 792.0)))
            .collect();
        self.backend = Some(backend);
        self.selection = None;
        self.invalidate();
    }

    fn invalidate(&self) {
        self.cache.borrow_mut().clear();
    }

    pub fn page_count(&self) -> usize {
        self.page_sizes.len()
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn view_mode(&self) -> ViewMode {
        self.view_mode
    }

    pub fn set_view_mode(&mut self, mode: ViewMode) {
        self.view_mode = mode;
    }

    pub fn is_continuous(&self) -> bool {
        self.continuous
    }

    pub fn set_continuous(&mut self, continuous: bool) {
        self.continuous = continuous;
    }

    pub fn zoom_mode(&self) -> ZoomMode {
        self.zoom_mode
    }

    pub fn set_zoom(&mut self, scale: f32) {
        self.zoom_mode = ZoomMode::Custom;
        self.scale = scale.clamp(0.1, 10.0);
        self.invalidate();
    }

    pub fn zoom_in(&mut self) {
        self.set_zoom(self.scale * 1.2);
    }

    pub fn zoom_out(&mut self) {
        self.set_zoom(self.scale / 1.2);
    }

    pub fn refresh_render_cache(&mut self) {
        self.invalidate();
    }

    fn compute_fit_width_scale(&self, current_page: usize, viewport_width: f32) -> Option<f32> {
        if self.page_sizes.is_empty() {
            return None;
        }
        let row = self.view_mode.row_of(current_page.min(self.page_count() - 1));
        let pages = self.row_pages(row);
        let count = pages.len();
        let page_w_sum: f32 = pages.map(|p| self.unscaled_display_size(p).0).sum();
        if page_w_sum <= 0.0 {
            return None;
        }
        let chrome = OUTER_PADDING * 2.0
            + PAGE_BORDER * (count as f32)
            + self.page_spacing * (count.saturating_sub(1) as f32);
        let available_w = (viewport_width - chrome).max(100.0);
        Some((available_w / page_w_sum).clamp(0.1, 10.0))
    }

    fn compute_fit_page_scale(
        &self,
        current_page: usize,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Option<f32> {
        if self.page_sizes.is_empty() {
            return None;
        }
        let row = self.view_mode.row_of(current_page.min(self.page_count() - 1));
        let pages = self.row_pages(row);
        let count = pages.len();
        let page_w_sum: f32 = pages.map(|p| self.unscaled_display_size(p).0).sum();
        let max_h: f32 = self
            .row_pages(row)
            .map(|p| self.unscaled_display_size(p).1)
            .fold(0.0, f32::max);
        if page_w_sum <= 0.0 || max_h <= 0.0 {
            return None;
        }
        let chrome = OUTER_PADDING * 2.0
            + PAGE_BORDER * (count as f32)
            + self.page_spacing * (count.saturating_sub(1) as f32);
        let available_w = (viewport_width - chrome).max(100.0);
        let available_h = (viewport_height - OUTER_PADDING * 2.0 - PAGE_BORDER).max(100.0);
        let scale_x = available_w / page_w_sum;
        let scale_y = available_h / max_h;
        Some(scale_x.min(scale_y).clamp(0.1, 10.0))
    }

    /// Fits the current row's pages to `viewport_width`.
    pub fn fit_width(&mut self, current_page: usize, viewport_width: f32) {
        let Some(new_scale) = self.compute_fit_width_scale(current_page, viewport_width) else {
            return;
        };
        self.zoom_mode = ZoomMode::FitWidth;
        if (new_scale - self.scale).abs() > 0.002 {
            self.scale = new_scale;
            self.invalidate();
        }
    }

    /// Fits the current row's pages entirely inside `(viewport_width, viewport_height)`.
    pub fn fit_page(&mut self, current_page: usize, viewport_width: f32, viewport_height: f32) {
        let Some(new_scale) =
            self.compute_fit_page_scale(current_page, viewport_width, viewport_height)
        else {
            return;
        };
        self.zoom_mode = ZoomMode::FitPage;
        if (new_scale - self.scale).abs() > 0.002 {
            self.scale = new_scale;
            self.invalidate();
        }
    }

    /// Re-applies the active sticky fit mode (`FitWidth` or `FitPage`) for the given viewport,
    /// immediately invalidating the render cache if the scale changed.
    pub fn apply_fit_mode(&mut self, current_page: usize, viewport_w: f32, viewport_h: f32) -> bool {
        let prev = self.scale;
        match self.zoom_mode {
            ZoomMode::FitWidth => self.fit_width(current_page, viewport_w),
            ZoomMode::FitPage => self.fit_page(current_page, viewport_w, viewport_h),
            ZoomMode::Custom => return false,
        }
        (self.scale - prev).abs() > 0.002
    }

    /// Updates `self.scale` for the active sticky fit mode WITHOUT clearing the render cache,
    /// allowing the GPU to smoothly scale cached textures during live window resizing.
    pub fn apply_fit_mode_live(
        &mut self,
        current_page: usize,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let target = match self.zoom_mode {
            ZoomMode::FitWidth => self.compute_fit_width_scale(current_page, viewport_w),
            ZoomMode::FitPage => self.compute_fit_page_scale(current_page, viewport_w, viewport_h),
            ZoomMode::Custom => return false,
        };
        if let Some(new_scale) = target {
            if (new_scale - self.scale).abs() > 0.002 {
                self.scale = new_scale;
                return true;
            }
        }
        false
    }

    pub fn set_search_query(&mut self, query: Option<String>) {
        if self.search_query != query {
            self.search_query = query;
            self.invalidate();
        }
    }

    pub fn set_invert_lightness(&mut self, on: bool) {
        if self.invert_lightness != on {
            self.invert_lightness = on;
            self.invalidate();
        }
    }

    pub fn set_sepia_tint(&mut self, on: bool) {
        if self.sepia_tint != on {
            self.sepia_tint = on;
            self.invalidate();
        }
    }

    pub fn set_rotation(&mut self, rotation: PageRotation) {
        self.rotation = rotation;
        self.invalidate();
    }

    pub fn rotate_right(&mut self) {
        self.set_rotation(PageRotation::from_degrees(self.rotation.to_degrees() + 90));
    }

    pub fn rotate_left(&mut self) {
        self.set_rotation(PageRotation::from_degrees(self.rotation.to_degrees() - 90));
    }

    /// Looks up a clickable link at normalized `(u, v)` display coordinates on `page`.
    pub fn link_at_uv(&self, page: usize, u: f32, v: f32) -> Option<PageLinkTarget> {
        let (pdf_w, pdf_h) = *self.page_sizes.get(page)?;
        let (pdf_x, pdf_y) = display_uv_to_pdf_point(u, v, pdf_w, pdf_h, self.rotation);
        self.backend.as_ref()?.link_at_point(page, pdf_x, pdf_y)
    }

    pub fn set_selection(&mut self, sel: Option<PageSelection>) {
        self.selection_rects.clear();
        self.selection_text = None;
        let Some(mut s) = sel else {
            self.selection = None;
            return;
        };
        if let (Some(&(pdf_w, pdf_h)), Some(backend)) =
            (self.page_sizes.get(s.page), self.backend.as_ref())
        {
            let (x0, y0) = display_uv_to_pdf_point(s.u0, s.v0, pdf_w, pdf_h, self.rotation);
            let (x1, y1) = display_uv_to_pdf_point(s.u1, s.v1, pdf_w, pdf_h, self.rotation);
            if let Some((text, pdf_rects)) =
                backend.select_text_between_points(s.page, x0, y0, x1, y1)
            {
                self.selection_rects = pdf_rects
                    .into_iter()
                    .map(|(rx0, ry0, rx1, ry1)| {
                        pdf_rect_to_display_uv(rx0, ry0, rx1, ry1, pdf_w, pdf_h, self.rotation)
                    })
                    .collect();
                self.selection_text = (!text.trim().is_empty()).then_some(text);
                if let Some((u0, v0, u1, v1)) = self.selection_rects.iter().copied().reduce(
                    |(au0, av0, au1, av1), (bu0, bv0, bu1, bv1)| {
                        (au0.min(bu0), av0.min(bv0), au1.max(bu1), av1.max(bv1))
                    },
                ) {
                    s.u0 = u0;
                    s.v0 = v0;
                    s.u1 = u1;
                    s.v1 = v1;
                }
                self.selection = Some(s);
                return;
            }
            self.selection = None;
            return;
        }
        self.selection = Some(s);
    }

    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub fn current_selection(&self) -> Option<PageSelection> {
        self.selection
    }

    pub fn select_all_on_page(&mut self, page: usize) {
        if page >= self.page_sizes.len() {
            return;
        }
        self.selection_rects.clear();
        self.selection_text = None;
        if let (Some(&(pdf_w, pdf_h)), Some(backend)) =
            (self.page_sizes.get(page), self.backend.as_ref())
        {
            if let Some((text, pdf_rects)) = backend.select_all_text_rects(page) {
                self.selection_rects = pdf_rects
                    .into_iter()
                    .map(|(rx0, ry0, rx1, ry1)| {
                        pdf_rect_to_display_uv(rx0, ry0, rx1, ry1, pdf_w, pdf_h, self.rotation)
                    })
                    .collect();
                self.selection_text = (!text.trim().is_empty()).then_some(text);
            }
        }
        self.selection = Some(PageSelection {
            page,
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 1.0,
        });
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection_text.clone()
    }

    pub fn select_word_at_uv(&mut self, page: usize, u: f32, v: f32) {
        self.selection_rects.clear();
        self.selection_text = None;
        self.selection = None;
        let (Some(&(pdf_w, pdf_h)), Some(backend)) =
            (self.page_sizes.get(page), self.backend.as_ref())
        else {
            return;
        };
        let (x, y) = display_uv_to_pdf_point(u, v, pdf_w, pdf_h, self.rotation);
        if let Some((text, pdf_rects)) = backend.select_word_at_point(page, x, y) {
            self.selection_rects = pdf_rects
                .into_iter()
                .map(|(rx0, ry0, rx1, ry1)| {
                    pdf_rect_to_display_uv(rx0, ry0, rx1, ry1, pdf_w, pdf_h, self.rotation)
                })
                .collect();
            self.selection_text = (!text.trim().is_empty()).then_some(text);
            if let Some((u0, v0, u1, v1)) = self.selection_rects.iter().copied().reduce(
                |(au0, av0, au1, av1), (bu0, bv0, bu1, bv1)| {
                    (au0.min(bu0), av0.min(bv0), au1.max(bu1), av1.max(bv1))
                },
            ) {
                self.selection = Some(PageSelection { page, u0, v0, u1, v1 });
            }
        }
    }

    // ---- Geometry ---------------------------------------------------------------

    /// Unscaled on-screen size of a page after rotation.
    fn unscaled_display_size(&self, page: usize) -> (f32, f32) {
        let (w, h) = self.page_sizes[page];
        if self.rotation.is_sideways() { (h, w) } else { (w, h) }
    }

    /// On-screen size of a page after zoom and rotation.
    fn display_size(&self, page: usize) -> (f32, f32) {
        let (w, h) = self.unscaled_display_size(page);
        (w * self.scale, h * self.scale)
    }

    fn row_count(&self) -> usize {
        self.view_mode.row_count(self.page_count())
    }

    fn row_pages(&self, row: usize) -> Range<usize> {
        self.view_mode.pages_in_row(row, self.page_count())
    }

    fn row_height(&self, row: usize) -> f32 {
        self.row_pages(row)
            .map(|p| self.display_size(p).1 + PAGE_BORDER)
            .fold(0.0, f32::max)
    }

    fn row_width(&self, row: usize) -> f32 {
        let pages = self.row_pages(row);
        let count = pages.len();
        let pages_w: f32 = pages.map(|p| self.display_size(p).0 + PAGE_BORDER).sum();
        pages_w + self.page_spacing * (count.saturating_sub(1) as f32)
    }

    fn content_width(&self, rows: Range<usize>, viewport_width: f32) -> f32 {
        let max_w = rows.map(|r| self.row_width(r)).fold(0.0, f32::max);
        (max_w + OUTER_PADDING * 2.0).max(viewport_width.max(1.0))
    }

    /// Vertical scroll offset at which `row` starts in continuous mode.
    fn row_offset(&self, row: usize) -> f32 {
        OUTER_PADDING + (0..row).map(|r| self.row_height(r) + self.page_spacing).sum::<f32>()
    }

    /// Records the latest absolute scroll offset reported by `scrollable`.
    pub fn set_scroll_offset(&mut self, x: f32, y: f32) {
        self.scroll_x.set(x.max(0.0));
        self.scroll_y.set(y.max(0.0));
    }

    pub fn scroll_y(&self) -> f32 {
        self.scroll_y.get()
    }

    /// Pans the viewport by a cursor drag delta `(dx, dy)` in logical pixels, clamped to content bounds.
    pub fn pan_by(
        &mut self,
        current_page: usize,
        dx: f32,
        dy: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Task<CanvasMessage> {
        let rows = if self.continuous {
            0..self.row_count()
        } else {
            let r = self
                .view_mode
                .row_of(current_page.min(self.page_count().saturating_sub(1)));
            r..r + 1
        };
        let content_w = self.content_width(rows.clone(), viewport_w);
        let content_h = OUTER_PADDING * 2.0
            + rows.clone().map(|r| self.row_height(r)).sum::<f32>()
            + self.page_spacing * (rows.len().saturating_sub(1) as f32);
        let max_x = (content_w - viewport_w).max(0.0);
        let max_y = (content_h - viewport_h).max(0.0);

        let new_x = (self.scroll_x.get() - dx).clamp(0.0, max_x);
        let new_y = (self.scroll_y.get() - dy).clamp(0.0, max_y);
        self.scroll_x.set(new_x);
        self.scroll_y.set(new_y);
        operation::scroll_to(
            self.scroll_id.clone(),
            AbsoluteOffset { x: new_x, y: new_y },
        )
    }

    /// Scroll command that brings `page` to the top of the viewport (continuous mode only).
    pub fn scroll_to_page(&self, page: usize) -> Task<CanvasMessage> {
        if !self.continuous || page >= self.page_count() {
            return Task::none();
        }
        let y = (self.row_offset(self.view_mode.row_of(page)) - OUTER_PADDING).max(0.0);
        self.scroll_x.set(0.0);
        self.scroll_y.set(y);
        operation::scroll_to(self.scroll_id.clone(), AbsoluteOffset { x: 0.0, y })
    }

    /// Page whose row is at the top of the viewport for a given scroll offset.
    pub fn page_at_offset(&self, y: f32) -> usize {
        let mut top = OUTER_PADDING;
        let rows = self.row_count();
        for r in 0..rows {
            let bottom = top + self.row_height(r) + self.page_spacing;
            // Switch to the next row once less than a third of this one remains visible.
            if y + (bottom - top) / 3.0 < bottom {
                return self.row_pages(r).start;
            }
            top = bottom;
        }
        self.page_count().saturating_sub(1)
    }

    /// Page that "next page" navigation should land on (moves by whole rows).
    pub fn next_page(&self, current: usize) -> usize {
        let row = self.view_mode.row_of(current) + 1;
        if row < self.row_count() {
            self.view_mode.first_page_of_row(row, self.page_count())
        } else {
            current
        }
    }

    pub fn prev_page(&self, current: usize) -> usize {
        match self.view_mode.row_of(current) {
            0 => 0,
            row => self.view_mode.first_page_of_row(row - 1, self.page_count()),
        }
    }

    // ---- Rendering ----------------------------------------------------------------

    fn rendered_page(&self, page: usize) -> Option<Arc<RenderedPage>> {
        if let Some(cached) = self.cache.borrow().get(&page) {
            return Some(cached.clone());
        }
        let backend = self.backend.as_ref()?;
        let (w, h, mut rgba) = backend.render_page_with_highlights_and_rotation(
            page,
            self.scale,
            self.search_query.as_deref(),
            self.rotation.to_pdfium(),
        )?;
        if self.invert_lightness {
            invert_lightness_rgba(&mut rgba);
        } else if self.sepia_tint {
            apply_sepia_tint_rgba(&mut rgba);
        }
        let rendered = Arc::new(RenderedPage {
            image_handle: image::Handle::from_rgba(w, h, rgba),
        });
        self.cache.borrow_mut().insert(page, rendered.clone());
        Some(rendered)
    }

    fn page_element(
        &self,
        page: usize,
        render: bool,
        text_select_active: bool,
        highlights: &[HighlightRect],
    ) -> Element<'_, CanvasMessage> {
        let (w, h) = self.display_size(page);
        let sel_rects: Vec<(f32, f32, f32, f32)> = if self.selection.is_some_and(|s| s.page == page) {
            self.selection_rects.clone()
        } else {
            Vec::new()
        };
        let page_highlights: Vec<HighlightRect> = highlights
            .iter()
            .copied()
            .filter(|hl| hl.page == page)
            .collect();
        let content: Element<'_, CanvasMessage> = match render.then(|| self.rendered_page(page)).flatten() {
            // Size the image from the computed geometry (not the bitmap) so scroll offsets stay exact.
            Some(r) => Element::new(PageClickArea::new(
                page,
                text_select_active,
                sel_rects,
                page_highlights,
                image(r.image_handle.clone())
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(h))
                    .content_fit(iced::ContentFit::Fill),
            )),
            None => Space::new().width(Length::Fixed(w)).height(Length::Fixed(h)).into(),
        };
        container(content).padding(1).style(container::bordered_box).into()
    }

    fn row_element(
        &self,
        row: usize,
        render: bool,
        text_select_active: bool,
        highlights: &[HighlightRect],
    ) -> Element<'_, CanvasMessage> {
        let mut r = row![].spacing(self.page_spacing).align_y(Alignment::Center);
        for p in self.row_pages(row) {
            r = r.push(self.page_element(p, render, text_select_active, highlights));
        }
        r.into()
    }

    /// Builds the scrollable document view around `current_page`.
    pub fn view(
        &self,
        current_page: usize,
        viewport_width: f32,
        text_select_active: bool,
        highlights: &[HighlightRect],
    ) -> Element<'_, CanvasMessage> {
        if self.backend.is_none() || self.page_sizes.is_empty() {
            return container(iced::widget::text("No Document Loaded"))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into();
        }

        let current_row = self.view_mode.row_of(current_page.min(self.page_count() - 1));
        let window = if self.continuous {
            current_row.saturating_sub(RENDER_WINDOW_ROWS)..(current_row + RENDER_WINDOW_ROWS + 1)
        } else {
            current_row..current_row + 1
        };

        // Drop textures for pages far from the viewport so memory stays bounded on long documents.
        {
            let keep: Vec<usize> = window.clone().flat_map(|r| self.row_pages(r)).collect();
            self.cache.borrow_mut().retain(|p, _| keep.contains(p));
        }

        let rows = if self.continuous { 0..self.row_count() } else { window.clone() };
        let content_w = self.content_width(rows.clone(), viewport_width);
        let mut pages = column![].spacing(self.page_spacing).align_x(Alignment::Center);
        for r in rows {
            pages = pages.push(self.row_element(r, window.contains(&r), text_select_active, highlights));
        }

        let content = container(pages)
            .width(Length::Fixed(content_w))
            .center_x(Length::Fixed(content_w))
            .padding(OUTER_PADDING as u16);
        let pannable: Element<'_, CanvasMessage> =
            Element::new(PanArea::new(content, text_select_active));
        scrollable(pannable)
            .id(self.scroll_id.clone())
            .direction(scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::new(),
                horizontal: scrollable::Scrollbar::new(),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .on_scroll(|viewport| {
                let off = viewport.absolute_offset();
                CanvasMessage::Scrolled(off.x, off.y)
            })
            .into()
    }
}

fn display_uv_to_pdf_point(
    u: f32,
    v: f32,
    pdf_w: f32,
    pdf_h: f32,
    rotation: PageRotation,
) -> (f32, f32) {
    match rotation {
        PageRotation::None => (u * pdf_w, (1.0 - v) * pdf_h),
        PageRotation::Degrees90 => (v * pdf_w, u * pdf_h),
        PageRotation::Degrees180 => ((1.0 - u) * pdf_w, v * pdf_h),
        PageRotation::Degrees270 => ((1.0 - v) * pdf_w, (1.0 - u) * pdf_h),
    }
}

fn pdf_point_to_display_uv(
    x: f32,
    y: f32,
    pdf_w: f32,
    pdf_h: f32,
    rotation: PageRotation,
) -> (f32, f32) {
    let nx = if pdf_w > 0.0 { x / pdf_w } else { 0.0 };
    let ny = if pdf_h > 0.0 { y / pdf_h } else { 0.0 };
    match rotation {
        PageRotation::None => (nx, 1.0 - ny),
        PageRotation::Degrees90 => (ny, nx),
        PageRotation::Degrees180 => (1.0 - nx, ny),
        PageRotation::Degrees270 => (1.0 - ny, 1.0 - nx),
    }
}

fn pdf_rect_to_display_uv(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    pdf_w: f32,
    pdf_h: f32,
    rotation: PageRotation,
) -> (f32, f32, f32, f32) {
    let (u0, v0) = pdf_point_to_display_uv(x0, y0, pdf_w, pdf_h, rotation);
    let (u1, v1) = pdf_point_to_display_uv(x1, y1, pdf_w, pdf_h, rotation);
    (
        u0.min(u1).clamp(0.0, 1.0),
        v0.min(v1).clamp(0.0, 1.0),
        u0.max(u1).clamp(0.0, 1.0),
        v0.max(v1).clamp(0.0, 1.0),
    )
}

#[derive(Default)]
struct PanState {
    dragging: bool,
    moved: bool,
    press_pos: Option<Point>,
    cursor_pos: Option<Point>,
    last_cursor: Option<Point>,
    pressed_button: Option<mouse::Button>,
}

struct PanArea<'a> {
    content: Element<'a, CanvasMessage>,
    text_select_active: bool,
}

impl<'a> PanArea<'a> {
    fn new(
        content: impl Into<Element<'a, CanvasMessage>>,
        text_select_active: bool,
    ) -> Self {
        Self {
            content: content.into(),
            text_select_active,
        }
    }
}

impl<'a> Widget<CanvasMessage, Theme, iced::Renderer> for PanArea<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<PanState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(PanState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &iced_layout::Limits,
    ) -> iced_layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, CanvasMessage>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<PanState>();
        if let Event::Mouse(me) = event {
            match me {
                mouse::Event::CursorMoved { position } => {
                    state.cursor_pos = Some(*position);
                    if state.dragging {
                        if !state.moved {
                            if let Some(press) = state.press_pos {
                                let dx0 = position.x - press.x;
                                let dy0 = position.y - press.y;
                                if dx0 * dx0 + dy0 * dy0 >= 25.0 {
                                    state.moved = true;
                                }
                            }
                        }
                        if state.moved {
                            if let Some(last) = state.last_cursor {
                                let dx = position.x - last.x;
                                let dy = position.y - last.y;
                                if dx != 0.0 || dy != 0.0 {
                                    shell.publish(CanvasMessage::PanDelta(dx, dy));
                                }
                            }
                            state.last_cursor = Some(*position);
                            shell.capture_event();
                            return;
                        }
                    }
                }
                mouse::Event::ButtonPressed(btn @ (mouse::Button::Left | mouse::Button::Middle | mouse::Button::Right))
                    if cursor.is_over(layout.bounds())
                        && (!self.text_select_active
                            || matches!(btn, mouse::Button::Middle | mouse::Button::Right)) =>
                {
                    state.dragging = true;
                    state.moved = false;
                    state.pressed_button = Some(*btn);
                    state.press_pos = state.cursor_pos;
                    state.last_cursor = state.cursor_pos;
                    if matches!(btn, mouse::Button::Middle | mouse::Button::Right) {
                        shell.capture_event();
                        return;
                    }
                }
                mouse::Event::ButtonReleased(btn)
                    if state.dragging && state.pressed_button == Some(*btn) =>
                {
                    let was_moved = state.moved;
                    state.dragging = false;
                    state.moved = false;
                    state.pressed_button = None;
                    state.press_pos = None;
                    state.last_cursor = None;
                    if !was_moved && *btn == mouse::Button::Middle {
                        shell.publish(CanvasMessage::ToggleTextSelectMode);
                        shell.capture_event();
                        return;
                    }
                    if !was_moved && *btn == mouse::Button::Right {
                        if let Some(pos) = state.cursor_pos.or_else(|| cursor.position()) {
                            shell.publish(CanvasMessage::ContextMenuRequested(pos.x, pos.y));
                        }
                        shell.capture_event();
                        return;
                    }
                    if was_moved || matches!(btn, mouse::Button::Middle | mouse::Button::Right) {
                        shell.capture_event();
                        return;
                    }
                }
                _ => {}
            }
        }
        self.content.as_widget_mut().update(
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

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<PanState>();
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            if self.text_select_active {
                mouse::Interaction::Text
            } else {
                mouse::Interaction::Grab
            }
        } else {
            self.content.as_widget().mouse_interaction(
                &tree.children[0],
                layout,
                cursor,
                viewport,
                renderer,
            )
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced_renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
}

#[derive(Default)]
struct PageSelectState {
    selecting: bool,
    start_uv: Option<(f32, f32)>,
    start_px: Option<Point>,
    dragged: bool,
    last_click: Option<(std::time::Instant, Point)>,
}

struct PageClickArea<'a> {
    page: usize,
    text_select_active: bool,
    selection_rects: Vec<(f32, f32, f32, f32)>,
    highlights: Vec<HighlightRect>,
    content: Element<'a, CanvasMessage>,
}

impl<'a> PageClickArea<'a> {
    fn new(
        page: usize,
        text_select_active: bool,
        selection_rects: Vec<(f32, f32, f32, f32)>,
        highlights: Vec<HighlightRect>,
        content: impl Into<Element<'a, CanvasMessage>>,
    ) -> Self {
        Self {
            page,
            text_select_active,
            selection_rects,
            highlights,
            content: content.into(),
        }
    }
}

impl<'a> Widget<CanvasMessage, Theme, iced::Renderer> for PageClickArea<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<PageSelectState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(PageSelectState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &iced_layout::Limits,
    ) -> iced_layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, CanvasMessage>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<PageSelectState>();
        let b = layout.bounds();
        if (self.text_select_active || state.selecting) && b.width > 0.0 && b.height > 0.0 {
            match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    if let Some(local) = cursor.position_in(b) {
                        let u = (local.x / b.width).clamp(0.0, 1.0);
                        let v = (local.y / b.height).clamp(0.0, 1.0);
                        state.selecting = true;
                        state.start_uv = Some((u, v));
                        state.start_px = Some(local);
                        state.dragged = false;
                        shell.publish(CanvasMessage::SelectionUpdated(None));
                        shell.capture_event();
                        return;
                    }
                }
                Event::Mouse(mouse::Event::CursorMoved { .. }) if state.selecting => {
                    if let Some(pos) = cursor.position() {
                        let local_x = (pos.x - b.x).clamp(0.0, b.width);
                        let local_y = (pos.y - b.y).clamp(0.0, b.height);
                        if !state.dragged {
                            if let Some(sp) = state.start_px {
                                let dx = local_x - sp.x;
                                let dy = local_y - sp.y;
                                if dx * dx + dy * dy >= 16.0 {
                                    state.dragged = true;
                                }
                            }
                        }
                        if state.dragged {
                            if let Some((u0, v0)) = state.start_uv {
                                let u1 = (local_x / b.width).clamp(0.0, 1.0);
                                let v1 = (local_y / b.height).clamp(0.0, 1.0);
                                shell.publish(CanvasMessage::SelectionUpdated(Some(
                                    PageSelection {
                                        page: self.page,
                                        u0,
                                        v0,
                                        u1,
                                        v1,
                                    },
                                )));
                            }
                        }
                        shell.capture_event();
                        return;
                    }
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                    if state.selecting =>
                {
                    let was_dragged = state.dragged;
                    state.selecting = false;
                    state.start_uv = None;
                    state.start_px = None;
                    state.dragged = false;
                    if !was_dragged {
                        if let Some(local) = cursor.position_in(b) {
                            let now = std::time::Instant::now();
                            let is_double = state.last_click.is_some_and(|(t, prev)| {
                                now.duration_since(t) <= std::time::Duration::from_millis(400)
                                    && (local.x - prev.x).hypot(local.y - prev.y) < 6.0
                            });
                            if is_double {
                                state.last_click = None;
                                shell.publish(CanvasMessage::WordSelectAt {
                                    page: self.page,
                                    u: (local.x / b.width).clamp(0.0, 1.0),
                                    v: (local.y / b.height).clamp(0.0, 1.0),
                                });
                            } else {
                                state.last_click = Some((now, local));
                                shell.publish(CanvasMessage::SelectionUpdated(None));
                                shell.publish(CanvasMessage::PageClicked {
                                    page: self.page,
                                    u: (local.x / b.width).clamp(0.0, 1.0),
                                    v: (local.y / b.height).clamp(0.0, 1.0),
                                });
                            }
                        } else {
                            shell.publish(CanvasMessage::SelectionUpdated(None));
                        }
                    }
                    shell.capture_event();
                    return;
                }
                _ => {}
            }
        } else if let Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) = event {
            if let Some(local) = cursor.position_in(b) {
                if b.width > 0.0 && b.height > 0.0 {
                    shell.publish(CanvasMessage::PageClicked {
                        page: self.page,
                        u: (local.x / b.width).clamp(0.0, 1.0),
                        v: (local.y / b.height).clamp(0.0, 1.0),
                    });
                    shell.capture_event();
                    return;
                }
            }
        }
        self.content.as_widget_mut().update(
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

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if self.text_select_active && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            self.content.as_widget().mouse_interaction(
                &tree.children[0],
                layout,
                cursor,
                viewport,
                renderer,
            )
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced_renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        if !self.highlights.is_empty() || !self.selection_rects.is_empty() {
            let b = layout.bounds();
            renderer.with_layer(*viewport, |renderer| {
                for hl in &self.highlights {
                    let rect = Rectangle {
                        x: b.x + hl.u0 * b.width,
                        y: b.y + hl.v0 * b.height,
                        width: ((hl.u1 - hl.u0) * b.width).max(2.0),
                        height: ((hl.v1 - hl.v0) * b.height).max(2.0),
                    };
                    renderer.fill_quad(
                        Quad {
                            bounds: rect,
                            border: Border {
                                color: Color::from_rgba(0.90, 0.68, 0.05, 0.70),
                                width: 1.0,
                                radius: 0.0.into(),
                            },
                            shadow: Shadow::default(),
                            snap: true,
                        },
                        Background::Color(Color::from_rgba(1.0, 0.85, 0.15, 0.34)),
                    );
                    if hl.has_note {
                        renderer.fill_quad(
                            Quad {
                                bounds: Rectangle {
                                    x: rect.x + rect.width - 6.0,
                                    y: rect.y,
                                    width: 6.0,
                                    height: 6.0,
                                },
                                border: Border::default(),
                                shadow: Shadow::default(),
                                snap: true,
                            },
                            Background::Color(Color::from_rgb(0.95, 0.55, 0.05)),
                        );
                    }
                }
                for &(u0, v0, u1, v1) in &self.selection_rects {
                    let rect = Rectangle {
                        x: b.x + u0 * b.width,
                        y: b.y + v0 * b.height,
                        width: ((u1 - u0) * b.width).max(1.0),
                        height: ((v1 - v0) * b.height).max(1.0),
                    };
                    renderer.fill_quad(
                        Quad {
                            bounds: rect,
                            border: Border::default(),
                            shadow: Shadow::default(),
                            snap: true,
                        },
                        Background::Color(Color::from_rgba(0.20, 0.52, 0.96, 0.32)),
                    );
                }
            });
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_offset_and_page_at_offset_round_trip() {
        let mut canvas = DocumentCanvas::new(12.0);
        canvas.page_sizes = vec![(612.0, 792.0); 7];

        for mode in [ViewMode::Single, ViewMode::Facing, ViewMode::Book] {
            canvas.set_view_mode(mode);
            for scale in [0.5, 1.0, 2.0] {
                canvas.set_zoom(scale);
                for rotation in [PageRotation::None, PageRotation::Degrees90] {
                    canvas.set_rotation(rotation);
                    for row in 0..canvas.row_count() {
                        let y = (canvas.row_offset(row) - OUTER_PADDING).max(0.0);
                        let expected_first_page = mode.first_page_of_row(row, canvas.page_count());
                        assert_eq!(
                            canvas.page_at_offset(y),
                            expected_first_page,
                            "mismatch for mode={mode:?} scale={scale} rot={rotation:?} row={row} y={y}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fit_width_and_fit_page_respect_view_mode_and_rotation() {
        let mut canvas = DocumentCanvas::new(12.0);
        canvas.page_sizes = vec![(612.0, 792.0); 4];

        canvas.set_view_mode(ViewMode::Single);
        canvas.fit_width(0, 1000.0);
        let single_scale = canvas.scale();
        assert!(single_scale > 1.4 && single_scale < 1.6, "single_scale={single_scale}");

        canvas.set_view_mode(ViewMode::Facing);
        canvas.fit_width(0, 1000.0);
        let facing_scale = canvas.scale();
        assert!(
            facing_scale < single_scale * 0.55,
            "facing_scale={facing_scale} should be roughly half of single_scale={single_scale}"
        );

        canvas.set_view_mode(ViewMode::Single);
        canvas.set_rotation(PageRotation::Degrees90);
        canvas.fit_width(0, 1000.0);
        let rotated_scale = canvas.scale();
        assert!(
            rotated_scale < single_scale,
            "rotated_scale={rotated_scale} should be smaller than upright single_scale={single_scale}"
        );

        canvas.set_rotation(PageRotation::None);
        canvas.fit_page(0, 1000.0, 600.0);
        let fit_page_scale = canvas.scale();
        let (w, h) = canvas.display_size(0);
        assert!(w <= 1000.0 && h <= 600.0, "fitted page ({w}x{h}) must fit in 1000x600");
        assert!(fit_page_scale < single_scale, "height-constrained fit_page_scale={fit_page_scale}");
    }

    #[test]
    fn content_width_expands_beyond_viewport_when_zoomed() {
        let mut canvas = DocumentCanvas::new(12.0);
        canvas.page_sizes = vec![(612.0, 792.0); 2];
        canvas.set_view_mode(ViewMode::Single);

        canvas.set_zoom(0.5);
        assert_eq!(canvas.content_width(0..2, 700.0), 700.0);

        canvas.set_zoom(2.0);
        let zoomed_w = canvas.content_width(0..2, 700.0);
        assert!(zoomed_w > 1200.0, "zoomed_w={zoomed_w} should exceed 1200.0");
    }

    #[test]
    fn pan_by_updates_scroll_offsets_and_clamps_at_zero() {
        let mut canvas = DocumentCanvas::new(12.0);
        canvas.page_sizes = vec![(612.0, 792.0); 3];
        canvas.set_zoom(2.0);

        let _ = canvas.scroll_to_page(1);
        assert_eq!(canvas.scroll_y(), canvas.row_offset(1) - OUTER_PADDING);

        canvas.set_scroll_offset(100.0, 200.0);
        let _ = canvas.pan_by(0, 30.0, -50.0, 800.0, 600.0);
        assert_eq!(canvas.scroll_x.get(), 70.0);
        assert_eq!(canvas.scroll_y(), 250.0);

        let _ = canvas.pan_by(0, 500.0, 500.0, 800.0, 600.0);
        assert_eq!(canvas.scroll_x.get(), 0.0);
        assert_eq!(canvas.scroll_y(), 0.0);
    }

    #[test]
    fn display_uv_to_pdf_point_handles_all_rotations() {
        assert_eq!(display_uv_to_pdf_point(0.0, 0.0, 600.0, 800.0, PageRotation::None), (0.0, 800.0));
        assert_eq!(display_uv_to_pdf_point(1.0, 1.0, 600.0, 800.0, PageRotation::None), (600.0, 0.0));
        assert_eq!(display_uv_to_pdf_point(0.0, 1.0, 600.0, 800.0, PageRotation::Degrees90), (600.0, 0.0));
        assert_eq!(display_uv_to_pdf_point(0.0, 0.0, 600.0, 800.0, PageRotation::Degrees180), (600.0, 0.0));
        assert_eq!(display_uv_to_pdf_point(0.0, 0.0, 600.0, 800.0, PageRotation::Degrees270), (600.0, 800.0));
    }

    #[test]
    fn selection_lifecycle_and_select_all() {
        let mut canvas = DocumentCanvas::new(12.0);
        canvas.page_sizes = vec![(612.0, 792.0); 2];
        assert!(!canvas.has_selection());

        canvas.select_all_on_page(1);
        assert!(canvas.has_selection());
        assert_eq!(
            canvas.selection,
            Some(PageSelection {
                page: 1,
                u0: 0.0,
                v0: 0.0,
                u1: 1.0,
                v1: 1.0,
            })
        );

        canvas.set_selection(None);
        assert!(!canvas.has_selection());
    }

    #[test]
    fn sticky_fit_mode_rescales_on_viewport_change_and_clears_on_manual_zoom() {
        let mut canvas = DocumentCanvas::new(12.0);
        canvas.page_sizes = vec![(612.0, 792.0)];

        canvas.fit_width(0, 800.0);
        assert_eq!(canvas.zoom_mode(), ZoomMode::FitWidth);
        let initial_w_scale = canvas.scale;
        assert!(canvas.apply_fit_mode(0, 1200.0, 800.0));
        assert!(canvas.scale > initial_w_scale);

        canvas.fit_page(0, 1200.0, 800.0);
        assert_eq!(canvas.zoom_mode(), ZoomMode::FitPage);
        let initial_p_scale = canvas.scale;
        assert!(canvas.apply_fit_mode(0, 1200.0, 1100.0));
        assert!(canvas.scale > initial_p_scale);

        canvas.zoom_in();
        assert_eq!(canvas.zoom_mode(), ZoomMode::Custom);
        let custom_scale = canvas.scale;
        assert!(!canvas.apply_fit_mode(0, 600.0, 500.0));
        assert!((canvas.scale - custom_scale).abs() < f32::EPSILON);
    }

    #[test]
    fn live_fit_mode_updates_scale_without_clearing_cache() {
        let mut canvas = DocumentCanvas::new(12.0);
        canvas.page_sizes = vec![(612.0, 792.0)];
        canvas.fit_width(0, 800.0);
        let s1 = canvas.scale;
        assert!(canvas.apply_fit_mode_live(0, 1000.0, 800.0));
        assert!((canvas.scale - s1).abs() > 0.001);
        assert_eq!(canvas.zoom_mode(), ZoomMode::FitWidth);
    }

    #[test]
    fn pdf_point_to_display_uv_round_trips_all_rotations() {
        let (pdf_w, pdf_h) = (612.0_f32, 792.0_f32);
        for rot in [
            PageRotation::None,
            PageRotation::Degrees90,
            PageRotation::Degrees180,
            PageRotation::Degrees270,
        ] {
            for (u, v) in [(0.15_f32, 0.25_f32), (0.8_f32, 0.6_f32)] {
                let (x, y) = display_uv_to_pdf_point(u, v, pdf_w, pdf_h, rot);
                let (ru, rv) = pdf_point_to_display_uv(x, y, pdf_w, pdf_h, rot);
                assert!((ru - u).abs() < 1e-4, "rot={:?} u={} ru={}", rot, u, ru);
                assert!((rv - v).abs() < 1e-4, "rot={:?} v={} rv={}", rot, v, rv);
            }
            let (u0, v0, u1, v1) =
                pdf_rect_to_display_uv(100.0, 200.0, 300.0, 400.0, pdf_w, pdf_h, rot);
            assert!(u0 <= u1 && v0 <= v1);
        }
    }
}
