#![allow(dead_code)]
use std::path::Path;
use std::sync::Mutex;
use pdfium_render::prelude::*;
use once_cell::sync::Lazy;

// Thread-safe wrapper for thread-hostile FFI types
struct SendWrapper<T>(pub T);
unsafe impl<T> Send for SendWrapper<T> {}
unsafe impl<T> Sync for SendWrapper<T> {}

/// Serializes all calls into PDFium C++ internals across documents and threads.
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

const MAX_RENDER_DIM: u32 = 4096;
const MAX_RENDER_PIXELS: u64 = 16_777_216;
const MAX_OUTLINE_DEPTH: usize = 64;
const MAX_OUTLINE_ITEMS: usize = 10_000;
const MAX_SEARCH_MATCHES_PER_PAGE: usize = 1000;

// Leak a single static reference to Pdfium to grant static lifetime to loaded documents
static PDFIUM: Lazy<&'static SendWrapper<Pdfium>> = Lazy::new(|| {
    let exe_lib = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Pdfium::pdfium_platform_library_name_at_path))
        .and_then(|path| Pdfium::bind_to_library(path).ok());

    #[cfg(debug_assertions)]
    let bindings = exe_lib
        .or_else(|| Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(".")).ok())
        .or_else(|| Pdfium::bind_to_system_library().ok());

    #[cfg(not(debug_assertions))]
    let bindings = exe_lib.or_else(|| Pdfium::bind_to_system_library().ok());

    let bindings = bindings.expect(
        "Failed to load PDFium library (checked executable directory and system paths)",
    );
    let pdfium = Pdfium::new(bindings);
    Box::leak(Box::new(SendWrapper(pdfium)))
});

#[derive(Debug, Clone)]
pub struct PdfPageInfo {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub title: String,
    pub page_index: usize,
    pub depth: usize,
    pub has_children: bool,
    pub index: usize,
}

/// Target of a clickable link inside a PDF page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageLinkTarget {
    InternalPage(usize),
    ExternalUri(String),
}

/// Allows only `http://` and `https://` URIs with a non-empty host and no control/whitespace chars.
pub fn is_safe_external_uri(uri: &str) -> bool {
    let trimmed = uri.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    !rest.is_empty() && !rest.starts_with('/')
}

/// Document information shown in the Properties dialog (Ctrl+D), mirroring SumatraPDF.
#[derive(Debug, Clone, Default)]
pub struct DocumentMetadata {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
    pub created: String,
    pub modified: String,
    pub pdf_version: String,
}

pub struct PdfDocumentBackend {
    doc: Mutex<Option<PdfDocument<'static>>>,
    page_count: usize,
}

impl Drop for PdfDocumentBackend {
    fn drop(&mut self) {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(mut guard) = self.doc.lock() {
            let _ = guard.take();
        }
    }
}

use std::fmt;

impl fmt::Debug for PdfDocumentBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfDocumentBackend")
            .field("page_count", &self.page_count)
            .finish()
    }
}

// Implement Send/Sync wrappers for PDFium document handles
unsafe impl Send for PdfDocumentBackend {}
unsafe impl Sync for PdfDocumentBackend {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfOpenError {
    PasswordRequired,
    Other(String),
}

impl PdfDocumentBackend {
    /// Loads a PDF with an optional password and holds the parsed document handle in memory.
    pub fn open_with_password<P: AsRef<Path>>(
        path: P,
        password: Option<&str>,
    ) -> Result<Self, PdfOpenError> {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let pdfium_ref = &*PDFIUM;
        let doc = pdfium_ref
            .0
            .load_pdf_from_file(path.as_ref(), password)
            .map_err(|e| match e {
                PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                    PdfOpenError::PasswordRequired
                }
                other => PdfOpenError::Other(format!("Failed to parse PDF: {:?}", other)),
            })?;
        // Safety: `PDFIUM` is `'static` and PDFium only reads `password` synchronously during load.
        let doc: PdfDocument<'static> = unsafe { std::mem::transmute(doc) };
        let page_count = doc.pages().len() as usize;

        Ok(Self {
            doc: Mutex::new(Some(doc)),
            page_count,
        })
    }

    /// Loads a PDF exactly once and holds the parsed document handle in memory.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        Self::open_with_password(path, None).map_err(|e| match e {
            PdfOpenError::PasswordRequired => "This PDF is password-protected.".to_string(),
            PdfOpenError::Other(msg) => msg,
        })
    }

    pub fn page_count(&self) -> usize {
        self.page_count
    }

    /// Writes RubedoPDF highlights and sticky notes into standard PDF `Highlight` and `Text`
    /// annotation objects on a fresh copy of `source_path`, saving atomically to `dest_path`.
    pub fn export_annotated_pdf(
        source_path: &Path,
        annotations: &[crate::db::Annotation],
        dest_path: &Path,
    ) -> Result<usize, String> {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut doc = PDFIUM
            .0
            .load_pdf_from_file(source_path, None)
            .map_err(|e| format!("Failed to open source PDF: {e}"))?;

        let page_total = doc.pages().len() as usize;
        let mut written = 0usize;

        for ann in annotations {
            if ann.page >= page_total {
                continue;
            }
            let Ok(mut page) = doc.pages_mut().get(ann.page as i32) else {
                continue;
            };
            let page_w = page.width().value;
            let page_h = page.height().value;
            let (bottom, left, top, right) =
                uv_rect_to_pdf_bounds(ann.u0, ann.v0, ann.u1, ann.v1, page_w, page_h);
            let rect = PdfRect::new(
                PdfPoints::new(bottom),
                PdfPoints::new(left),
                PdfPoints::new(top),
                PdfPoints::new(right),
            );

            let mut hl = page
                .annotations_mut()
                .create_highlight_annotation()
                .map_err(|e| format!("Failed to create highlight annotation: {e}"))?;
            hl.set_bounds(rect)
                .map_err(|e| format!("Failed to set highlight bounds: {e}"))?;
            hl.attachment_points_mut()
                .create_attachment_point_at_end(PdfQuadPoints::from_rect(&rect))
                .map_err(|e| format!("Failed to set highlight quad points: {e}"))?;
            hl.set_stroke_color(PdfColor::new(255, 224, 64, 255))
                .map_err(|e| format!("Failed to set highlight color: {e}"))?;
            let note_trimmed = ann.note.trim();
            if !note_trimmed.is_empty() {
                hl.set_contents(note_trimmed)
                    .map_err(|e| format!("Failed to set highlight note: {e}"))?;
            }
            drop(hl);

            if !note_trimmed.is_empty() {
                let icon_size = 20.0f32;
                let note_left = (right - icon_size * 0.5).clamp(0.0, (page_w - icon_size).max(0.0));
                let note_top = top.clamp(icon_size.min(page_h), page_h);
                let note_rect = PdfRect::new(
                    PdfPoints::new((note_top - icon_size).max(0.0)),
                    PdfPoints::new(note_left),
                    PdfPoints::new(note_top),
                    PdfPoints::new((note_left + icon_size).min(page_w)),
                );
                let mut sticky = page
                    .annotations_mut()
                    .create_text_annotation(note_trimmed)
                    .map_err(|e| format!("Failed to create sticky note annotation: {e}"))?;
                sticky
                    .set_bounds(note_rect)
                    .map_err(|e| format!("Failed to set sticky note bounds: {e}"))?;
                sticky
                    .set_stroke_color(PdfColor::new(255, 200, 40, 255))
                    .map_err(|e| format!("Failed to set sticky note color: {e}"))?;
            }

            written += 1;
        }

        let tmp_path = dest_path.with_extension("pdf.part");
        if let Err(e) = doc.save_to_file(&tmp_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("Failed to save annotated PDF: {e}"));
        }
        std::fs::rename(&tmp_path, dest_path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            format!("Failed to finalize {}: {e}", dest_path.display())
        })?;
        Ok(written)
    }

    /// Looks up a clickable link at `(pdf_x, pdf_y)` (in PDF points) on `page_index`.
    pub fn link_at_point(&self, page_index: usize, pdf_x: f32, pdf_y: f32) -> Option<PageLinkTarget> {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(i32::try_from(page_index).ok()?).ok()?;
        let link = page
            .links()
            .link_at_point(PdfPoints::new(pdf_x), PdfPoints::new(pdf_y))?;

        if let Some(dest) = link.destination() {
            if let Ok(idx) = dest.page_index() {
                return Some(PageLinkTarget::InternalPage(idx as usize));
            }
        }
        if let Some(action) = link.action() {
            match action {
                PdfAction::LocalDestination(local) => {
                    if let Ok(dest) = local.destination() {
                        if let Ok(idx) = dest.page_index() {
                            return Some(PageLinkTarget::InternalPage(idx as usize));
                        }
                    }
                }
                PdfAction::Uri(uri_action) => {
                    if let Ok(uri) = uri_action.uri() {
                        if is_safe_external_uri(&uri) {
                            return Some(PageLinkTarget::ExternalUri(uri));
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Extracts text inside the given PDF-point rectangle on `page_index`.
    pub fn extract_text_in_rect(
        &self,
        page_index: usize,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
    ) -> Option<String> {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(i32::try_from(page_index).ok()?).ok()?;
        let text = page.text().ok()?;
        let rect = PdfRect::new(
            PdfPoints::new(y0.min(y1)),
            PdfPoints::new(x0.min(x1)),
            PdfPoints::new(y0.max(y1)),
            PdfPoints::new(x0.max(x1)),
        );
        Some(text.inside_rect(rect))
    }

    /// Computes a character-stream text selection between two PDF-point positions on `page_index`.
    /// Returns `(extracted_text, line_rects_in_pdf_points)` where each rect is `(x0, y0, x1, y1)`
    /// in PDF coordinates (origin bottom-left). Returns `None` if no selectable text is near the points.
    pub fn select_text_between_points(
        &self,
        page_index: usize,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
    ) -> Option<(String, Vec<(f32, f32, f32, f32)>)> {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(i32::try_from(page_index).ok()?).ok()?;
        let text = page.text().ok()?;
        let chars = text.chars();
        let tol = PdfPoints::new(36.0);
        let c0 = chars.get_char_near_point(PdfPoints::new(x0), tol, PdfPoints::new(y0), tol)?;
        let c1 = chars.get_char_near_point(PdfPoints::new(x1), tol, PdfPoints::new(y1), tol)?;
        let i0 = c0.index();
        let i1 = c1.index();
        let lo = i0.min(i1);
        let hi = i0.max(i1);
        let count = hi.saturating_sub(lo).saturating_add(1);

        let segments = text.segments_subset(lo, count);
        let rects: Vec<(f32, f32, f32, f32)> = segments
            .iter()
            .map(|seg| {
                let r = seg.bounds();
                (r.left().value, r.bottom().value, r.right().value, r.top().value)
            })
            .filter(|(l, b, r, t)| r > l && t > b)
            .collect();
        if rects.is_empty() {
            return None;
        }

        let mut extracted = String::new();
        let mut skip_following_break = false;
        for idx in lo..=hi {
            if let Ok(ch) = chars.get(idx) {
                if ch.is_hyphen().unwrap_or(false) {
                    skip_following_break = true;
                    continue;
                }
                if let Some(c) = ch.unicode_char() {
                    if c == '\0' || c == '\u{FFFE}' {
                        continue;
                    }
                    if skip_following_break {
                        if matches!(c, '\r' | '\n' | ' ') {
                            continue;
                        }
                        skip_following_break = false;
                    }
                    extracted.push(c);
                }
            }
        }
        let extracted = extracted.replace("\r\n", "\n");
        Some((extracted, rects))
    }

    /// Selects the word (or single non-word character) at PDF-point `(x, y)` on `page_index`.
    pub fn select_word_at_point(
        &self,
        page_index: usize,
        x: f32,
        y: f32,
    ) -> Option<(String, Vec<(f32, f32, f32, f32)>)> {
        let is_word_char = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-');
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(i32::try_from(page_index).ok()?).ok()?;
        let text = page.text().ok()?;
        let chars = text.chars();
        let tol = PdfPoints::new(18.0);
        let center = chars.get_char_near_point(PdfPoints::new(x), tol, PdfPoints::new(y), tol)?;
        let idx = center.index();
        let mut lo = idx;
        let mut hi = idx;

        if center.unicode_char().is_some_and(is_word_char) {
            while lo > 0 {
                if let Ok(prev) = chars.get(lo - 1) {
                    if prev.unicode_char().is_some_and(is_word_char) {
                        lo -= 1;
                        continue;
                    }
                }
                break;
            }
            let total = text.len() as usize;
            while hi + 1 < total {
                if let Ok(next) = chars.get(hi + 1) {
                    if next.unicode_char().is_some_and(is_word_char) {
                        hi += 1;
                        continue;
                    }
                }
                break;
            }
        }

        let count = hi.saturating_sub(lo).saturating_add(1);
        let segments = text.segments_subset(lo, count);
        let rects: Vec<(f32, f32, f32, f32)> = segments
            .iter()
            .map(|seg| {
                let r = seg.bounds();
                (r.left().value, r.bottom().value, r.right().value, r.top().value)
            })
            .filter(|(l, b, r, t)| r > l && t > b)
            .collect();
        if rects.is_empty() {
            return None;
        }
        let mut extracted = String::new();
        for i in lo..=hi {
            if let Ok(ch) = chars.get(i) {
                if ch.is_hyphen().unwrap_or(false) {
                    continue;
                }
                if let Some(c) = ch.unicode_char() {
                    if c != '\0' && c != '\u{FFFE}' {
                        extracted.push(c);
                    }
                }
            }
        }
        Some((extracted, rects))
    }

    /// Extracts all selectable text and per-line bounding rects on `page_index`.
    pub fn select_all_text_rects(
        &self,
        page_index: usize,
    ) -> Option<(String, Vec<(f32, f32, f32, f32)>)> {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(i32::try_from(page_index).ok()?).ok()?;
        let text = page.text().ok()?;
        let rects: Vec<(f32, f32, f32, f32)> = text
            .segments()
            .iter()
            .map(|seg| {
                let r = seg.bounds();
                (r.left().value, r.bottom().value, r.right().value, r.top().value)
            })
            .filter(|(l, b, r, t)| r > l && t > b)
            .collect();
        let all_text = text.all().replace("\r\n", "\n");
        if all_text.trim().is_empty() && rects.is_empty() {
            None
        } else {
            Some((all_text, rects))
        }
    }

    /// Reads the PDF Info dictionary and header version.
    pub fn document_metadata(&self) -> DocumentMetadata {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(guard) = self.doc.lock() else { return DocumentMetadata::default(); };
        let Some(doc) = guard.as_ref() else { return DocumentMetadata::default(); };
        let meta = doc.metadata();
        let get = |t: PdfDocumentMetadataTagType| {
            meta.get(t).map(|tag| tag.value().trim().to_string()).unwrap_or_default()
        };
        let pdf_version = match doc.version() {
            PdfDocumentVersion::Unset => String::new(),
            v => format!("{:?}", v).trim_start_matches("Pdf").replace('_', "."),
        };
        DocumentMetadata {
            title: get(PdfDocumentMetadataTagType::Title),
            author: get(PdfDocumentMetadataTagType::Author),
            subject: get(PdfDocumentMetadataTagType::Subject),
            keywords: get(PdfDocumentMetadataTagType::Keywords),
            creator: get(PdfDocumentMetadataTagType::Creator),
            producer: get(PdfDocumentMetadataTagType::Producer),
            created: format_pdf_date(&get(PdfDocumentMetadataTagType::CreationDate)),
            modified: format_pdf_date(&get(PdfDocumentMetadataTagType::ModificationDate)),
            pdf_version,
        }
    }

    /// Retrieves dimensions of a specific page on-demand.
    pub fn page_info(&self, page_index: usize) -> Option<PdfPageInfo> {
        let idx = i32::try_from(page_index).ok()?;
        if page_index >= self.page_count {
            return None;
        }
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(idx).ok()?;
        
        Some(PdfPageInfo {
            width: page.width().value as f32,
            height: page.height().value as f32,
        })
    }

    /// Rasterizes a page into raw RGBA bytes on-demand using PDFium.
    pub fn render_page(&self, page_index: usize, scale_factor: f32) -> Option<(u32, u32, Vec<u8>)> {
        self.render_page_with_highlights_and_rotation(page_index, scale_factor, None, PdfPageRenderRotation::None)
    }

    /// Rasterizes a page and overlays highlighted search queries directly in the pixel buffer.
    pub fn render_page_with_highlights(&self, page_index: usize, scale_factor: f32, search_query: Option<&str>) -> Option<(u32, u32, Vec<u8>)> {
        self.render_page_with_highlights_and_rotation(page_index, scale_factor, search_query, PdfPageRenderRotation::None)
    }

    /// Rasterizes a page supporting both custom text highlights and dynamic page rotation.
    pub fn render_page_with_highlights_and_rotation(&self, page_index: usize, scale_factor: f32, search_query: Option<&str>, rotation: PdfPageRenderRotation) -> Option<(u32, u32, Vec<u8>)> {
        let idx = i32::try_from(page_index).ok()?;
        if page_index >= self.page_count {
            return None;
        }
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(idx).ok()?;

        let (mut target_w, mut target_h) =
            clamp_render_dimensions(page.width().value, page.height().value, scale_factor)?;

        // Swap target dimensions if landscape/rotated by 90/270 degrees
        match rotation {
            PdfPageRenderRotation::Degrees90 | PdfPageRenderRotation::Degrees270 => {
                std::mem::swap(&mut target_w, &mut target_h);
            }
            _ => {}
        }

        let render_config = PdfRenderConfig::new()
            .set_target_width(target_w.try_into().ok()?)
            .set_target_height(target_h.try_into().ok()?)
            .rotate(rotation, true);

        let bitmap = page.render_with_config(&render_config).ok()?;

        // Extract raw pixels from bitmap directly (BGRA format returned by PDFium)
        let width = bitmap.width() as u32;
        let height = bitmap.height() as u32;
        if width == 0 || height == 0 {
            return None;
        }
        let bgra_data = bitmap.as_raw_bytes();

        // Convert BGRA to RGBA to match Iced requirements
        let mut rgba_data = vec![0u8; bgra_data.len()];
        for (dst, src) in rgba_data.chunks_exact_mut(4).zip(bgra_data.chunks_exact(4)) {
            dst[0] = src[2]; // R
            dst[1] = src[1]; // G
            dst[2] = src[0]; // B
            dst[3] = src[3]; // A
        }

        // Draw highlights directly on the pixel buffer if query is provided
        if let Some(query) = search_query {
            if let Ok(text_engine) = page.text() {
                let full_text = text_engine.all();
                let chars_binding = text_engine.chars();
                let chars: Vec<_> = chars_binding.iter().collect();

                let pw = page.width().value as f32;
                let ph = page.height().value as f32;
                if pw > 0.0 && ph > 0.0 {
                    for (match_start, match_end) in find_char_match_ranges(&full_text, query) {
                        let mut rects = Vec::new();
                        for idx in match_start..match_end {
                            if let Some(c) = chars.get(idx) {
                                if let Ok(bounds) = c.tight_bounds() {
                                    rects.push((bounds.left().value, bounds.bottom().value, bounds.right().value, bounds.top().value));
                                }
                            }
                        }

                        if !rects.is_empty() {
                            let left = rects.iter().map(|r| r.0).fold(f32::INFINITY, f32::min);
                            let bottom = rects.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
                            let right = rects.iter().map(|r| r.2).fold(f32::MIN, f32::max);
                            let top = rects.iter().map(|r| r.3).fold(f32::MIN, f32::max);

                            // Map coordinates relative to target dimensions based on active rotation state
                            let (rx_start, rx_end, ry_start, ry_end) = match rotation {
                                PdfPageRenderRotation::Degrees90 => {
                                    let x1 = (((bottom / ph) * width as f32) as u32).min(width - 1);
                                    let x2 = (((top / ph) * width as f32) as u32).min(width);
                                    let y1 = (((left / pw) * height as f32) as u32).min(height - 1);
                                    let y2 = (((right / pw) * height as f32) as u32).min(height);
                                    (x1, x2, y1, y2)
                                }
                                PdfPageRenderRotation::Degrees270 => {
                                    let x1 = ((((ph - top) / ph) * width as f32) as u32).min(width - 1);
                                    let x2 = ((((ph - bottom) / ph) * width as f32) as u32).min(width);
                                    let y1 = ((((pw - right) / pw) * height as f32) as u32).min(height - 1);
                                    let y2 = ((((pw - left) / pw) * height as f32) as u32).min(height);
                                    (x1, x2, y1, y2)
                                }
                                _ => {
                                    let x1 = (((left / pw) * width as f32) as u32).min(width - 1);
                                    let x2 = (((right / pw) * width as f32) as u32).min(width);
                                    let y1 = ((((ph - top) / ph) * height as f32) as u32).min(height - 1);
                                    let y2 = ((((ph - bottom) / ph) * height as f32) as u32).min(height);
                                    (x1, x2, y1, y2)
                                }
                            };

                            for py in ry_start..ry_end {
                                for px in rx_start..rx_end {
                                    let idx = ((py * width + px) * 4) as usize;
                                    if idx + 3 < rgba_data.len() {
                                        // Blend with yellow (255, 255, 0)
                                        rgba_data[idx]     = ((rgba_data[idx]     as u32 * 3 + 255 * 2) / 5) as u8;
                                        rgba_data[idx + 1] = ((rgba_data[idx + 1] as u32 * 3 + 255 * 2) / 5) as u8;
                                        rgba_data[idx + 2] = ((rgba_data[idx + 2] as u32 * 3) / 5) as u8;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Some((width, height, rgba_data))
    }

    /// Extract text content of a page on-demand
    pub fn extract_text(&self, page_index: usize) -> Option<String> {
        let idx = i32::try_from(page_index).ok()?;
        if page_index >= self.page_count {
            return None;
        }
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(idx).ok()?;
        let text_engine = page.text().ok()?;
        let text_content = text_engine.all();
        Some(text_content)
    }

    /// Extract document table of contents outline items hierarchy list
    pub fn document_outline(&self) -> Option<Vec<OutlineItem>> {
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let bookmarks = doc.bookmarks();

        let mut outline = Vec::new();
        if let Some(root) = bookmarks.root() {
            Self::traverse_bookmark_tree(&root, 0, &mut outline);
        }
        Some(outline)
    }

    fn traverse_bookmark_tree(bookmark: &PdfBookmark, depth: usize, output: &mut Vec<OutlineItem>) {
        if depth >= MAX_OUTLINE_DEPTH || output.len() >= MAX_OUTLINE_ITEMS {
            return;
        }
        let title = bookmark.title().unwrap_or_else(|| "Untitled".to_string());
        let page_index = bookmark.destination()
            .and_then(|dest| dest.page_index().ok())
            .unwrap_or(0) as usize;
        let has_children = bookmark.first_child().is_some();
        let index = output.len();

        output.push(OutlineItem { title, page_index, depth, has_children, index });

        let mut child = bookmark.first_child();
        while let Some(c) = child {
            if output.len() >= MAX_OUTLINE_ITEMS {
                break;
            }
            Self::traverse_bookmark_tree(&c, depth + 1, output);
            child = c.next_sibling();
        }
    }

    /// Search for a string on a page and return bounding rectangles of all occurrences
    pub fn search_page(&self, page_index: usize, query: &str) -> Option<Vec<(f32, f32, f32, f32)>> {
        let idx = i32::try_from(page_index).ok()?;
        if page_index >= self.page_count || query.is_empty() {
            return Some(Vec::new());
        }
        let _ffi = PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let doc_guard = self.doc.lock().ok()?;
        let doc = doc_guard.as_ref()?;
        let page = doc.pages().get(idx).ok()?;
        let text_engine = page.text().ok()?;

        let full_text = text_engine.all();
        let chars_binding = text_engine.chars();
        let chars: Vec<_> = chars_binding.iter().collect();

        let mut results = Vec::new();
        for (match_start, match_end) in find_char_match_ranges(&full_text, query) {
            let mut rects = Vec::new();
            for idx in match_start..match_end {
                if let Some(c) = chars.get(idx) {
                    if let Ok(bounds) = c.tight_bounds() {
                        rects.push((bounds.left().value, bounds.bottom().value, bounds.right().value, bounds.top().value));
                    }
                }
            }

            if !rects.is_empty() {
                let left = rects.iter().map(|r| r.0).fold(f32::INFINITY, f32::min);
                let bottom = rects.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
                let right = rects.iter().map(|r| r.2).fold(f32::MIN, f32::max);
                let top = rects.iter().map(|r| r.3).fold(f32::MIN, f32::max);
                results.push((left, bottom, right, top));
            }
        }

        Some(results)
    }
}

/// Clamps rasterization dimensions so crafted PDFs cannot trigger multi-GB allocations or 0-size underflows.
pub fn clamp_render_dimensions(page_w: f32, page_h: f32, scale: f32) -> Option<(u32, u32)> {
    if !page_w.is_finite() || !page_h.is_finite() || !scale.is_finite()
        || page_w <= 0.0 || page_h <= 0.0 || scale <= 0.0
    {
        return None;
    }
    let mut w = (page_w * scale) as f64;
    let mut h = (page_h * scale) as f64;
    if w > MAX_RENDER_DIM as f64 || h > MAX_RENDER_DIM as f64 {
        let ratio = (MAX_RENDER_DIM as f64 / w).min(MAX_RENDER_DIM as f64 / h);
        w *= ratio;
        h *= ratio;
    }
    let pixels = w * h;
    if pixels > MAX_RENDER_PIXELS as f64 {
        let ratio = (MAX_RENDER_PIXELS as f64 / pixels).sqrt();
        w *= ratio;
        h *= ratio;
    }
    Some(((w.round() as u32).max(1), (h.round() as u32).max(1)))
}

/// Finds case-insensitive matches in `full_text`, returning `(start_char, end_char)` ranges
/// safe for multi-byte UTF-8 strings and capped at `MAX_SEARCH_MATCHES_PER_PAGE`.
pub fn find_char_match_ranges(full_text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let query_lower = query.to_lowercase();
    let full_text_lower = full_text.to_lowercase();
    let mut ranges = Vec::new();
    let mut start_idx = 0;

    while let Some(pos) = full_text_lower[start_idx..].find(&query_lower) {
        let match_start = start_idx + pos;
        let match_end = match_start + query_lower.len();
        let char_start = full_text_lower[..match_start].chars().count();
        let char_end = full_text_lower[..match_end].chars().count();
        ranges.push((char_start, char_end));
        if ranges.len() >= MAX_SEARCH_MATCHES_PER_PAGE {
            break;
        }
        let step = full_text_lower[match_start..]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        start_idx = match_start + step;
    }

    ranges
}

/// Converts a PDF date string ("D:20240131143000+01'00'") into "2024-01-31 14:30:00".
/// Returns the input unchanged if it doesn't match the expected format.
pub fn format_pdf_date(raw: &str) -> String {
    let s = raw.strip_prefix("D:").unwrap_or(raw);
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() < 8 {
        return raw.to_string();
    }
    let part = |a: usize, b: usize, default: &str| -> String {
        digits.get(a..b).map(str::to_string).unwrap_or_else(|| default.to_string())
    };
    format!(
        "{}-{}-{} {}:{}:{}",
        part(0, 4, "0000"), part(4, 6, "01"), part(6, 8, "01"),
        part(8, 10, "00"), part(10, 12, "00"), part(12, 14, "00")
    )
}

/// qpdfview-style "Invert lightness": inverts HSL lightness while preserving hue and
/// saturation, so white paper becomes black and black text becomes white but colored
/// figures/highlights keep their hue (unlike a plain RGB invert, which turns red into cyan).
///
/// For HSL, L = (max + min) / 2. Adding k = 255 - max - min to every channel maps
/// L -> 1 - L while keeping (max - min) and channel differences (hence H and S) unchanged.
/// Every channel c lies in [min, max], so c + k lies in [255 - max, 255 - min]: no clamping needed.
pub fn invert_lightness_rgba(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let (r, g, b) = (px[0] as i32, px[1] as i32, px[2] as i32);
        let k = 255 - r.max(g).max(b) - r.min(g).min(b);
        px[0] = (r + k) as u8;
        px[1] = (g + k) as u8;
        px[2] = (b + k) as u8;
    }
}

/// Converts top-left normalized UV rect `(u0, v0, u1, v1)` into PDFium bottom-left
/// `(bottom, left, top, right)` coordinates in PDF points.
pub fn uv_rect_to_pdf_bounds(
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    page_w: f32,
    page_h: f32,
) -> (f32, f32, f32, f32) {
    let u_min = u0.min(u1).clamp(0.0, 1.0);
    let u_max = u0.max(u1).clamp(0.0, 1.0);
    let v_min = v0.min(v1).clamp(0.0, 1.0);
    let v_max = v0.max(v1).clamp(0.0, 1.0);
    let left = u_min * page_w;
    let right = u_max * page_w;
    let top = (1.0 - v_min) * page_h;
    let bottom = (1.0 - v_max) * page_h;
    (bottom, left, top, right)
}

#[cfg(test)]
mod tests {
    #[test]
    fn uv_rect_to_pdf_bounds_flips_y_and_clamps() {
        let (bottom, left, top, right) =
            super::uv_rect_to_pdf_bounds(0.25, 0.1, 0.75, 0.3, 600.0, 800.0);
        assert!((left - 150.0).abs() < 1e-3);
        assert!((right - 450.0).abs() < 1e-3);
        assert!((top - 720.0).abs() < 1e-3);
        assert!((bottom - 560.0).abs() < 1e-3);

        let (b2, l2, t2, r2) = super::uv_rect_to_pdf_bounds(-0.5, 1.5, 0.5, 0.5, 100.0, 200.0);
        assert_eq!((b2, l2, t2, r2), (0.0, 0.0, 100.0, 50.0));
    }
    use super::*;

    #[test]
    fn invert_lightness_swaps_black_and_white() {
        let mut px = [255, 255, 255, 255, 0, 0, 0, 255];
        invert_lightness_rgba(&mut px);
        assert_eq!(px, [0, 0, 0, 255, 255, 255, 255, 255]);
    }

    #[test]
    fn invert_lightness_preserves_hue() {
        // Pure red stays red (L = 0.5 is a fixed point); a plain RGB invert would give cyan.
        let mut px = [255, 0, 0, 255];
        invert_lightness_rgba(&mut px);
        assert_eq!(px, [255, 0, 0, 255]);
        // Light pink becomes dark red, not light cyan.
        let mut px = [255, 200, 200, 255];
        invert_lightness_rgba(&mut px);
        assert_eq!(px, [55, 0, 0, 255]);
    }

    #[test]
    fn formats_pdf_dates() {
        assert_eq!(format_pdf_date("D:20240131143000+01'00'"), "2024-01-31 14:30:00");
        assert_eq!(format_pdf_date("D:2024013"), "D:2024013");
        assert_eq!(format_pdf_date(""), "");
    }

    #[test]
    fn clamp_render_dimensions_caps_huge_and_rejects_invalid() {
        assert_eq!(clamp_render_dimensions(0.0, 100.0, 1.0), None);
        assert_eq!(clamp_render_dimensions(100.0, -5.0, 1.0), None);
        assert_eq!(clamp_render_dimensions(f32::NAN, 100.0, 1.0), None);

        let (w, h) = clamp_render_dimensions(14400.0, 14400.0, 10.0).unwrap();
        assert!(w <= MAX_RENDER_DIM && h <= MAX_RENDER_DIM);
        assert!((w as u64) * (h as u64) <= MAX_RENDER_PIXELS);
    }

    #[test]
    fn find_char_match_ranges_handles_multibyte_utf8() {
        let text = "Café 日本語 🚀 café";
        let ranges = find_char_match_ranges(text, "café");
        assert_eq!(ranges, vec![(0, 4), (11, 15)]);
        assert!(find_char_match_ranges(text, "").is_empty());
    }

    #[test]
    fn is_safe_external_uri_filters_schemes() {
        assert!(is_safe_external_uri("https://example.com"));
        assert!(is_safe_external_uri("http://example.com/a?b=1"));
        assert!(!is_safe_external_uri("file:///etc/passwd"));
        assert!(!is_safe_external_uri("javascript:alert(1)"));
        assert!(!is_safe_external_uri("cmd:calc"));
        assert!(!is_safe_external_uri("https://example.com/has space"));
        assert!(!is_safe_external_uri("https://"));
    }

    #[test]
    fn reflow_copied_text_unwraps_lines_and_dehyphenates() {
        let sample = "High King David signed the Treaty of Concord in the\r\n1970s, creating what has become the modern-day Parlia-\r\nment of Dream\u{00AD}ing and Dream\u{2011}\ning.\r\n\r\nSecond paragraph starts here\nand continues on the next line.";
        let out = super::reflow_copied_text(sample);
        assert_eq!(
            out,
            "High King David signed the Treaty of Concord in the 1970s, creating what has become the modern-day Parliament of Dreaming and Dreaming.\n\nSecond paragraph starts here and continues on the next line."
        );
    }

    #[test]
    fn sepia_tint_maps_white_to_cream_and_black_to_warm_ink() {
        let mut px = [255_u8, 255, 255, 255, 0, 0, 0, 255];
        super::apply_sepia_tint_rgba(&mut px);
        assert_eq!(&px[0..4], &[244, 236, 216, 255]);
        assert_eq!(&px[4..8], &[42, 34, 26, 255]);
    }
}

/// Applies a warm-paper sepia tint (`#F4ECD8` paper, `#2A221A` ink) to an RGBA buffer.
pub fn apply_sepia_tint_rgba(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        px[0] = (42 + (px[0] as u32 * 202) / 255) as u8;
        px[1] = (34 + (px[1] as u32 * 202) / 255) as u8;
        px[2] = (26 + (px[2] as u32 * 190) / 255) as u8;
    }
}

/// Reflows PDF-extracted text by unwrapping hard column line breaks and de-hyphenating
/// split words while preserving paragraph breaks.
pub fn reflow_copied_text(raw: &str) -> String {
    let normalized = raw
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{00AD}', "")
        .replace('\u{FFFE}', "");
    let lines: Vec<&str> = normalized.lines().map(|l| l.trim_end()).collect();
    let non_empty: Vec<usize> = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.chars().count())
        .collect();
    let max_len = non_empty.iter().copied().max().unwrap_or(0);
    let detect_short_para = non_empty.len() >= 3 && max_len >= 30;

    let mut out = String::with_capacity(normalized.len());
    let mut prev_len = 0usize;

    for raw_line in lines {
        let line = raw_line.trim_start();
        if line.is_empty() {
            if !out.is_empty() && !out.ends_with("\n\n") {
                if out.ends_with('\n') {
                    out.push('\n');
                } else {
                    out.push_str("\n\n");
                }
            }
            prev_len = 0;
            continue;
        }

        if !out.is_empty() && !out.ends_with('\n') {
            let ends_hyphen = out
                .chars()
                .last()
                .is_some_and(|c| matches!(c, '-' | '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2212}'));
            let starts_lower = line.chars().next().is_some_and(|c| c.is_lowercase());
            if ends_hyphen && starts_lower {
                out.pop();
            } else {
                let ends_sentence = out
                    .chars()
                    .last()
                    .is_some_and(|c| matches!(c, '.' | '!' | '?' | '"' | '”'));
                if detect_short_para && ends_sentence && prev_len * 100 < max_len * 82 {
                    out.push_str("\n\n");
                } else {
                    out.push(' ');
                }
            }
        }
        out.push_str(line);
        prev_len = line.chars().count();
    }
    out
}
