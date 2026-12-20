#![allow(dead_code)]
use crate::canvas::{CanvasMessage, DocumentCanvas, HighlightRect, PageSelection, ZoomMode};
use crate::db::{Annotation, Bookmark, DatabaseManager, PerFileSettings, TabState};
use crate::icons::{toolbar_icon, IconKind};
use crate::layout::ViewMode;
use crate::menu_overlay::MenuEntry;
use crate::pdf_backend::{OutlineItem, PageLinkTarget, PdfDocumentBackend, PdfOpenError};
use crate::print::{execute_print, list_printers, validate_page_range, PrintJob, PrintRangeMode};
use crate::settings::AppSettings;
use iced::widget::{button, canvas, checkbox, column, container, row, scrollable, text, text_input, tooltip, Id, Space};
use iced::{keyboard, Alignment, Background, Border, Color, Element, Event, Length, Shadow, Subscription, Task, Theme};
use std::path::PathBuf;
use std::sync::Arc;
use std::collections::HashSet;

#[derive(Default)]
struct NavHistory {
    back: Vec<usize>,
    forward: Vec<usize>,
}

impl NavHistory {
    fn record_jump(&mut self, from: usize, to: usize) {
        if from == to {
            return;
        }
        if self.back.last() != Some(&from) {
            self.back.push(from);
            if self.back.len() > 100 {
                self.back.remove(0);
            }
        }
        self.forward.clear();
    }

    fn go_back(&mut self, current: usize) -> Option<usize> {
        let prev = self.back.pop()?;
        self.forward.push(current);
        Some(prev)
    }

    fn go_forward(&mut self, current: usize) -> Option<usize> {
        let next = self.forward.pop()?;
        self.back.push(current);
        Some(next)
    }

    fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

pub struct Tab {
    path: PathBuf,
    backend: Arc<PdfDocumentBackend>,
    canvas: DocumentCanvas,
    current_page: usize,
    bookmarks: Vec<Bookmark>,
    annotations: Vec<Annotation>,
    outline: Vec<OutlineItem>,
    collapsed_outlines: HashSet<usize>,
    last_modified: Option<std::time::SystemTime>,
    reloading: bool,
    nav_history: NavHistory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileOption {
    Open,
    CloseActiveTab,
    Exit,
}

impl std::fmt::Display for FileOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileOption::Open => write!(f, "Open PDF File..."),
            FileOption::CloseActiveTab => write!(f, "Close Active Tab"),
            FileOption::Exit => write!(f, "Exit Application"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditOption {
    FindText,
    CommandHud,
}

impl std::fmt::Display for EditOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditOption::FindText => write!(f, "Find Text (Ctrl+F)"),
            EditOption::CommandHud => write!(f, "Command HUD Palette"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewOption {
    ZoomIn,
    ZoomOut,
    ZoomActual,
    ToggleContinuous,
    RotateLeft,
    RotateRight,
}

impl std::fmt::Display for ViewOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ViewOption::ZoomIn => write!(f, "Zoom In (+)"),
            ViewOption::ZoomOut => write!(f, "Zoom Out (-)"),
            ViewOption::ZoomActual => write!(f, "Actual Size (0)"),
            ViewOption::ToggleContinuous => write!(f, "Toggle Continuous"),
            ViewOption::RotateLeft => write!(f, "Rotate Left"),
            ViewOption::RotateRight => write!(f, "Rotate Right"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabsOption {
    Placeholder,
    SwitchTo(usize, String),
}

impl std::fmt::Display for TabsOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TabsOption::Placeholder => write!(f, "Tabs"),
            TabsOption::SwitchTo(idx, title) => write!(f, "{}. {}", idx + 1, title),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarksOption {
    Placeholder,
    AddCurrent,
    JumpTo(usize, String),
}

impl std::fmt::Display for BookmarksOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BookmarksOption::Placeholder => write!(f, "Bookmarks"),
            BookmarksOption::AddCurrent => write!(f, "+ Add Bookmark"),
            BookmarksOption::JumpTo(page, label) => write!(f, "Page {} ({})", page + 1, label),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpOption {
    Shortcuts,
}

impl std::fmt::Display for HelpOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HelpOption::Shortcuts => write!(f, "Keyboard Shortcuts"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveMenu {
    File,
    Edit,
    View,
    Tabs,
    Bookmarks,
    Help,
}

impl ActiveMenu {
    /// Menu bar order, left to right.
    pub const ALL: [ActiveMenu; 6] = [
        ActiveMenu::File, ActiveMenu::Edit, ActiveMenu::View,
        ActiveMenu::Tabs, ActiveMenu::Bookmarks, ActiveMenu::Help,
    ];

    pub fn title(self) -> &'static str {
        match self {
            ActiveMenu::File => "File",
            ActiveMenu::Edit => "Edit",
            ActiveMenu::View => "View",
            ActiveMenu::Tabs => "Tabs",
            ActiveMenu::Bookmarks => "Bookmarks",
            ActiveMenu::Help => "Help",
        }
    }
}

struct PresentationSnapshot {
    view_mode: ViewMode,
    continuous: bool,
    scale: f32,
    zoom_mode: ZoomMode,
    sidebar_visible: bool,
    fullscreen: bool,
}

struct PrintDialogState {
    printers: Vec<String>,
    selected_printer: Option<usize>,
    range_mode: PrintRangeMode,
    custom_range: String,
    copies: u32,
    error: Option<String>,
}

pub struct RpdfApp {
    settings: AppSettings,
    settings_path: PathBuf,
    tabs: Vec<Tab>,
    active_tab_index: Option<usize>,
    db: Option<DatabaseManager>,
    recent_files: Vec<PathBuf>,
    error_msg: Option<String>,
    hud_open: bool,
    hud_input: String,
    hud_results: Vec<String>,
    hud_selected_index: usize,
    hud_input_id: Id,
    search_open: bool,
    search_input: String,
    search_input_id: Id,
    search_no_matches: bool,
    // Page jump input box state
    page_input_value: String,
    page_input_id: Id,
    // UI layout visibility toggles
    pub active_menu: Option<ActiveMenu>,
    pub menu_selected_index: Option<usize>,
    pub toolbar_visible: bool,
    pub sidebar_visible: bool,
    pub fullscreen: bool,
    pub show_properties: bool,
    pub show_shortcuts: bool,
    pub show_preferences: bool,
    window_size: (f32, f32),
    modifiers: keyboard::Modifiers,
    file_hovering: bool,
    presentation: Option<PresentationSnapshot>,
    password_prompt_path: Option<PathBuf>,
    password_input: String,
    password_error: Option<String>,
    password_input_id: Id,
    text_select_mode: bool,
    status_notice: Option<String>,
    print_dialog: Option<PrintDialogState>,
    closed_tabs: Vec<PathBuf>,
    note_dialog_sel: Option<PageSelection>,
    note_input: String,
    note_input_id: Id,
    resize_deadline: Option<std::time::Instant>,
    selected_text_cache: Option<String>,
    context_menu_pos: Option<iced::Point>,
    ipc_inbox: Option<Arc<crate::ipc::IpcInbox>>,
    speech: Arc<crate::a11y::SpeechController>,
    kokoro_downloading: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    TriggerFilePicker,
    OpenFile(PathBuf),
    LoadSuccess(Arc<PdfDocumentBackend>, PathBuf),
    LoadError(String),
    ReloadActiveTab,
    CheckActiveFileChanged,
    ReloadSuccess(Arc<PdfDocumentBackend>, PathBuf, Option<std::time::SystemTime>),
    ReloadError(PathBuf, String, bool),
    PasswordRequired(PathBuf, bool),
    PasswordInputChanged(String),
    PasswordSubmit,
    PasswordCancel,
    ToggleTextSelectMode,
    CopySelection,
    SelectAllPage,
    ClearSelection,
    ToggleStatusFilePath,
    CopyActiveFilePath,
    ZoomIn,
    ZoomOut,
    ZoomActual,
    FitWidth,
    FitPage,
    WindowResized(u32, u32),
    ResizeTick,
    FileHovered,
    FileHoverLeft,
    FileDropped(PathBuf),
    ModifiersChanged(keyboard::Modifiers),
    MouseWheel(f32),
    ToggleContinuous,
    SetViewMode(ViewMode),
    ToggleInvertLightness,
    ToggleSepiaTint,
    ToggleUnwrapCopiedText,
    ToggleLightTheme,
    UiScaleUp,
    UiScaleDown,
    SetUiScale(f64),
    SetDefaultScaleMode(usize),
    CanvasAction(CanvasMessage),
    ToggleHud(String),
    HudInputChanged(String),
    HudSubmit,
    CloseError,
    KeyPressed(keyboard::Key, keyboard::Modifiers),
    NextPage,
    PrevPage,
    FirstPage,
    LastPage,
    NavigateBack,
    NavigateForward,
    Quit,
    // Tab switching
    SetActiveTab(usize),
    CloseTab(usize),
    NextTab,
    PrevTab,
    // Bookmarking
    AddBookmark,
    RemoveBookmark(usize),
    JumpToBookmark(usize),
    HudSelect(usize),
    // Text search messages
    ToggleSearch,
    SearchInputChanged(String),
    SearchSubmit,
    FindNext,
    FindPrev,
    // Rotation messages
    RotateRight,
    RotateLeft,
    // Page input box jump
    PageInputChanged(String),
    PageInputSubmit,
    FocusPageInput,
    // Outline collapse toggle
    ToggleOutlineCollapse(usize),
    // UI visibility toggles
    ToggleMenu(ActiveMenu),
    OpenMenu(ActiveMenu),
    CloseMenu,
    ToggleToolbar,
    ToggleSidebar,
    ToggleFullscreen,
    TogglePresentation,
    ToggleProperties,
    TogglePreferences,
    SetLightTheme(bool),
    SetHighContrast(bool),
    ToggleScreenReaderAnnouncements,
    SetTtsVoice(String),
    SetTtsSpeed(f32),
    DownloadKokoroVoice,
    KokoroDownloadFinished(Result<String, String>),
    ReadPageAloud,
    ReadSelectionAloud,
    StopReading,
    CopyPageText,
    ToggleDefaultContinuous,
    ToggleRestoreTabs,
    ToggleRestorePerFile,
    ToggleTrackRecent,
    OpenPrintDialog,
    ClosePrintDialog,
    PrintSelectPrinter(Option<usize>),
    PrintRangeModeChanged(PrintRangeMode),
    PrintCustomRangeChanged(String),
    PrintCopiesDelta(i32),
    PrintSubmit,
    PrintFinished(Result<String, String>),
    ReopenClosedTab,
    CloseOtherTabs,
    OpenContainingFolder,
    HighlightSelection,
    OpenNoteDialog,
    NoteInputChanged(String),
    NoteSubmit,
    NoteCancel,
    DeleteAnnotation(i64),
    CloseDialogs,
    CloseContextMenu,
    PollIpc,
    ExportAnnotations,
    ExportAnnotationsDone(Result<PathBuf, String>),
    ExportAnnotatedPdf,
    ExportAnnotatedPdfDone(Result<(PathBuf, usize), String>),
    // Menu Actions
    FileMenuSelected(FileOption),
    EditMenuSelected(EditOption),
    ViewMenuSelected(ViewOption),
    TabsMenuSelected(TabsOption),
    BookmarksMenuSelected(BookmarksOption),
    HelpMenuSelected(HelpOption),
}

// Custom container styling functions (iced 0.14)
fn toolbar_style(theme: &Theme) -> container::Style {
    let light = matches!(theme, Theme::Light);
    container::Style {
        background: Some(Background::Color(if light {
            Color::from_rgb(0.93, 0.93, 0.95)
        } else {
            Color::from_rgb(0.12, 0.12, 0.14)
        })),
        border: Border::default(),
        shadow: Shadow::default(),
        text_color: Some(if light { Color::from_rgb(0.12, 0.12, 0.14) } else { Color::WHITE }),
        snap: true,
    }
}

fn sidebar_style(theme: &Theme) -> container::Style {
    let light = matches!(theme, Theme::Light);
    container::Style {
        background: Some(Background::Color(if light {
            Color::from_rgb(0.96, 0.96, 0.97)
        } else {
            Color::from_rgb(0.08, 0.08, 0.1)
        })),
        border: Border::default(),
        shadow: Shadow::default(),
        text_color: Some(if light { Color::from_rgb(0.12, 0.12, 0.14) } else { Color::WHITE }),
        snap: true,
    }
}

fn tab_bar_style(theme: &Theme) -> container::Style {
    let light = matches!(theme, Theme::Light);
    container::Style {
        background: Some(Background::Color(if light {
            Color::from_rgb(0.88, 0.88, 0.91)
        } else {
            Color::from_rgb(0.16, 0.16, 0.18)
        })),
        border: Border::default(),
        shadow: Shadow::default(),
        text_color: Some(if light { Color::from_rgb(0.12, 0.12, 0.14) } else { Color::WHITE }),
        snap: true,
    }
}

fn presentation_backdrop_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::BLACK)),
        text_color: Some(Color::WHITE),
        ..Default::default()
    }
}

fn status_style(theme: &Theme) -> container::Style {
    let light = matches!(theme, Theme::Light);
    container::Style {
        background: Some(Background::Color(if light {
            Color::from_rgb(0.90, 0.90, 0.93)
        } else {
            Color::from_rgb(0.06, 0.06, 0.08)
        })),
        border: Border::default(),
        shadow: Shadow::default(),
        text_color: Some(if light { Color::from_rgb(0.30, 0.30, 0.34) } else { Color::from_rgb(0.6, 0.6, 0.6) }),
        snap: true,
    }
}

fn hud_style(theme: &Theme) -> container::Style {
    let light = matches!(theme, Theme::Light);
    container::Style {
        background: Some(Background::Color(if light {
            Color::from_rgb(0.98, 0.98, 0.99)
        } else {
            Color::from_rgb(0.10, 0.10, 0.12)
        })),
        border: Border {
            radius: 12.0.into(),
            width: 1.0,
            color: if light {
                Color::from_rgb(0.72, 0.72, 0.78)
            } else {
                Color::from_rgb(0.32, 0.32, 0.38)
            },
        },
        shadow: Shadow::default(),
        text_color: Some(if light { Color::from_rgb(0.10, 0.10, 0.12) } else { Color::WHITE }),
        snap: true,
    }
}

fn error_banner_style(theme: &Theme) -> container::Style {
    let light = matches!(theme, Theme::Light);
    container::Style {
        background: Some(Background::Color(if light {
            Color::from_rgb(0.98, 0.88, 0.88)
        } else {
            Color::from_rgb(0.45, 0.14, 0.14)
        })),
        border: Border {
            radius: 0.0.into(),
            width: 1.0,
            color: if light {
                Color::from_rgb(0.82, 0.30, 0.30)
            } else {
                Color::from_rgb(0.75, 0.25, 0.25)
            },
        },
        shadow: Shadow::default(),
        text_color: Some(if light { Color::from_rgb(0.45, 0.08, 0.08) } else { Color::WHITE }),
        snap: true,
    }
}

fn tab_card_style(active: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let light = matches!(theme, Theme::Light);
        let (bg, border, text_col) = match (light, active) {
            (false, true) => (
                Color::from_rgb(0.20, 0.21, 0.25),
                Color::from_rgb(0.32, 0.45, 0.72),
                Color::WHITE,
            ),
            (false, false) => (
                Color::from_rgb(0.11, 0.11, 0.13),
                Color::from_rgb(0.20, 0.20, 0.23),
                Color::from_rgb(0.68, 0.68, 0.72),
            ),
            (true, true) => (
                Color::from_rgb(0.98, 0.98, 0.99),
                Color::from_rgb(0.24, 0.48, 0.84),
                Color::from_rgb(0.10, 0.10, 0.12),
            ),
            (true, false) => (
                Color::from_rgb(0.84, 0.84, 0.88),
                Color::from_rgb(0.74, 0.74, 0.78),
                Color::from_rgb(0.32, 0.32, 0.36),
            ),
        };
        container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: iced::border::Radius {
                    top_left: 6.0,
                    top_right: 6.0,
                    bottom_right: 0.0,
                    bottom_left: 0.0,
                },
                width: 1.0,
                color: border,
            },
            shadow: Shadow::default(),
            text_color: Some(text_col),
            snap: true,
        }
    }
}

fn tooltip_style(theme: &Theme) -> container::Style {
    let light = matches!(theme, Theme::Light);
    container::Style {
        background: Some(Background::Color(if light {
            Color::from_rgb(0.98, 0.98, 0.99)
        } else {
            Color::from_rgb(0.10, 0.10, 0.12)
        })),
        border: Border {
            radius: 4.0.into(),
            width: 1.0,
            color: if light {
                Color::from_rgb(0.72, 0.72, 0.78)
            } else {
                Color::from_rgb(0.32, 0.32, 0.38)
            },
        },
        shadow: Shadow::default(),
        text_color: Some(if light { Color::from_rgb(0.10, 0.10, 0.12) } else { Color::WHITE }),
        snap: true,
    }
}

struct TreeChevron {
    collapsed: bool,
}

impl canvas::Program<Message> for TreeChevron {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let color = if matches!(theme, Theme::Light) {
            Color::from_rgb(0.35, 0.35, 0.42)
        } else {
            Color::from_rgb(0.70, 0.72, 0.78)
        };
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r = 3.5;
        let path = canvas::Path::new(|b| {
            if self.collapsed {
                // Right-pointing disclosure triangle
                b.move_to(iced::Point::new(cx - r * 0.6, cy - r));
                b.line_to(iced::Point::new(cx + r * 0.9, cy));
                b.line_to(iced::Point::new(cx - r * 0.6, cy + r));
                b.close();
            } else {
                // Down-pointing disclosure triangle
                b.move_to(iced::Point::new(cx - r, cy - r * 0.6));
                b.line_to(iced::Point::new(cx + r, cy - r * 0.6));
                b.line_to(iced::Point::new(cx, cy + r * 0.9));
                b.close();
            }
        });
        frame.fill(&path, color);
        vec![frame.into_geometry()]
    }
}

fn tab_close_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let light = matches!(theme, Theme::Light);
    match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(if light {
                Color::from_rgb(0.85, 0.22, 0.22)
            } else {
                Color::from_rgb(0.78, 0.20, 0.20)
            })),
            border: Border {
                radius: 12.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            text_color: Color::WHITE,
            shadow: Shadow::default(),
            snap: true,
        },
        _ => button::Style {
            background: None,
            border: Border {
                radius: 12.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            text_color: if light {
                Color::from_rgb(0.38, 0.38, 0.44)
            } else {
                Color::from_rgb(0.68, 0.68, 0.72)
            },
            shadow: Shadow::default(),
            snap: true,
        },
    }
}

fn modern_button_style(
    bg_color: Color,
    hover_bg: Color,
    text_color: Color,
    light_bg: Color,
    light_hover_bg: Color,
    light_text_color: Color,
    border_radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let light = matches!(theme, Theme::Light);
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => {
                if light { light_hover_bg } else { hover_bg }
            }
            _ => {
                if light { light_bg } else { bg_color }
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: border_radius.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            text_color: if light { light_text_color } else { text_color },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

impl RpdfApp {
    fn style_primary(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::from_rgb(0.18, 0.38, 0.72),
            Color::from_rgb(0.24, 0.46, 0.84),
            Color::WHITE,
            Color::from_rgb(0.18, 0.44, 0.80),
            Color::from_rgb(0.22, 0.50, 0.88),
            Color::WHITE,
            6.0,
        )(theme, status)
    }

    fn style_secondary(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::from_rgb(0.2, 0.2, 0.23),
            Color::from_rgb(0.28, 0.28, 0.32),
            Color::from_rgb(0.85, 0.85, 0.88),
            Color::from_rgb(0.84, 0.84, 0.88),
            Color::from_rgb(0.76, 0.76, 0.82),
            Color::from_rgb(0.12, 0.12, 0.14),
            6.0,
        )(theme, status)
    }

    fn style_active_tab(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::from_rgb(0.24, 0.24, 0.28),
            Color::from_rgb(0.3, 0.3, 0.35),
            Color::WHITE,
            Color::from_rgb(0.97, 0.97, 0.99),
            Color::WHITE,
            Color::from_rgb(0.10, 0.10, 0.12),
            4.0,
        )(theme, status)
    }

    fn style_inactive_tab(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::from_rgb(0.13, 0.13, 0.15),
            Color::from_rgb(0.18, 0.18, 0.2),
            Color::from_rgb(0.65, 0.65, 0.68),
            Color::from_rgb(0.82, 0.82, 0.86),
            Color::from_rgb(0.88, 0.88, 0.92),
            Color::from_rgb(0.32, 0.32, 0.36),
            4.0,
        )(theme, status)
    }

    fn style_sidebar_btn(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::TRANSPARENT,
            Color::from_rgb(0.18, 0.18, 0.22),
            Color::from_rgb(0.85, 0.85, 0.88),
            Color::TRANSPARENT,
            Color::from_rgb(0.86, 0.88, 0.92),
            Color::from_rgb(0.14, 0.14, 0.16),
            4.0,
        )(theme, status)
    }

    fn style_menu_btn(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::TRANSPARENT,
            Color::from_rgb(0.22, 0.22, 0.25),
            Color::from_rgb(0.9, 0.9, 0.92),
            Color::TRANSPARENT,
            Color::from_rgb(0.84, 0.86, 0.90),
            Color::from_rgb(0.12, 0.12, 0.14),
            3.0,
        )(theme, status)
    }

    fn style_sidebar_btn_active(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::from_rgb(0.18, 0.38, 0.72),
            Color::from_rgb(0.24, 0.46, 0.84),
            Color::WHITE,
            Color::from_rgb(0.18, 0.44, 0.80),
            Color::from_rgb(0.22, 0.50, 0.88),
            Color::WHITE,
            4.0,
        )(theme, status)
    }

    fn style_tab_label(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| {
            modern_button_style(
                Color::TRANSPARENT,
                Color::from_rgba(1.0, 1.0, 1.0, 0.06),
                if active { Color::WHITE } else { Color::from_rgb(0.68, 0.68, 0.72) },
                Color::TRANSPARENT,
                Color::from_rgba(0.0, 0.0, 0.0, 0.05),
                if active { Color::from_rgb(0.10, 0.10, 0.12) } else { Color::from_rgb(0.32, 0.32, 0.36) },
                4.0,
            )(theme, status)
        }
    }

    fn style_tab_close_btn(theme: &Theme, status: button::Status) -> button::Style {
        tab_close_button_style(theme, status)
    }

    fn style_close_btn(theme: &Theme, status: button::Status) -> button::Style {
        modern_button_style(
            Color::TRANSPARENT,
            Color::from_rgba(1.0, 0.2, 0.2, 0.2),
            Color::from_rgb(0.7, 0.7, 0.7),
            Color::TRANSPARENT,
            Color::from_rgba(0.9, 0.15, 0.15, 0.18),
            Color::from_rgb(0.35, 0.35, 0.40),
            3.0,
        )(theme, status)
    }
}

impl RpdfApp {
    pub fn new(flags: crate::AppFlags) -> (Self, Task<Message>) {
        let db_path = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("./"))
            .join("rubedopdf")
            .join("state.db");
        let db = DatabaseManager::open(db_path).ok();

        let initial_scale = flags.settings.main_window.clamped_ui_scale() as f32;
        let mut app = Self {
            settings: flags.settings,
            settings_path: flags.settings_path,
            tabs: Vec::new(),
            active_tab_index: None,
            db,
            recent_files: Vec::new(),
            error_msg: None,
            hud_open: false,
            hud_input: String::new(),
            hud_results: Vec::new(),
            hud_selected_index: 0,
            hud_input_id: Id::unique(),
            search_open: false,
            search_input: String::new(),
            search_input_id: Id::unique(),
            search_no_matches: false,
            page_input_value: "1".to_string(),
            page_input_id: Id::unique(),
            active_menu: None,
            menu_selected_index: None,
            toolbar_visible: true,
            sidebar_visible: true,
            fullscreen: false,
            show_properties: false,
            show_shortcuts: false,
            show_preferences: false,
            window_size: (1024.0 / initial_scale, 768.0 / initial_scale),
            modifiers: keyboard::Modifiers::default(),
            file_hovering: false,
            presentation: None,
            password_prompt_path: None,
            password_input: String::new(),
            password_error: None,
            password_input_id: Id::unique(),
            text_select_mode: false,
            status_notice: None,
            print_dialog: None,
            closed_tabs: Vec::new(),
            note_dialog_sel: None,
            note_input: String::new(),
            note_input_id: Id::unique(),
            resize_deadline: None,
            selected_text_cache: None,
            context_menu_pos: None,
            ipc_inbox: flags.ipc_inbox,
            speech: Arc::new(crate::a11y::SpeechController::new()),
            kokoro_downloading: false,
        };

        // Load CLI-specified target files if provided
        let mut startup_cmds = Vec::new();
        let target_files = flags.cli_args.parse_target_files();
        for target in target_files {
            if target.path.exists() {
                match PdfDocumentBackend::open_with_password(&target.path, None) {
                    Ok(backend) => {
                    let mut canvas = DocumentCanvas::new(12.0);
                    canvas.set_continuous(app.settings.document_view.default_continuous);
                    canvas.set_invert_lightness(app.settings.document_view.invert_lightness);
                    canvas.set_sepia_tint(app.settings.document_view.sepia_tint);
                    let backend_arc = Arc::new(backend);
                    canvas.load_document(backend_arc.clone());

                    let pfs = if app.settings.main_window.restore_per_file_settings {
                        app.db
                            .as_ref()
                            .and_then(|db_mgr| db_mgr.load_per_file_settings(&target.path.to_string_lossy()).ok())
                            .flatten()
                    } else {
                        None
                    };
                    let restored_page = pfs
                        .as_ref()
                        .map(|s| Self::apply_per_file_settings(&mut canvas, s))
                        .unwrap_or(0);

                    let bookmarks = app.db.as_ref()
                        .and_then(|db_mgr| db_mgr.load_bookmarks(&target.path.to_string_lossy().to_string()).ok())
                        .unwrap_or_default();
                    let annotations = app.db.as_ref()
                        .and_then(|db_mgr| db_mgr.load_annotations(&target.path.to_string_lossy()).ok())
                        .unwrap_or_default();
                    let outline = backend_arc.document_outline().unwrap_or_default();

                    let initial_page = target
                        .page
                        .map(|p| p.saturating_sub(1).min(canvas.page_count().saturating_sub(1)))
                        .unwrap_or(restored_page);

                    let last_modified = file_mtime(&target.path);
                    app.tabs.push(Tab {
                        path: target.path,
                        backend: backend_arc,
                        canvas,
                        current_page: initial_page,
                        bookmarks,
                        annotations,
                        outline,
                        collapsed_outlines: HashSet::new(),
                        last_modified,
                        reloading: false,
                        nav_history: NavHistory::default(),
                    });
                    }
                    Err(PdfOpenError::PasswordRequired) => {
                        app.password_prompt_path = Some(target.path);
                        startup_cmds.push(iced::widget::operation::focus(app.password_input_id.clone()));
                    }
                    Err(_) => {}
                }
            }
        }

        // Restore tab session from SQLite database
        let startup_command = Task::none();
        if app.settings.main_window.restore_tabs {
        if let Some(ref db_mgr) = app.db {
            if let Ok(saved_tabs) = db_mgr.load_tabs() {
                for tab_state in saved_tabs {
                    let path = PathBuf::from(&tab_state.file_path);
                    if path.exists() {
                        if let Ok(backend) = PdfDocumentBackend::open(&path) {
                            let mut canvas = DocumentCanvas::new(12.0);
                    canvas.set_invert_lightness(app.settings.document_view.invert_lightness);
                    canvas.set_sepia_tint(app.settings.document_view.sepia_tint);
                            let backend_arc = Arc::new(backend);
                            canvas.load_document(backend_arc.clone());
                            canvas.set_zoom(tab_state.scale_factor as f32);
                            canvas.set_continuous(tab_state.continuous_mode);
                            canvas.set_view_mode(ViewMode::from_db(tab_state.view_mode));
                            canvas.set_rotation(crate::canvas::PageRotation::from_degrees(tab_state.rotation));

                            // Load bookmarks, annotations and outline
                            let bookmarks = db_mgr.load_bookmarks(&tab_state.file_path).unwrap_or_default();
                            let annotations = db_mgr.load_annotations(&tab_state.file_path).unwrap_or_default();
                            let outline = backend_arc.document_outline().unwrap_or_default();

                            let restored_page = tab_state
                                .current_page
                                .min(canvas.page_count().saturating_sub(1));
                            let last_modified = file_mtime(&path);
                            app.tabs.push(Tab {
                                path,
                                backend: backend_arc,
                                canvas,
                                current_page: restored_page,
                                bookmarks,
                                annotations,
                                outline,
                                collapsed_outlines: HashSet::new(),
                                last_modified,
                                reloading: false,
                                nav_history: NavHistory::default(),
                            });
                        }
                    }
                }
            }
        }
        }

        app.refresh_recent_files();

        if !app.tabs.is_empty() {
            app.active_tab_index = Some(0);
            app.page_input_value = (app.tabs[0].current_page + 1).to_string();
        }

        let scroll_cmd = app.scroll_to_active_page();
        (app, Task::batch([startup_command, scroll_cmd, Task::batch(startup_cmds)]))
    }

    pub fn title(&self) -> String {
        match self.active_tab_index.and_then(|idx| self.tabs.get(idx)) {
            Some(tab) => format!(
                "rubedopdf  •  {} (Page {} of {})",
                tab.path.file_name().unwrap_or_default().to_string_lossy(),
                tab.current_page + 1,
                tab.canvas.page_count()
            ),
            None => "RubedoPDF  •  SumatraPDF Edition".to_string(),
        }
    }

    pub fn theme(&self) -> Theme {
        if self.settings.main_window.high_contrast {
            Theme::custom(
                "High Contrast".to_string(),
                iced::theme::Palette {
                    background: Color::BLACK,
                    text: Color::WHITE,
                    primary: Color::from_rgb(1.0, 0.83, 0.0),
                    success: Color::from_rgb(0.0, 1.0, 0.5),
                    warning: Color::from_rgb(1.0, 0.65, 0.0),
                    danger: Color::from_rgb(1.0, 0.25, 0.25),
                },
            )
        } else if self.settings.main_window.light_theme {
            Theme::Light
        } else {
            Theme::Dark
        }
    }

    pub fn scale_factor(&self) -> f32 {
        self.settings.main_window.clamped_ui_scale() as f32
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let events_sub = iced::event::listen_with(|event, status, _window_id| match event {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                use keyboard::key::Named;
                // A focused text input captures every key it receives. Only let through keys that
                // can't be text: Ctrl/Alt combos, function keys and Escape.
                let always = modifiers.command()
                    || modifiers.alt()
                    || matches!(
                        key,
                        keyboard::Key::Named(
                            Named::Escape
                                | Named::F1
                                | Named::F2
                                | Named::F3
                                | Named::F4
                                | Named::F5
                                | Named::F6
                                | Named::F7
                                | Named::F8
                                | Named::F9
                                | Named::F10
                                | Named::F11
                                | Named::F12
                        )
                    );
                (status == iced::event::Status::Ignored || always)
                    .then_some(Message::KeyPressed(key, modifiers))
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                Some(Message::ModifiersChanged(mods))
            }
            Event::Window(iced::window::Event::Resized(size)) => {
                Some(Message::WindowResized(size.width as u32, size.height as u32))
            }
            Event::Window(iced::window::Event::Focused) => Some(Message::CheckActiveFileChanged),
            Event::Window(iced::window::Event::FileHovered(_)) => Some(Message::FileHovered),
            Event::Window(iced::window::Event::FilesHoveredLeft) => Some(Message::FileHoverLeft),
            Event::Window(iced::window::Event::FileDropped(path)) => {
                Some(Message::FileDropped(path))
            }
            Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
                let y = match delta {
                    iced::mouse::ScrollDelta::Lines { y, .. } => y,
                    iced::mouse::ScrollDelta::Pixels { y, .. } => y,
                };
                (y != 0.0).then_some(Message::MouseWheel(y))
            }
            _ => None,
        });
        let mut subs = vec![events_sub];
        if self.active_tab().is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_secs(2))
                    .map(|_| Message::CheckActiveFileChanged),
            );
        }
        if self.resize_deadline.is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(60))
                    .map(|_| Message::ResizeTick),
            );
        }
        if self.ipc_inbox.is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(250))
                    .map(|_| Message::PollIpc),
            );
        }
        Subscription::batch(subs)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        // In continuous mode the scroll offset is absolute, so anything that changes page
        // geometry or swaps the visible document must scroll back to the current page.
        let reanchor = matches!(
            message,
            Message::SetActiveTab(_)
                | Message::NextTab
                | Message::PrevTab
                | Message::CloseTab(_)
                | Message::SetViewMode(_)
                | Message::ToggleContinuous
                | Message::ZoomIn
                | Message::ZoomOut
                | Message::ZoomActual
                | Message::FitWidth
                | Message::FitPage
                | Message::RotateLeft
                | Message::RotateRight
                | Message::LoadSuccess(..)
                | Message::ReloadSuccess(..)
        );
        let cmd = self.update_inner(message);
        if reanchor {
            Task::batch([cmd, self.scroll_to_active_page()])
        } else {
            cmd
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let active_tab = self.active_tab_index.and_then(|idx| self.tabs.get(idx));

        // Classic text menu bar (File / Edit / View / Tabs / Bookmarks / Help).
        let mut menu_row = row![].spacing(2).align_y(Alignment::Center);
        for menu in ActiveMenu::ALL {
            let style = if self.active_menu == Some(menu) {
                Self::style_sidebar_btn_active
            } else {
                Self::style_menu_btn
            };
            menu_row = menu_row.push(
                button(text(menu.title()).size(12.5))
                    .padding([3, 9])
                    .style(style)
                    .on_press(Message::ToggleMenu(menu)),
            );
        }
        let menu_bar_container = container(menu_row)
            .width(Length::Fill)
            .padding([2, 6])
            .style(toolbar_style);
        let open_menu = self.active_menu.and_then(|m| {
            let idx = ActiveMenu::ALL.iter().position(|&x| x == m)?;
            Some((idx, self.menu_entries(m)))
        });
        let menu_bar: Element<'_, Message> = crate::menu_bar_widget::MenuBarWidget::new(
            menu_bar_container,
            ActiveMenu::ALL.iter().map(|&m| Message::OpenMenu(m)).collect(),
            open_menu,
            self.menu_selected_index,
            Message::CloseMenu,
        )
        .into();

        // Graphical Multi-tab Bar
        let mut tab_row = row![].spacing(4).align_y(Alignment::Center);
        for (i, tab) in self.tabs.iter().enumerate() {
            let raw_title = tab.path.file_name().unwrap_or_default().to_string_lossy();
            let title_text = if raw_title.chars().count() > 34 {
                let truncated: String = raw_title.chars().take(33).collect();
                format!("{}…", truncated)
            } else {
                raw_title.to_string()
            };
            let is_active = Some(i) == self.active_tab_index;

            let title_btn = tooltip(
                button(text(title_text).size(12.0))
                    .padding([4, 8])
                    .style(Self::style_tab_label(is_active))
                    .on_press(Message::SetActiveTab(i)),
                text(format!("{}\n{}", raw_title, tab.path.to_string_lossy())).size(12.0),
                tooltip::Position::Bottom,
            )
            .style(tooltip_style);

            let close_btn = tooltip(
                button(
                    text("×")
                        .size(13.0)
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center),
                )
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(Self::style_tab_close_btn)
                .on_press(Message::CloseTab(i)),
                "Close tab (Ctrl+W)",
                tooltip::Position::Bottom,
            )
            .style(tooltip_style);

            let tab_card = iced::widget::mouse_area(
                container(
                    row![title_btn, close_btn]
                        .spacing(2)
                        .align_y(Alignment::Center),
                )
                .padding(iced::Padding { top: 2.0, right: 4.0, bottom: 2.0, left: 4.0 })
                .style(tab_card_style(is_active)),
            )
            .on_middle_release(Message::CloseTab(i));

            tab_row = tab_row.push(tab_card);
        }

        let tabs_scroll = scrollable(tab_row)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .width(Length::Shrink);

        let new_tab_btn = tooltip(
            button(text("+").size(14.0))
                .padding([3, 9])
                .style(Self::style_menu_btn)
                .on_press(Message::TriggerFilePicker),
            "Open PDF (Ctrl+O)",
            tooltip::Position::Bottom,
        )
        .style(tooltip_style);

        let tab_bar = container(
            row![tabs_scroll, new_tab_btn]
                .spacing(4)
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding(iced::Padding { top: 5.0, right: 8.0, bottom: 0.0, left: 8.0 })
        .style(tab_bar_style);

        // SumatraPDF-style compact navigation controls
        let total_pages_str = active_tab
            .map(|t| t.canvas.page_count().to_string())
            .unwrap_or_else(|| "0".to_string());
        let zoom_pct = active_tab
            .map(|t| (t.canvas.scale() * 100.0).round() as i32)
            .unwrap_or(100);
        let is_continuous = active_tab.map_or(false, |t| t.canvas.is_continuous());
        let is_inverted = self.settings.document_view.invert_lightness;

        let page_control_row = row![
            Self::tip(
                button(toolbar_icon(IconKind::PrevPage, false))
                    .padding([5, 7])
                    .style(Self::style_secondary)
                    .on_press(Message::PrevPage),
                "Previous page (P)",
            ),
            text_input("", &self.page_input_value)
                .id(self.page_input_id.clone())
                .on_input(Message::PageInputChanged)
                .on_submit(Message::PageInputSubmit)
                .padding(4)
                .width(Length::Fixed(42.0)),
            text(format!(" / {}", total_pages_str)).size(13.0),
            Self::tip(
                button(toolbar_icon(IconKind::NextPage, false))
                    .padding([5, 7])
                    .style(Self::style_secondary)
                    .on_press(Message::NextPage),
                "Next page (N)",
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let sep = || {
            container(Space::new().width(Length::Fixed(1.0)).height(Length::Fixed(18.0)))
                .padding([0, 3])
                .style(toolbar_style)
        };

        let toolbar_content = row![
            Self::tip(
                button(toolbar_icon(IconKind::Sidebar, self.sidebar_visible))
                    .padding([5, 7])
                    .style(if self.sidebar_visible {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::ToggleSidebar),
                "Toggle sidebar (F12)",
            ),
            sep(),
            page_control_row,
            sep(),
            Self::tip(
                button(toolbar_icon(IconKind::ZoomOut, false))
                    .padding([5, 7])
                    .style(Self::style_secondary)
                    .on_press(Message::ZoomOut),
                "Zoom out (-)",
            ),
            Self::tip(
                button(text(format!("{}%", zoom_pct)).size(12.5))
                    .padding([5, 8])
                    .style(Self::style_secondary)
                    .on_press(Message::ZoomActual),
                "Actual size (Ctrl+1)",
            ),
            Self::tip(
                button(toolbar_icon(IconKind::ZoomIn, false))
                    .padding([5, 7])
                    .style(Self::style_secondary)
                    .on_press(Message::ZoomIn),
                "Zoom in (+)",
            ),
            Self::tip(
                button(toolbar_icon(
                    IconKind::FitWidth,
                    active_tab.map(|t| t.canvas.zoom_mode()) == Some(ZoomMode::FitWidth),
                ))
                .padding([5, 7])
                .style(
                    if active_tab.map(|t| t.canvas.zoom_mode()) == Some(ZoomMode::FitWidth) {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    },
                )
                .on_press(Message::FitWidth),
                "Fit width (Ctrl+3)",
            ),
            Self::tip(
                button(toolbar_icon(
                    IconKind::FitPage,
                    active_tab.map(|t| t.canvas.zoom_mode()) == Some(ZoomMode::FitPage),
                ))
                .padding([5, 7])
                .style(
                    if active_tab.map(|t| t.canvas.zoom_mode()) == Some(ZoomMode::FitPage) {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    },
                )
                .on_press(Message::FitPage),
                "Fit page (Ctrl+2)",
            ),
            sep(),
            Self::tip(
                button(toolbar_icon(IconKind::Continuous, is_continuous))
                    .padding([5, 7])
                    .style(if is_continuous {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::ToggleContinuous),
                "Toggle continuous scroll (C)",
            ),
            Self::tip(
                button(toolbar_icon(IconKind::Invert, is_inverted))
                    .padding([5, 7])
                    .style(if is_inverted {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::ToggleInvertLightness),
                "Invert page lightness (Ctrl+I)",
            ),
            Self::tip(
                button(toolbar_icon(IconKind::RotateLeft, false))
                    .padding([5, 7])
                    .style(Self::style_secondary)
                    .on_press(Message::RotateLeft),
                "Rotate left (Ctrl+Shift+Left)",
            ),
            Self::tip(
                button(toolbar_icon(IconKind::RotateRight, false))
                    .padding([5, 7])
                    .style(Self::style_secondary)
                    .on_press(Message::RotateRight),
                "Rotate right (Ctrl+Shift+Right)",
            ),
            Space::new().width(Length::Fill),
            Self::tip(
                button(toolbar_icon(IconKind::SelectText, self.text_select_mode))
                    .padding([5, 7])
                    .style(if self.text_select_mode {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::ToggleTextSelectMode),
                "Toggle text select / pan (Middle-click on page, or Shift+Drag)",
            ),
            Self::tip(
                button(toolbar_icon(IconKind::Find, self.search_open))
                    .padding([5, 7])
                    .style(if self.search_open {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::ToggleSearch),
                "Find text (Ctrl+F)",
            ),
            Self::tip(
                button(toolbar_icon(IconKind::Bookmark, true))
                    .padding([5, 7])
                    .style(Self::style_primary)
                    .on_press(Message::AddBookmark),
                "Bookmark current page",
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center);

        let toolbar = container(toolbar_content)
            .width(Length::Fill)
            .padding([6, 8])
            .style(toolbar_style);

        // Text Search bar overlay panel
        let search_bar = if self.search_open {
            let mut search_row = row![
                text("Find:").size(13.0),
                text_input("Type text to search...", &self.search_input)
                    .id(self.search_input_id.clone())
                    .on_input(Message::SearchInputChanged)
                    .on_submit(Message::SearchSubmit)
                    .padding(6)
                    .width(Length::Fixed(240.0)),
                button(text("Find").size(12.0))
                    .padding([6, 12])
                    .style(Self::style_primary)
                    .on_press(Message::SearchSubmit),
                Self::tip(
                    button(text("Prev").size(12.0))
                        .padding([6, 10])
                        .style(Self::style_secondary)
                        .on_press(Message::FindPrev),
                    "Previous match (Shift+F3)",
                ),
                Self::tip(
                    button(text("Next").size(12.0))
                        .padding([6, 10])
                        .style(Self::style_secondary)
                        .on_press(Message::FindNext),
                    "Next match (F3)",
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if self.search_no_matches {
                search_row = search_row.push(
                    text("No matches")
                        .size(12.0)
                        .color(self.error_text_color()),
                );
            }

            search_row = search_row.push(Space::new().width(Length::Fill));
            search_row = search_row.push(
                button(
                    text("×")
                        .size(13.0)
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center),
                )
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(Self::style_tab_close_btn)
                .on_press(Message::ToggleSearch),
            );

            container(search_row)
                .width(Length::Fill)
                .padding([6, 12])
                .style(toolbar_style)
        } else {
            container(Space::new().height(Length::Fixed(0.0)))
        };

        // Get main view rendering active tab
        let main_view: Element<'_, Message> = match active_tab {
            Some(tab) => {
                let highlights: Vec<HighlightRect> = tab
                    .annotations
                    .iter()
                    .map(|a| HighlightRect {
                        page: a.page,
                        u0: a.u0,
                        v0: a.v0,
                        u1: a.u1,
                        v1: a.v1,
                        has_note: !a.note.is_empty(),
                    })
                    .collect();
                tab.canvas
                    .view(
                        tab.current_page,
                        self.viewport_size().0,
                        self.text_select_mode || self.modifiers.shift(),
                        &highlights,
                    )
                    .map(|action| Message::CanvasAction(action))
            }
            None => {
                let mut welcome = column![
                    text("Welcome to RubedoPDF").size(22.0),
                    text("Open or drag-and-drop a PDF to begin reading.")
                        .size(14.0)
                        .color(self.muted_text_color()),
                    button(text("Open PDF File...").size(13.5))
                        .padding([8, 16])
                        .style(Self::style_primary)
                        .on_press(Message::TriggerFilePicker),
                ]
                .spacing(12)
                .align_x(Alignment::Center);

                if !self.recent_files.is_empty() {
                    let mut recent_col = column![
                        Space::new().height(Length::Fixed(12.0)),
                        text("Recent Documents")
                            .size(14.0)
                            .color(self.accent_heading_color()),
                    ]
                    .spacing(6)
                    .align_x(Alignment::Center);

                    for path in self.recent_files.iter().take(8) {
                        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                        recent_col = recent_col.push(
                            button(
                                column![
                                    text(name).size(13.0),
                                    text(path.to_string_lossy().to_string())
                                        .size(11.0)
                                        .color(self.muted_text_color()),
                                ]
                                .spacing(2),
                            )
                            .width(Length::Fixed(420.0))
                            .padding([6, 12])
                            .style(Self::style_sidebar_btn)
                            .on_press(Message::OpenFile(path.clone())),
                        );
                    }
                    welcome = welcome.push(recent_col);
                }

                container(welcome)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .into()
            }
        };

        let main_view: Element<'_, Message> = if self.presentation.is_some() {
            container(main_view)
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(presentation_backdrop_style)
                .into()
        } else {
            main_view
        };

        // Main Viewport (Sidebar + Document Canvas Split)
        let sidebar: Element<'_, Message> = if self.sidebar_visible {
            match active_tab {
                Some(tab) => {
                    let mut sidebar_col = column![
                        row![
                            text("Document Outline")
                                .size(14.0)
                                .color(self.accent_heading_color()),
                            Space::new().width(Length::Fill),
                            tooltip(
                                button(
                                    text("×")
                                        .size(13.0)
                                        .align_x(iced::alignment::Horizontal::Center)
                                        .align_y(iced::alignment::Vertical::Center),
                                )
                                .width(Length::Fixed(24.0))
                                .height(Length::Fixed(24.0))
                                .padding(0)
                                .style(Self::style_tab_close_btn)
                                .on_press(Message::ToggleSidebar),
                                "Hide sidebar (F12)",
                                tooltip::Position::Bottom,
                            )
                            .style(tooltip_style),
                        ]
                        .align_y(Alignment::Center),
                        Space::new().height(Length::Fixed(6.0)),
                    ].spacing(4);

                    if tab.outline.is_empty() {
                        sidebar_col = sidebar_col.push(
                            text("No outline available.")
                                .size(12.0)
                                .color(self.muted_text_color())
                        );
                    } else {
                        let mut outline_list = column![].spacing(2);
                        let mut skip_above_depth: Option<usize> = None;
                        let active_outline_idx = tab
                            .outline
                            .iter()
                            .filter(|it| it.page_index <= tab.current_page)
                            .map(|it| it.index)
                            .last();

                        for item in &tab.outline {
                            if let Some(collapsed_depth) = skip_above_depth {
                                if item.depth > collapsed_depth {
                                    continue;
                                } else {
                                    skip_above_depth = None;
                                }
                            }

                            if tab.collapsed_outlines.contains(&item.index) {
                                skip_above_depth = Some(item.depth);
                            }

                            let indent_space = Space::new().width(Length::Fixed(item.depth as f32 * 12.0));

                            let collapse_element: Element<'_, Message> = if item.has_children {
                                let collapsed = tab.collapsed_outlines.contains(&item.index);
                                button(
                                    canvas(TreeChevron { collapsed })
                                        .width(Length::Fixed(12.0))
                                        .height(Length::Fixed(12.0)),
                                )
                                .width(Length::Fixed(24.0))
                                .height(Length::Fixed(24.0))
                                .padding(6)
                                .style(Self::style_menu_btn)
                                .on_press(Message::ToggleOutlineCollapse(item.index))
                                .into()
                            } else {
                                container(
                                    text("•")
                                        .size(11.0)
                                        .color(self.muted_text_color()),
                                )
                                .center_x(Length::Fixed(24.0))
                                .center_y(Length::Fixed(24.0))
                                .into()
                            };

                            let item_row = row![
                                indent_space,
                                collapse_element,
                                button(text(&item.title).size(11.5))
                                    .style(if active_outline_idx == Some(item.index) {
                                        Self::style_sidebar_btn_active
                                    } else {
                                        Self::style_sidebar_btn
                                    })
                                    .width(Length::Fill)
                                    .on_press(Message::JumpToBookmark(item.page_index))
                            ]
                            .align_y(Alignment::Center);

                            outline_list = outline_list.push(item_row);
                        }
                        sidebar_col = sidebar_col.push(outline_list);
                    }

                    sidebar_col = sidebar_col.push(Space::new().height(Length::Fixed(16.0)));
                    sidebar_col = sidebar_col.push(
                        text("Annotations")
                            .size(14.0)
                            .color(self.accent_heading_color()),
                    );
                    if tab.annotations.is_empty() {
                        sidebar_col = sidebar_col.push(
                            text("No highlights or notes.")
                                .size(12.0)
                                .color(self.muted_text_color()),
                        );
                    } else {
                        for a in &tab.annotations {
                            let label = if a.note.is_empty() {
                                format!("p. {}: Highlight", a.page + 1)
                            } else {
                                format!("p. {}: {}", a.page + 1, a.note)
                            };
                            let a_row = row![
                                button(text(label).size(12.5))
                                    .padding([6, 8])
                                    .width(Length::Fill)
                                    .style(Self::style_sidebar_btn)
                                    .on_press(Message::JumpToBookmark(a.page)),
                                button(
                                    text("×")
                                        .size(13.0)
                                        .align_x(iced::alignment::Horizontal::Center)
                                        .align_y(iced::alignment::Vertical::Center),
                                )
                                .width(Length::Fixed(24.0))
                                .height(Length::Fixed(24.0))
                                .padding(0)
                                .style(Self::style_sidebar_btn)
                                .on_press(Message::DeleteAnnotation(a.id)),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center);
                            sidebar_col = sidebar_col.push(a_row);
                        }
                    }
                    sidebar_col = sidebar_col.push(Space::new().height(Length::Fixed(10.0)));
                    sidebar_col = sidebar_col.push(
                        text("Bookmarks")
                            .size(14.0)
                            .color(self.accent_heading_color())
                    );
                    sidebar_col = sidebar_col.push(Space::new().height(Length::Fixed(6.0)));

                    if tab.bookmarks.is_empty() {
                        sidebar_col = sidebar_col.push(
                            text("No bookmarks added.")
                                .size(12.0)
                                .color(self.muted_text_color())
                        );
                    } else {
                        let mut bookmark_list = column![].spacing(3);
                        for b in &tab.bookmarks {
                            let page_idx = b.page;
                            bookmark_list = bookmark_list.push(
                                row![
                                    button(text(format!("•  Page {}", page_idx + 1)).size(12.0))
                                        .style(Self::style_sidebar_btn)
                                        .width(Length::Fill)
                                        .on_press(Message::JumpToBookmark(page_idx)),
                                    tooltip(
                                        button(
                                            text("×")
                                                .size(12.0)
                                                .align_x(iced::alignment::Horizontal::Center)
                                                .align_y(iced::alignment::Vertical::Center),
                                        )
                                        .width(Length::Fixed(24.0))
                                        .height(Length::Fixed(24.0))
                                        .padding(0)
                                        .style(Self::style_tab_close_btn)
                                        .on_press(Message::RemoveBookmark(page_idx)),
                                        "Remove bookmark",
                                        tooltip::Position::Bottom,
                                    )
                                    .style(tooltip_style),
                                ]
                                .spacing(2)
                                .align_y(Alignment::Center),
                            );
                        }
                        sidebar_col = sidebar_col.push(bookmark_list);
                    }

                    let scroll_sidebar = scrollable(sidebar_col)
                        .height(Length::Fill);

                    container(scroll_sidebar)
                        .width(Length::Fixed(260.0))
                        .height(Length::Fill)
                        .padding(12)
                        .style(sidebar_style)
                        .into()
                }
                None => container(Space::new().width(Length::Fixed(0.0))).into(),
            }
        } else {
            container(Space::new().width(Length::Fixed(0.0))).into()
        };

        let viewport_split = row![
            sidebar,
            main_view
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        // Status Bar
        let status_bar_content = match active_tab {
            Some(tab) => {
                let left_widget: Element<'_, Message> = if self.file_hovering {
                    text("Drop PDF file to open...").size(12.0).into()
                } else if let Some(ref notice) = self.status_notice {
                    text(notice.as_str()).size(12.0).into()
                } else if tab.canvas.has_selection() {
                    let preview_label = match self.selected_text_cache.as_deref() {
                        Some(s) if !s.trim().is_empty() => {
                            let collapsed: String =
                                s.split_whitespace().collect::<Vec<_>>().join(" ");
                            let char_count = s.chars().count();
                            let snippet: String = if collapsed.chars().count() > 45 {
                                let mut t: String = collapsed.chars().take(44).collect();
                                t.push('…');
                                t
                            } else {
                                collapsed
                            };
                            format!("\"{}\" ({} chars)", snippet, char_count)
                        }
                        _ => "No selectable text".to_string(),
                    };
                    row![
                        text(preview_label).size(12.0),
                        button(text("Copy").size(11.5))
                            .padding([2, 8])
                            .style(Self::style_primary)
                            .on_press(Message::CopySelection),
                        button(text("Read Aloud").size(11.5))
                            .padding([2, 8])
                            .style(Self::style_secondary)
                            .on_press(Message::ReadSelectionAloud),
                        button(text("Highlight").size(11.5))
                            .padding([2, 8])
                            .style(Self::style_secondary)
                            .on_press(Message::HighlightSelection),
                        button(text("Note").size(11.5))
                            .padding([2, 8])
                            .style(Self::style_secondary)
                            .on_press(Message::OpenNoteDialog),
                        button(
                            text("×")
                                .size(13.0)
                                .align_x(iced::alignment::Horizontal::Center)
                                .align_y(iced::alignment::Vertical::Center),
                        )
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .padding(0)
                        .style(Self::style_tab_close_btn)
                        .on_press(Message::ClearSelection),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into()
                } else if self.text_select_mode {
                    text("Text Select mode — drag to select, Ctrl+C to copy")
                        .size(12.0)
                        .into()
                } else if self.settings.main_window.show_file_path_in_status {
                    let full_path = tab.path.to_string_lossy().to_string();
                    let display_path = truncate_path_left(&full_path, 72);
                    tooltip(
                        button(text(display_path).size(12.0))
                            .padding([1, 4])
                            .style(Self::style_sidebar_btn)
                            .on_press(Message::CopyActiveFilePath),
                        text(format!("{}\n(Click to copy path)", full_path)).size(12.0),
                tooltip::Position::Top,
                    )
                    .style(tooltip_style)
                    .into()
                } else {
                    text("RubedoPDF  v0.2.2").size(12.0).into()
                };
                row![
                left_widget,
                Space::new().width(Length::Fill),
                text(format!(
                    "Page {}/{}",
                    tab.current_page + 1,
                    tab.canvas.page_count()
                ))
                .size(12.0),
                Space::new().width(Length::Fixed(20.0)),
                text(format!(
                    "{}{}",
                    tab.canvas.view_mode().label(),
                    if tab.canvas.is_continuous() { ", Continuous" } else { "" }
                ))
                .size(12.0),
                Space::new().width(Length::Fixed(20.0)),
                text(format!(
                    "Zoom: {}%",
                    (tab.canvas.scale() * 100.0).round() as i32
                ))
                .size(12.0),
                Space::new().width(Length::Fixed(20.0)),
                text(if self.settings.document_view.invert_lightness {
                    "Inverted"
                } else if self.settings.document_view.sepia_tint {
                    "Sepia"
                } else {
                    ""
                })
                .size(12.0),
            ]
            }
            None => row![
                text("RubedoPDF  v0.2.2")
                    .size(12.0)
            ],
        }
        .align_y(Alignment::Center);

        let status_bar = container(status_bar_content)
            .width(Length::Fill)
            .padding([6, 16])
            .style(status_style);

        // Layout Assembly: keep `viewport_split` at a fixed child index (1) in `main_col`
        // so toggling top bars (selection, search, toolbar, error) never resets scroll state.
        let mut top_chrome = column![];

        if !self.fullscreen {
            top_chrome = top_chrome.push(menu_bar);
            top_chrome = top_chrome.push(tab_bar);

            if self.toolbar_visible && active_tab.is_some() {
                top_chrome = top_chrome.push(toolbar);
            }
            if self.search_open {
                top_chrome = top_chrome.push(search_bar);
            }
        }

        if let Some(ref err) = self.error_msg {
            top_chrome = top_chrome.push(
                container(
                    row![
                        text(format!("Error: {}", err)).size(13.0),
                        Space::new().width(Length::Fill),
                        button(text("Dismiss").size(12.0))
                            .padding([4, 10])
                            .style(Self::style_close_btn)
                            .on_press(Message::CloseError),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 14])
                .style(error_banner_style),
            );
        }

        let mut main_col = column![top_chrome, viewport_split];

        if !self.fullscreen {
            main_col = main_col.push(status_bar);
        }

        let base: Element<'_, Message> = main_col.into();
        let base: Element<'_, Message> = crate::menu_bar_widget::ContextMenuHost::new(
            base,
            self.context_menu_pos
                .map(|p| (p, self.context_menu_entries())),
            Message::CloseContextMenu,
            |p| Message::CanvasAction(CanvasMessage::ContextMenuRequested(p.x, p.y)),
        )
        .into();
        match self.dialog_view() {
            Some(dialog) => crate::modal::Modal::new(base, dialog).on_blur(Message::CloseDialogs).into(),
            None => base,
        }
    }
}

impl RpdfApp {
    fn update_inner(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TriggerFilePicker => {
                let start_dir = self
                    .settings
                    .main_window
                    .last_open_dir
                    .as_deref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
                    .or_else(|| {
                        self.active_tab()
                            .and_then(|t| t.path.parent().map(PathBuf::from))
                            .filter(|p| p.is_dir())
                    });
                return Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new()
                            .set_title("Open PDF Document")
                            .add_filter("PDF files", &["pdf"]);
                        if let Some(dir) = start_dir {
                            dialog = dialog.set_directory(dir);
                        }
                        dialog
                            .pick_file()
                            .await
                            .map(|handle| handle.path().to_owned())
                    },
                    |opt_path| match opt_path {
                        Some(path) => Message::OpenFile(path),
                        None => Message::CloseError,
                    },
                );
            }
            Message::OpenFile(path) => {
                self.error_msg = None;
                let path_clone = path.clone();
                return Task::perform(
                    async move {
                        match PdfDocumentBackend::open_with_password(&path_clone, None) {
                            Ok(backend) => Message::LoadSuccess(Arc::new(backend), path_clone),
                            Err(PdfOpenError::PasswordRequired) => {
                                Message::PasswordRequired(path_clone, false)
                            }
                            Err(PdfOpenError::Other(e)) => Message::LoadError(e),
                        }
                    },
                    |msg| msg,
                );
            }
            Message::LoadSuccess(backend, path) => {
                self.password_prompt_path = None;
                self.password_input.clear();
                self.password_error = None;
                if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
                    let dir_str = parent.to_string_lossy().to_string();
                    if self.settings.main_window.last_open_dir.as_deref() != Some(dir_str.as_str()) {
                        self.settings.main_window.last_open_dir = Some(dir_str);
                        let _ = self.settings.save(&self.settings_path);
                    }
                }
                // Prevent opening duplicate tabs
                for (idx, tab) in self.tabs.iter().enumerate() {
                    if tab.path == path {
                        self.active_tab_index = Some(idx);
                        self.page_input_value = (tab.current_page + 1).to_string();
                        return Task::none();
                    }
                }

                let mut canvas = DocumentCanvas::new(12.0);
                canvas.set_continuous(self.settings.document_view.default_continuous);
                canvas.set_invert_lightness(self.settings.document_view.invert_lightness);
                canvas.set_sepia_tint(self.settings.document_view.sepia_tint);
                canvas.load_document(backend.clone());

                let pfs = if self.settings.main_window.restore_per_file_settings {
                    self.db
                        .as_ref()
                        .and_then(|db_mgr| db_mgr.load_per_file_settings(&path.to_string_lossy()).ok())
                        .flatten()
                } else {
                    None
                };
                let initial_page = pfs
                    .as_ref()
                    .map(|s| Self::apply_per_file_settings(&mut canvas, s))
                    .unwrap_or_else(|| {
                        self.apply_default_zoom_to_canvas(&mut canvas, 0);
                        0
                    });

                let bookmarks = self.db.as_ref()
                    .and_then(|db_mgr| db_mgr.load_bookmarks(&path.to_string_lossy().to_string()).ok())
                    .unwrap_or_default();
                let annotations = self.db.as_ref()
                    .and_then(|db_mgr| db_mgr.load_annotations(&path.to_string_lossy()).ok())
                    .unwrap_or_default();
                let outline = backend.document_outline().unwrap_or_default();

                let last_modified = file_mtime(&path);
                let new_tab = Tab {
                    path,
                    backend,
                    canvas,
                    current_page: initial_page,
                    bookmarks,
                    annotations,
                    outline,
                    collapsed_outlines: HashSet::new(),
                    last_modified,
                    reloading: false,
                    nav_history: NavHistory::default(),
                };

                self.tabs.push(new_tab);
                self.active_tab_index = Some(self.tabs.len() - 1);
                self.page_input_value = (initial_page + 1).to_string();
                self.save_session();
                self.refresh_recent_files();
            }
            Message::LoadError(err) => {
                self.error_msg = Some(err);
            }
            Message::ReloadActiveTab => {
                let Some(idx) = self.active_tab_index else {
                    return Task::none();
                };
                let Some(tab) = self.tabs.get_mut(idx) else {
                    return Task::none();
                };
                if tab.reloading {
                    return Task::none();
                }
                tab.reloading = true;
                self.error_msg = None;
                let path = tab.path.clone();
                let mtime = file_mtime(&path);
                return Task::perform(
                    async move {
                        match PdfDocumentBackend::open(&path) {
                            Ok(backend) => Message::ReloadSuccess(Arc::new(backend), path, mtime),
                            Err(e) => Message::ReloadError(path, e, false),
                        }
                    },
                    |msg| msg,
                );
            }
            Message::CheckActiveFileChanged => {
                let Some(idx) = self.active_tab_index else {
                    return Task::none();
                };
                let Some(tab) = self.tabs.get_mut(idx) else {
                    return Task::none();
                };
                if tab.reloading {
                    return Task::none();
                }
                if let Some(mtime) = file_mtime(&tab.path) {
                    if Some(mtime) != tab.last_modified {
                        tab.reloading = true;
                        let path = tab.path.clone();
                        return Task::perform(
                            async move {
                                match PdfDocumentBackend::open(&path) {
                                    Ok(backend) => {
                                        Message::ReloadSuccess(Arc::new(backend), path, Some(mtime))
                                    }
                                    Err(e) => Message::ReloadError(path, e, true),
                                }
                            },
                            |msg| msg,
                        );
                    }
                }
            }
            Message::ReloadSuccess(backend, path, mtime) => {
                let mut active_page_update = None;
                for (i, tab) in self.tabs.iter_mut().enumerate() {
                    if tab.path == path {
                        tab.reloading = false;
                        tab.last_modified = mtime.or_else(|| file_mtime(&tab.path));
                        tab.canvas.reload_document(backend.clone());
                        tab.outline = backend.document_outline().unwrap_or_default();
                        tab.backend = backend;
                        tab.current_page = tab.current_page.min(tab.canvas.page_count().saturating_sub(1));
                        if Some(i) == self.active_tab_index {
                            active_page_update = Some((tab.current_page + 1).to_string());
                        }
                        break;
                    }
                }
                if let Some(p) = active_page_update {
                    self.page_input_value = p;
                }
            }
            Message::ReloadError(path, err, silent) => {
                for tab in &mut self.tabs {
                    if tab.path == path {
                        tab.reloading = false;
                        break;
                    }
                }
                if !silent {
                    self.error_msg = Some(err);
                }
            }
            Message::PasswordRequired(path, wrong_password) => {
                self.password_prompt_path = Some(path);
                self.password_input.clear();
                self.password_error = wrong_password
                    .then(|| "Incorrect password. Please try again.".to_string());
                return iced::widget::operation::focus(self.password_input_id.clone());
            }
            Message::PasswordInputChanged(val) => {
                self.password_input = val;
            }
            Message::PasswordSubmit => {
                if let Some(path) = self.password_prompt_path.clone() {
                    let pwd = std::mem::take(&mut self.password_input);
                    return Task::perform(
                        async move {
                            match PdfDocumentBackend::open_with_password(&path, Some(&pwd)) {
                                Ok(backend) => Message::LoadSuccess(Arc::new(backend), path),
                                Err(PdfOpenError::PasswordRequired) => {
                                    Message::PasswordRequired(path, true)
                                }
                                Err(PdfOpenError::Other(e)) => Message::LoadError(e),
                            }
                        },
                        |msg| msg,
                    );
                }
            }
            Message::PasswordCancel => {
                self.password_prompt_path = None;
                self.password_input.clear();
                self.password_error = None;
            }
            Message::ZoomIn => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.zoom_in();
                    }
                }
                self.save_session();
            }
            Message::ZoomOut => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.zoom_out();
                    }
                }
                self.save_session();
            }
            Message::ZoomActual => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.set_zoom(1.0);
                    }
                }
                self.save_session();
            }
            Message::FitWidth => {
                let (vw, _) = self.viewport_size();
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        let page = tab.current_page;
                        tab.canvas.fit_width(page, vw);
                    }
                }
                self.save_session();
            }
            Message::FitPage => {
                let (vw, vh) = self.viewport_size();
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        let page = tab.current_page;
                        tab.canvas.fit_page(page, vw, vh);
                    }
                }
                self.save_session();
            }
            Message::WindowResized(w, h) => {
                self.window_size = (w as f32, h as f32);
                return self.reapply_active_fit_mode_live();
            }
            Message::ResizeTick => {
                if let Some(deadline) = self.resize_deadline {
                    if std::time::Instant::now() >= deadline {
                        self.resize_deadline = None;
                        if let Some(idx) = self.active_tab_index {
                            if let Some(tab) = self.tabs.get_mut(idx) {
                                tab.canvas.refresh_render_cache();
                            }
                        }
                    }
                }
            }
            Message::FileHovered => {
                self.file_hovering = true;
            }
            Message::FileHoverLeft => {
                self.file_hovering = false;
            }
            Message::FileDropped(path) => {
                self.file_hovering = false;
                if !path.is_file() || !is_pdf_extension(&path) {
                    self.error_msg = Some("Only PDF files can be opened via drag-and-drop.".to_string());
                    return Task::none();
                }
                let canon = std::fs::canonicalize(&path).ok();
                if let Some(existing_idx) = self.tabs.iter().position(|t| {
                    if let (Some(ref c), Ok(tc)) = (&canon, std::fs::canonicalize(&t.path)) {
                        c == &tc
                    } else {
                        t.path == path
                    }
                }) {
                    return self.update(Message::SetActiveTab(existing_idx));
                }
                return self.update(Message::OpenFile(path));
            }
            Message::ModifiersChanged(mods) => {
                self.modifiers = mods;
            }
            Message::MouseWheel(y) => {
                if self.modifiers.command() && self.active_tab().is_some() {
                    return self.update(if y > 0.0 {
                        Message::ZoomIn
                    } else {
                        Message::ZoomOut
                    });
                }
            }
            Message::ToggleContinuous => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        let c = tab.canvas.is_continuous();
                        tab.canvas.set_continuous(!c);
                    }
                }
                self.save_session();
            }
            Message::ToggleInvertLightness => {
                self.settings.document_view.invert_lightness = !self.settings.document_view.invert_lightness;
                let on = self.settings.document_view.invert_lightness;
                if on {
                    self.settings.document_view.sepia_tint = false;
                }
                let sepia = self.settings.document_view.sepia_tint;
                for tab in &mut self.tabs {
                    tab.canvas.set_invert_lightness(on);
                    tab.canvas.set_sepia_tint(sepia);
                }
                let _ = self.settings.save(&self.settings_path);
            }
            Message::ToggleSepiaTint => {
                self.settings.document_view.sepia_tint = !self.settings.document_view.sepia_tint;
                let sepia = self.settings.document_view.sepia_tint;
                if sepia {
                    self.settings.document_view.invert_lightness = false;
                }
                let inv = self.settings.document_view.invert_lightness;
                for tab in &mut self.tabs {
                    tab.canvas.set_sepia_tint(sepia);
                    tab.canvas.set_invert_lightness(inv);
                }
                let _ = self.settings.save(&self.settings_path);
            }
            Message::ToggleUnwrapCopiedText => {
                self.settings.document_view.unwrap_copied_text =
                    !self.settings.document_view.unwrap_copied_text;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::ToggleLightTheme => {
                self.settings.main_window.light_theme = !self.settings.main_window.light_theme;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::UiScaleUp => {
                let cur = self.settings.main_window.clamped_ui_scale();
                let next = crate::settings::UI_SCALE_STEPS
                    .iter()
                    .copied()
                    .find(|&s| s > cur + 1e-6)
                    .unwrap_or(crate::settings::UI_SCALE_MAX);
                self.apply_ui_scale(next);
                return self.reapply_active_fit_mode();
            }
            Message::UiScaleDown => {
                let cur = self.settings.main_window.clamped_ui_scale();
                let prev = crate::settings::UI_SCALE_STEPS
                    .iter()
                    .copied()
                    .rfind(|&s| s < cur - 1e-6)
                    .unwrap_or(crate::settings::UI_SCALE_MIN);
                self.apply_ui_scale(prev);
                return self.reapply_active_fit_mode();
            }
            Message::SetUiScale(s) => {
                self.apply_ui_scale(s);
                return self.reapply_active_fit_mode();
            }
            Message::SetDefaultScaleMode(mode) => {
                self.settings.document_view.default_scale_mode = mode;
                let _ = self.settings.save(&self.settings_path);
                return match mode {
                    1 => self.update(Message::FitWidth),
                    2 => self.update(Message::FitPage),
                    _ => self.update(Message::ZoomActual),
                };
            }
            Message::SetViewMode(mode) => {
                let (vw, vh) = self.viewport_size();
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.set_view_mode(mode);
                        tab.canvas.apply_fit_mode(tab.current_page, vw, vh);
                    }
                }
                self.save_session();
            }
            Message::CanvasAction(CanvasMessage::Scrolled(x_offset, y_offset)) => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.set_scroll_offset(x_offset, y_offset);
                        let active_page = tab.canvas.page_at_offset(y_offset);
                        if active_page != tab.current_page {
                            tab.current_page = active_page;
                            self.page_input_value = (active_page + 1).to_string();
                            if let Some(ref db_mgr) = self.db {
                                Self::save_tab_per_file(db_mgr, tab);
                            }
                        }
                    }
                }
            }
            Message::CanvasAction(CanvasMessage::PanDelta(dx, dy)) => {
                let (vw, vh) = self.viewport_size();
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        let cmd = tab
                            .canvas
                            .pan_by(tab.current_page, dx, dy, vw, vh)
                            .map(Message::CanvasAction);
                        if tab.canvas.is_continuous() {
                            let active_page = tab.canvas.page_at_offset(tab.canvas.scroll_y());
                            if active_page != tab.current_page {
                                tab.current_page = active_page;
                                self.page_input_value = (active_page + 1).to_string();
                            }
                        }
                        return cmd;
                    }
                }
            }
            Message::CanvasAction(CanvasMessage::PageClicked { page, u, v }) => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.set_selection(None);
                    }
                }
                let target = self
                    .active_tab()
                    .and_then(|t| t.canvas.link_at_uv(page, u, v));
                match target {
                    Some(PageLinkTarget::InternalPage(dest)) => {
                        return self.go_to_page(dest);
                    }
                    Some(PageLinkTarget::ExternalUri(uri)) => {
                        open_external_uri(&uri);
                    }
                    None => {}
                }
            }
            Message::CanvasAction(CanvasMessage::SelectionUpdated(sel)) => {
                self.status_notice = None;
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.set_selection(sel);
                        self.selected_text_cache = tab.canvas.selected_text();
                    }
                }
            }
            Message::CanvasAction(CanvasMessage::WordSelectAt { page, u, v }) => {
                self.status_notice = None;
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.select_word_at_uv(page, u, v);
                        self.selected_text_cache = tab.canvas.selected_text();
                    }
                }
            }
            Message::CanvasAction(CanvasMessage::ToggleTextSelectMode) => {
                return self.update(Message::ToggleTextSelectMode);
            }
            Message::CanvasAction(CanvasMessage::ContextMenuRequested(x, y)) => {
                self.active_menu = None;
                self.menu_selected_index = None;
                self.context_menu_pos = Some(iced::Point::new(x, y));
            }
            Message::CloseContextMenu => {
                self.context_menu_pos = None;
            }
            Message::PollIpc => {
                let Some(ref inbox) = self.ipc_inbox else {
                    return Task::none();
                };
                let focus = inbox
                    .focus_requested
                    .swap(false, std::sync::atomic::Ordering::SeqCst);
                let paths: Vec<PathBuf> = inbox
                    .paths
                    .lock()
                    .map(|mut q| std::mem::take(&mut *q))
                    .unwrap_or_default();
                let mut tasks = Vec::new();
                let had_paths = !paths.is_empty();
                for path in paths {
                    tasks.push(self.update(Message::FileDropped(path)));
                }
                if focus || had_paths {
                    tasks.push(iced::window::oldest().and_then(iced::window::gain_focus));
                }
                return Task::batch(tasks);
            }
            Message::ExportAnnotations => {
                let Some(tab) = self.active_tab() else {
                    return Task::none();
                };
                let title = tab
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let stem = tab
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let suggested = format!("{}-notes.md", stem);
                let start_dir = tab
                    .path
                    .parent()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir());
                let md = format_annotations_markdown(&title, &tab.bookmarks, &tab.annotations);
                return Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new()
                            .set_title("Export Annotations to Markdown")
                            .set_file_name(&suggested)
                            .add_filter("Markdown", &["md"]);
                        if let Some(dir) = start_dir {
                            dialog = dialog.set_directory(dir);
                        }
                        let Some(handle) = dialog.save_file().await else {
                            return Err(String::new());
                        };
                        let path = handle.path().to_owned();
                        std::fs::write(&path, md)
                            .map(|_| path)
                            .map_err(|e| e.to_string())
                    },
                    Message::ExportAnnotationsDone,
                );
            }
            Message::ExportAnnotationsDone(res) => match res {
                Ok(p) => {
                    self.status_notice = Some(format!(
                        "Exported notes to {}",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
                Err(e) if !e.is_empty() => {
                    self.error_msg = Some(format!("Export failed: {}", e));
                }
                Err(_) => {}
            }
            Message::ExportAnnotatedPdf => {
                let Some(tab) = self.active_tab() else {
                    return Task::none();
                };
                if tab.annotations.is_empty() {
                    self.status_notice = Some("No highlights or notes to export".to_string());
                    return Task::none();
                }
                let source_path = tab.path.clone();
                let annotations = tab.annotations.clone();
                let stem = tab
                    .path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let suggested = format!("{}-annotated.pdf", stem);
                let start_dir = tab
                    .path
                    .parent()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir());
                return Task::perform(
                    async move {
                        let mut dialog = rfd::AsyncFileDialog::new()
                            .set_title("Export Annotated PDF")
                            .set_file_name(&suggested)
                            .add_filter("PDF Document", &["pdf"]);
                        if let Some(dir) = start_dir {
                            dialog = dialog.set_directory(dir);
                        }
                        let Some(handle) = dialog.save_file().await else {
                            return Err(String::new());
                        };
                        let dest_path = handle.path().to_owned();
                        std::thread::spawn(move || {
                            crate::pdf_backend::PdfDocumentBackend::export_annotated_pdf(
                                &source_path,
                                &annotations,
                                &dest_path,
                            )
                            .map(|count| (dest_path, count))
                        })
                        .join()
                        .unwrap_or_else(|_| Err("PDF export thread panicked".to_string()))
                    },
                    Message::ExportAnnotatedPdfDone,
                );
            }
            Message::ExportAnnotatedPdfDone(res) => match res {
                Ok((p, count)) => {
                    self.status_notice = Some(format!(
                        "Exported {} annotation(s) to {}",
                        count,
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
                Err(e) if !e.is_empty() => {
                    self.error_msg = Some(format!("PDF export failed: {}", e));
                }
                Err(_) => {}
            },
            Message::ToggleTextSelectMode => {
                self.text_select_mode = !self.text_select_mode;
                self.status_notice = Some(if self.text_select_mode {
                    "Text select mode — drag to select, middle-click for Pan".to_string()
                } else {
                    "Pan mode — drag to pan, middle-click for Text Select".to_string()
                });
            }
            Message::CopySelection => {
                if let Some(tab) = self.active_tab() {
                    if let Some(raw_text) = tab.canvas.selected_text() {
                        let text = if self.settings.document_view.unwrap_copied_text {
                            crate::pdf_backend::reflow_copied_text(&raw_text)
                        } else {
                            raw_text
                        };
                        self.status_notice = Some(format!(
                            "Copied {} chars to clipboard",
                            text.chars().count()
                        ));
                        return iced::clipboard::write(text);
                    } else if tab.canvas.has_selection() {
                        self.status_notice = Some("No selectable text in that area".to_string());
                    }
                }
            }
            Message::SelectAllPage => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.select_all_on_page(tab.current_page);
                        self.selected_text_cache = tab.canvas.selected_text();
                    }
                }
            }
            Message::ClearSelection => {
                self.selected_text_cache = None;
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.set_selection(None);
                    }
                }
            }
            Message::ToggleStatusFilePath => {
                self.settings.main_window.show_file_path_in_status =
                    !self.settings.main_window.show_file_path_in_status;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::CopyActiveFilePath => {
                if let Some(tab) = self.active_tab() {
                    let path_str = tab.path.to_string_lossy().to_string();
                    self.status_notice = Some("Copied file path to clipboard".to_string());
                    return iced::clipboard::write(path_str);
                }
            }
            Message::ToggleHud(prefix) => {
                self.hud_open = !self.hud_open;
                if self.hud_open {
                    self.hud_input = prefix;
                    self.update_hud_results();
                    return iced::widget::operation::focus(self.hud_input_id.clone());
                }
            }
            Message::HudInputChanged(input) => {
                self.hud_input = input;
                self.update_hud_results();
            }
            Message::HudSubmit => {
                if !self.hud_results.is_empty() {
                    let selected = self.hud_results[self.hud_selected_index].clone();
                    self.hud_open = false;
                    match selected.as_str() {
                        "Open Document" => return self.update(Message::TriggerFilePicker),
                        "Reload Document" => return self.update(Message::ReloadActiveTab),
                        "Zoom In" => return self.update(Message::ZoomIn),
                        "Zoom Out" => return self.update(Message::ZoomOut),
                        "Add Bookmark" => return self.update(Message::AddBookmark),
                        "Fit Page Width" => return self.update(Message::FitWidth),
                        "Fit Page Height" => return self.update(Message::FitPage),
                        "Invert Lightness" => return self.update(Message::ToggleInvertLightness),
                        "Preferences" => return self.update(Message::TogglePreferences),
                        "Print Document" => return self.update(Message::OpenPrintDialog),
                        "Reopen Closed Tab" => return self.update(Message::ReopenClosedTab),
                        "Close Other Tabs" => return self.update(Message::CloseOtherTabs),
                        "Open Containing Folder" => return self.update(Message::OpenContainingFolder),
                        "Highlight Selection" => return self.update(Message::HighlightSelection),
                        "Add Note" => return self.update(Message::OpenNoteDialog),
                        "Toggle Dark Mode" => return self.update(Message::ToggleLightTheme),
                        "Presentation Mode" => return self.update(Message::TogglePresentation),
                        "Copy Selection" => return self.update(Message::CopySelection),
                        "Copy Page Text" => return self.update(Message::CopyPageText),
                        "Read Page Aloud" => return self.update(Message::ReadPageAloud),
                        "Stop Reading" => return self.update(Message::StopReading),
                        "Export Annotated PDF" => return self.update(Message::ExportAnnotatedPdf),
                        "Toggle High Contrast Theme" => {
                            let next = !self.settings.main_window.high_contrast;
                            return self.update(Message::SetHighContrast(next));
                        }
                        "Select Page Text" => return self.update(Message::SelectAllPage),
                        "Toggle Text Select Mode" => return self.update(Message::ToggleTextSelectMode),
                        "Toggle Status Bar File Path" => return self.update(Message::ToggleStatusFilePath),
                        "Copy File Path" => return self.update(Message::CopyActiveFilePath),
                        "UI Scale Larger" => return self.update(Message::UiScaleUp),
                        "UI Scale Smaller" => return self.update(Message::UiScaleDown),
                        "UI Scale 100%" => return self.update(Message::SetUiScale(1.0)),
                        "UI Scale 125%" => return self.update(Message::SetUiScale(1.25)),
                        "UI Scale 150%" => return self.update(Message::SetUiScale(1.5)),
                        "UI Scale 175%" => return self.update(Message::SetUiScale(1.75)),
                        "UI Scale 200%" => return self.update(Message::SetUiScale(2.0)),
                        s if s.starts_with("Go to page") => {
                            if let Some(Ok(p)) = s.split_whitespace().last().map(|w| w.parse::<usize>()) {
                                if p > 0 {
                                    return self.go_to_page(p - 1);
                                }
                            }
                        }
                        s if s.starts_with("Search document for '") => {
                            if let Some(query) = self.hud_input.trim().strip_prefix('/') {
                                self.search_input = query.to_string();
                                self.search_open = true;
                                return self.update(Message::SearchSubmit);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Message::CloseError => {
                self.error_msg = None;
            }
            Message::NextPage => {
                if let Some(tab) = self.active_tab() {
                    let p = tab.canvas.next_page(tab.current_page);
                    return self.go_to_page(p);
                }
            }
            Message::PrevPage => {
                if let Some(tab) = self.active_tab() {
                    let p = tab.canvas.prev_page(tab.current_page);
                    return self.go_to_page(p);
                }
            }
            Message::FirstPage => return self.go_to_page(0),
            Message::LastPage => return self.go_to_page(usize::MAX),
            Message::NavigateBack => {
                let target = self
                    .active_tab_index
                    .and_then(|i| self.tabs.get_mut(i))
                    .and_then(|tab| tab.nav_history.go_back(tab.current_page));
                if let Some(prev) = target {
                    return self.go_to_page_with_history(prev, false);
                }
            }
            Message::NavigateForward => {
                let target = self
                    .active_tab_index
                    .and_then(|i| self.tabs.get_mut(i))
                    .and_then(|tab| tab.nav_history.go_forward(tab.current_page));
                if let Some(next) = target {
                    return self.go_to_page_with_history(next, false);
                }
            }
            Message::SetActiveTab(idx) => {
                if idx < self.tabs.len() {
                    self.active_tab_index = Some(idx);
                    self.page_input_value = (self.tabs[idx].current_page + 1).to_string();
                    self.status_notice = None;
                }
            }
            Message::CloseTab(idx) => {
                if idx < self.tabs.len() {
                    if let Some(ref db_mgr) = self.db {
                        Self::save_tab_per_file(db_mgr, &self.tabs[idx]);
                    }
                    let closed_path = self.tabs[idx].path.clone();
                    self.push_closed_tab(closed_path);
                    self.tabs.remove(idx);
                    if self.tabs.is_empty() {
                        self.active_tab_index = None;
                    } else if let Some(active) = self.active_tab_index {
                        if active >= self.tabs.len() {
                            self.active_tab_index = Some(self.tabs.len() - 1);
                        }
                        if let Some(new_active) = self.active_tab_index {
                            self.page_input_value = (self.tabs[new_active].current_page + 1).to_string();
                        }
                    }
                    self.save_session();
                    self.refresh_recent_files();
                }
            }
            Message::ReopenClosedTab => {
                while let Some(path) = self.closed_tabs.pop() {
                    if !self.tabs.iter().any(|t| t.path == path) {
                        return self.update(Message::OpenFile(path));
                    }
                }
            }
            Message::CloseOtherTabs => {
                if let Some(active) = self.active_tab_index {
                    if self.tabs.len() > 1 && active < self.tabs.len() {
                        for (i, t) in self.tabs.iter().enumerate() {
                            if i != active {
                                if let Some(ref db_mgr) = self.db {
                                    Self::save_tab_per_file(db_mgr, t);
                                }
                            }
                        }
                        let other_paths: Vec<PathBuf> = self
                            .tabs
                            .iter()
                            .enumerate()
                            .filter_map(|(i, t)| (i != active).then(|| t.path.clone()))
                            .collect();
                        for p in other_paths {
                            self.push_closed_tab(p);
                        }
                        let kept = self.tabs.remove(active);
                        self.tabs.clear();
                        self.tabs.push(kept);
                        self.active_tab_index = Some(0);
                        self.save_session();
                        self.refresh_recent_files();
                    }
                }
            }
            Message::OpenContainingFolder => {
                if let Some(tab) = self.active_tab() {
                    open_containing_folder(&tab.path);
                }
            }
            Message::HighlightSelection => {
                let Some(idx) = self.active_tab_index else {
                    return Task::none();
                };
                let Some(tab) = self.tabs.get_mut(idx) else {
                    return Task::none();
                };
                let Some(sel) = tab.canvas.current_selection() else {
                    self.status_notice =
                        Some("Select text first (Shift+Drag) to highlight".to_string());
                    return Task::none();
                };
                let file_path = tab.path.to_string_lossy().to_string();
                let ann = if let Some(ref db_mgr) = self.db {
                    db_mgr
                        .add_annotation(&file_path, sel.page, sel.u0, sel.v0, sel.u1, sel.v1, "")
                        .ok()
                } else {
                    Some(Annotation {
                        id: -(tab.annotations.len() as i64 + 1),
                        file_path,
                        page: sel.page,
                        u0: sel.u0,
                        v0: sel.v0,
                        u1: sel.u1,
                        v1: sel.v1,
                        note: String::new(),
                    })
                };
                if let Some(a) = ann {
                    tab.annotations.push(a);
                    tab.canvas.set_selection(None);
                    self.status_notice = Some("Highlight saved".to_string());
                }
            }
            Message::OpenNoteDialog => {
                let Some(sel) = self.active_tab().and_then(|t| t.canvas.current_selection())
                else {
                    self.status_notice =
                        Some("Select text first (Shift+Drag) to add a note".to_string());
                    return Task::none();
                };
                self.note_dialog_sel = Some(sel);
                self.note_input.clear();
                return iced::widget::operation::focus(self.note_input_id.clone());
            }
            Message::NoteInputChanged(val) => {
                self.note_input = val;
            }
            Message::NoteSubmit => {
                let Some(sel) = self.note_dialog_sel.take() else {
                    return Task::none();
                };
                let note = self.note_input.trim().to_string();
                self.note_input.clear();
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        let file_path = tab.path.to_string_lossy().to_string();
                        let ann = if let Some(ref db_mgr) = self.db {
                            db_mgr
                                .add_annotation(
                                    &file_path, sel.page, sel.u0, sel.v0, sel.u1, sel.v1, &note,
                                )
                                .ok()
                        } else {
                            Some(Annotation {
                                id: -(tab.annotations.len() as i64 + 1),
                                file_path,
                                page: sel.page,
                                u0: sel.u0,
                                v0: sel.v0,
                                u1: sel.u1,
                                v1: sel.v1,
                                note,
                            })
                        };
                        if let Some(a) = ann {
                            tab.annotations.push(a);
                            tab.canvas.set_selection(None);
                            self.status_notice = Some("Note saved".to_string());
                        }
                    }
                }
            }
            Message::NoteCancel => {
                self.note_dialog_sel = None;
                self.note_input.clear();
            }
            Message::DeleteAnnotation(id) => {
                if let Some(ref db_mgr) = self.db {
                    let _ = db_mgr.delete_annotation(id);
                }
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.annotations.retain(|a| a.id != id);
                    }
                }
            }
            Message::AddBookmark => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        if let Some(ref db_mgr) = self.db {
                            let b = Bookmark {
                                file_path: tab.path.to_string_lossy().to_string(),
                                page: tab.current_page,
                                label: format!("Page {}", tab.current_page + 1),
                                comment: String::new(),
                                modified: String::new(),
                            };
                            let _ = db_mgr.add_bookmark(&b);
                            tab.bookmarks = db_mgr.load_bookmarks(&b.file_path).unwrap_or_default();
                        }
                    }
                }
            }
            Message::RemoveBookmark(page) => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        if let Some(ref db_mgr) = self.db {
                            let file_path = tab.path.to_string_lossy().to_string();
                            let _ = db_mgr.delete_bookmark(&file_path, page);
                            tab.bookmarks = db_mgr.load_bookmarks(&file_path).unwrap_or_default();
                        }
                    }
                }
            }
            Message::HudSelect(idx) => {
                if idx < self.hud_results.len() {
                    self.hud_selected_index = idx;
                    return self.update(Message::HudSubmit);
                }
            }
            Message::JumpToBookmark(page) => return self.go_to_page(page),
            Message::Quit => {
                self.save_session();
                return iced::exit();
            }
            Message::ToggleSearch => {
                self.search_open = !self.search_open;
                self.search_no_matches = false;
                if self.search_open {
                    return iced::widget::operation::focus(self.search_input_id.clone());
                } else {
                    self.search_input.clear();
                    if let Some(idx) = self.active_tab_index {
                        if let Some(tab) = self.tabs.get_mut(idx) {
                            tab.canvas.set_search_query(None);
                        }
                    }
                }
            }
            Message::SearchInputChanged(query) => {
                self.search_input = query;
                self.search_no_matches = false;
            }
            Message::SearchSubmit => {
                let query = self.search_input.trim().to_string();
                if let Some(tab) = self.active_tab_index.and_then(|i| self.tabs.get_mut(i)) {
                    tab.canvas.set_search_query((!query.is_empty()).then(|| query.clone()));
                }
                // SumatraPDF searches forward from the current page (inclusive).
                if let Some(p) = self.find_match_page(true, true) {
                    self.search_no_matches = false;
                    return self.go_to_page(p);
                } else if !query.is_empty() {
                    self.search_no_matches = true;
                }
            }
            Message::RotateRight => {
                let (vw, vh) = self.viewport_size();
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.rotate_right();
                        tab.canvas.apply_fit_mode(tab.current_page, vw, vh);
                    }
                }
            }
            Message::RotateLeft => {
                let (vw, vh) = self.viewport_size();
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.rotate_left();
                        tab.canvas.apply_fit_mode(tab.current_page, vw, vh);
                    }
                }
            }
            Message::PageInputChanged(val) => {
                self.page_input_value = val;
            }
            Message::PageInputSubmit => {
                match self.page_input_value.trim().parse::<usize>() {
                    Ok(p) if p > 0 => return self.go_to_page(p - 1),
                    _ => {
                        if let Some(tab) = self.active_tab() {
                            self.page_input_value = (tab.current_page + 1).to_string();
                        }
                    }
                }
            }
            Message::ToggleOutlineCollapse(index) => {
                if let Some(idx) = self.active_tab_index {
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        if tab.collapsed_outlines.contains(&index) {
                            tab.collapsed_outlines.remove(&index);
                        } else {
                            tab.collapsed_outlines.insert(index);
                        }
                    }
                }
            }
            Message::NextTab => {
                if !self.tabs.is_empty() {
                    let current = self.active_tab_index.unwrap_or(0);
                    let next = (current + 1) % self.tabs.len();
                    self.active_tab_index = Some(next);
                    self.page_input_value = (self.tabs[next].current_page + 1).to_string();
                }
            }
            Message::PrevTab => {
                if !self.tabs.is_empty() {
                    let current = self.active_tab_index.unwrap_or(0);
                    let prev = if current == 0 { self.tabs.len() - 1 } else { current - 1 };
                    self.active_tab_index = Some(prev);
                    self.page_input_value = (self.tabs[prev].current_page + 1).to_string();
                }
            }
            Message::FocusPageInput => {
                return iced::widget::operation::focus(self.page_input_id.clone());
            }
            Message::FindNext => {
                if let Some(p) = self.find_match_page(true, false) {
                    self.search_no_matches = false;
                    return self.go_to_page(p);
                } else if !self.search_input.trim().is_empty() {
                    self.search_no_matches = true;
                }
            }
            Message::FindPrev => {
                if let Some(p) = self.find_match_page(false, false) {
                    self.search_no_matches = false;
                    return self.go_to_page(p);
                } else if !self.search_input.trim().is_empty() {
                    self.search_no_matches = true;
                }
            }
            Message::OpenMenu(menu) => {
                self.active_menu = Some(menu);
                self.menu_selected_index = None;
            }
            Message::ToggleMenu(menu) => {
                if self.active_menu == Some(menu) {
                    self.active_menu = None;
                } else {
                    self.active_menu = Some(menu);
                }
                self.menu_selected_index = None;
            }
            Message::CloseMenu => {
                self.active_menu = None;
                self.menu_selected_index = None;
            }
            Message::ToggleToolbar => {
                self.toolbar_visible = !self.toolbar_visible;
                return self.reapply_active_fit_mode();
            }
            Message::ToggleSidebar => {
                self.sidebar_visible = !self.sidebar_visible;
                return self.reapply_active_fit_mode();
            }
            Message::ToggleFullscreen => {
                if self.presentation.is_some() {
                    return self.update(Message::TogglePresentation);
                }
                self.fullscreen = !self.fullscreen;
                let mode = if self.fullscreen {
                    iced::window::Mode::Fullscreen
                } else {
                    iced::window::Mode::Windowed
                };
                return iced::window::oldest()
                    .and_then(move |id| iced::window::set_mode(id, mode));
            }
            Message::TogglePresentation => {
                if let Some(snap) = self.presentation.take() {
                    self.sidebar_visible = snap.sidebar_visible;
                    self.fullscreen = snap.fullscreen;
                    let (vw, vh) = self.viewport_size();
                    if let Some(idx) = self.active_tab_index {
                        if let Some(tab) = self.tabs.get_mut(idx) {
                            tab.canvas.set_view_mode(snap.view_mode);
                            tab.canvas.set_continuous(snap.continuous);
                            match snap.zoom_mode {
                                ZoomMode::FitWidth => tab.canvas.fit_width(tab.current_page, vw),
                                ZoomMode::FitPage => tab.canvas.fit_page(tab.current_page, vw, vh),
                                ZoomMode::Custom => tab.canvas.set_zoom(snap.scale),
                            }
                        }
                    }
                    let mode = if self.fullscreen {
                        iced::window::Mode::Fullscreen
                    } else {
                        iced::window::Mode::Windowed
                    };
                    return iced::window::oldest()
                        .and_then(move |id| iced::window::set_mode(id, mode));
                } else {
                    let Some(idx) = self.active_tab_index else {
                        return Task::none();
                    };
                    let Some(tab) = self.tabs.get(idx) else {
                        return Task::none();
                    };
                    let snap = PresentationSnapshot {
                        view_mode: tab.canvas.view_mode(),
                        continuous: tab.canvas.is_continuous(),
                        scale: tab.canvas.scale(),
                        zoom_mode: tab.canvas.zoom_mode(),
                        sidebar_visible: self.sidebar_visible,
                        fullscreen: self.fullscreen,
                    };
                    self.presentation = Some(snap);
                    self.active_menu = None;
                    self.hud_open = false;
                    self.search_open = false;
                    self.sidebar_visible = false;
                    self.fullscreen = true;
                    let (vw, vh) = self.viewport_size();
                    if let Some(tab) = self.tabs.get_mut(idx) {
                        tab.canvas.set_view_mode(ViewMode::Single);
                        tab.canvas.set_continuous(false);
                        tab.canvas.fit_page(tab.current_page, vw, vh);
                    }
                    return iced::window::oldest()
                        .and_then(|id| iced::window::set_mode(id, iced::window::Mode::Fullscreen));
                }
            }
            Message::CloseDialogs => {
                self.hud_open = false;
                self.show_properties = false;
                self.show_shortcuts = false;
                self.show_preferences = false;
                self.print_dialog = None;
                self.note_dialog_sel = None;
                self.note_input.clear();
                self.password_prompt_path = None;
                self.password_input.clear();
                self.password_error = None;
            }
            Message::OpenPrintDialog => {
                let Some(current_page) = self.active_tab().map(|t| t.current_page) else {
                    return Task::none();
                };
                self.show_properties = false;
                self.show_shortcuts = false;
                self.show_preferences = false;
                self.hud_open = false;
                self.active_menu = None;
                self.print_dialog = Some(PrintDialogState {
                    printers: list_printers(),
                    selected_printer: None,
                    range_mode: PrintRangeMode::All,
                    custom_range: format!("{}", current_page + 1),
                    copies: 1,
                    error: None,
                });
            }
            Message::ClosePrintDialog => {
                self.print_dialog = None;
            }
            Message::PrintSelectPrinter(idx) => {
                if let Some(ref mut st) = self.print_dialog {
                    st.selected_printer = idx;
                }
            }
            Message::PrintRangeModeChanged(mode) => {
                if let Some(ref mut st) = self.print_dialog {
                    st.range_mode = mode;
                    st.error = None;
                }
            }
            Message::PrintCustomRangeChanged(val) => {
                if let Some(ref mut st) = self.print_dialog {
                    st.custom_range = val;
                    st.error = None;
                }
            }
            Message::PrintCopiesDelta(delta) => {
                if let Some(ref mut st) = self.print_dialog {
                    let next = (st.copies as i32 + delta).clamp(1, 99) as u32;
                    st.copies = next;
                }
            }
            Message::PrintSubmit => {
                let Some(tab) = self.active_tab() else {
                    return Task::none();
                };
                let max_page = tab.canvas.page_count();
                let current_page = tab.current_page;
                let path = tab.path.clone();
                let Some(ref mut st) = self.print_dialog else {
                    return Task::none();
                };
                let page_spec = match st.range_mode {
                    PrintRangeMode::All => None,
                    PrintRangeMode::Current => Some((current_page + 1).to_string()),
                    PrintRangeMode::Custom => match validate_page_range(&st.custom_range, max_page) {
                        Ok(norm) => Some(norm),
                        Err(e) => {
                            st.error = Some(e);
                            return Task::none();
                        }
                    },
                };
                let printer = st
                    .selected_printer
                    .and_then(|i| st.printers.get(i).cloned());
                let copies = st.copies;
                self.print_dialog = None;
                self.status_notice = Some("Sending to printer...".to_string());
                let job = PrintJob {
                    path,
                    printer,
                    copies,
                    page_spec,
                };
                return Task::perform(async move { execute_print(job) }, Message::PrintFinished);
            }
            Message::PrintFinished(res) => match res {
                Ok(msg) => {
                    self.status_notice = Some(msg);
                }
                Err(e) => {
                    self.status_notice = None;
                    self.error_msg = Some(e);
                }
            }
            Message::ToggleProperties => {
                self.show_properties = !self.show_properties;
                if self.show_properties {
                    self.show_shortcuts = false;
                    self.show_preferences = false;
                    self.hud_open = false;
                    self.active_menu = None;
                }
            }
            Message::TogglePreferences => {
                self.show_preferences = !self.show_preferences;
                if self.show_preferences {
                    self.show_properties = false;
                    self.show_shortcuts = false;
                    self.hud_open = false;
                    self.active_menu = None;
                }
            }
            Message::SetLightTheme(light) => {
                self.settings.main_window.light_theme = light;
                self.settings.main_window.high_contrast = false;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::SetHighContrast(hc) => {
                self.settings.main_window.high_contrast = hc;
                let _ = self.settings.save(&self.settings_path);
                self.status_notice = Some(if hc {
                    "High Contrast theme enabled".to_string()
                } else {
                    "High Contrast theme disabled".to_string()
                });
            }
            Message::ToggleScreenReaderAnnouncements => {
                self.settings.accessibility.screen_reader_announcements =
                    !self.settings.accessibility.screen_reader_announcements;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::SetTtsVoice(voice) => {
                self.settings.accessibility.tts_voice = voice;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::SetTtsSpeed(speed) => {
                self.settings.accessibility.tts_speed = speed.clamp(0.5, 2.0);
                let _ = self.settings.save(&self.settings_path);
            }
            Message::DownloadKokoroVoice => {
                if !self.kokoro_downloading {
                    self.kokoro_downloading = true;
                    let voice = self.settings.accessibility.tts_voice.clone();
                    self.status_notice = Some(format!("Downloading Kokoro-82M voice '{voice}'..."));
                    return Task::perform(
                        async move {
                            std::thread::spawn(move || crate::a11y::download_kokoro_assets(&voice))
                                .join()
                                .unwrap_or_else(|_| Err("Download thread panicked".to_string()))
                        },
                        Message::KokoroDownloadFinished,
                    );
                }
            }
            Message::KokoroDownloadFinished(res) => {
                self.kokoro_downloading = false;
                match res {
                    Ok(msg) => self.status_notice = Some(msg),
                    Err(err) => self.status_notice = Some(err),
                }
            }
            Message::ReadPageAloud => {
                if let Some(t) = self.active_tab() {
                    let backend = t.backend.clone();
                    let start_page = t.current_page;
                    let voice = self.settings.accessibility.tts_voice.clone();
                    let speed = self.settings.accessibility.clamped_tts_speed();
                    match self.speech.speak_document(backend, start_page, voice, speed) {
                        Ok(()) => {
                            self.status_notice = Some(format!(
                                "Reading aloud from page {} (Esc to stop)",
                                start_page + 1
                            ));
                        }
                        Err(e) => self.status_notice = Some(e),
                    }
                } else {
                    self.status_notice = Some("No document open".to_string());
                }
            }
            Message::ReadSelectionAloud => {
                if let Some(txt) = self.selected_text_cache.clone().filter(|s| !s.trim().is_empty()) {
                    let voice = self.settings.accessibility.tts_voice.clone();
                    let speed = self.settings.accessibility.clamped_tts_speed();
                    match self.speech.speak(txt, voice, speed) {
                        Ok(()) => self.status_notice = Some("Reading selection aloud (Esc to stop)".to_string()),
                        Err(e) => self.status_notice = Some(e),
                    }
                } else {
                    self.status_notice = Some("No text selected".to_string());
                }
            }
            Message::StopReading => {
                self.speech.stop();
                self.status_notice = Some("Stopped reading".to_string());
            }
            Message::CopyPageText => {
                let text_opt = self
                    .active_tab()
                    .and_then(|t| t.backend.extract_text(t.current_page));
                if let Some(raw) = text_opt {
                    let out = if self.settings.document_view.unwrap_copied_text {
                        crate::pdf_backend::reflow_copied_text(&raw)
                    } else {
                        raw
                    };
                    if !out.trim().is_empty() {
                        let len = out.chars().count();
                        self.status_notice = Some(format!("Copied page text ({len} chars)"));
                        return iced::clipboard::write(out);
                    }
                }
                self.status_notice = Some("No text on current page".to_string());
            }
            Message::ToggleDefaultContinuous => {
                self.settings.document_view.default_continuous =
                    !self.settings.document_view.default_continuous;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::ToggleRestoreTabs => {
                self.settings.main_window.restore_tabs = !self.settings.main_window.restore_tabs;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::ToggleRestorePerFile => {
                self.settings.main_window.restore_per_file_settings =
                    !self.settings.main_window.restore_per_file_settings;
                let _ = self.settings.save(&self.settings_path);
            }
            Message::ToggleTrackRecent => {
                self.settings.main_window.track_recently_used =
                    !self.settings.main_window.track_recently_used;
                let _ = self.settings.save(&self.settings_path);
                self.refresh_recent_files();
            }
            Message::KeyPressed(key, modifiers) => {
                use keyboard::key::Named;
                use keyboard::Key;
                let char_lower = match &key {
                    Key::Character(c) => Some(c.as_str().to_ascii_lowercase()),
                    _ => None,
                };
                // F10 toggles keyboard menu bar navigation
                if matches!(key, Key::Named(Named::F10)) {
                    if self.active_menu.is_some() {
                        self.active_menu = None;
                        self.menu_selected_index = None;
                    } else {
                        self.active_menu = Some(ActiveMenu::File);
                        self.menu_selected_index = Some(0);
                    }
                    return Task::none();
                }

                // Trap & route keys when a dropdown menu is open
                if let Some(active) = self.active_menu {
                    match key {
                        Key::Named(Named::Escape) => {
                            self.active_menu = None;
                            self.menu_selected_index = None;
                        }
                        Key::Named(Named::ArrowDown) => {
                            self.menu_selected_index = self.step_menu_selection(active, 1);
                        }
                        Key::Named(Named::ArrowUp) => {
                            self.menu_selected_index = self.step_menu_selection(active, -1);
                        }
                        Key::Named(Named::ArrowRight) | Key::Named(Named::ArrowLeft) => {
                            let idx = ActiveMenu::ALL.iter().position(|&m| m == active).unwrap_or(0);
                            let len = ActiveMenu::ALL.len();
                            let next = if matches!(key, Key::Named(Named::ArrowRight)) {
                                (idx + 1) % len
                            } else {
                                (idx + len - 1) % len
                            };
                            self.active_menu = Some(ActiveMenu::ALL[next]);
                            self.menu_selected_index = Some(0);
                        }
                        Key::Named(Named::Enter) => {
                            if let Some(sel) = self.menu_selected_index {
                                if let Some(MenuEntry::Item { message, .. }) =
                                    self.menu_entries(active).into_iter().nth(sel)
                                {
                                    self.active_menu = None;
                                    self.menu_selected_index = None;
                                    return self.update(message);
                                }
                            }
                        }
                        _ => {}
                    }
                    return Task::none();
                }

                // Trap background shortcuts when a modal dialog (Password / Properties / Shortcuts) is open
                if self.password_prompt_path.is_some() {
                    if matches!(key, Key::Named(Named::Escape)) {
                        return self.update(Message::PasswordCancel);
                    }
                    if modifiers.command() && char_lower.as_deref() == Some("q") {
                        return self.update(Message::Quit);
                    }
                    return Task::none();
                }

                if self.note_dialog_sel.is_some() {
                    if matches!(key, Key::Named(Named::Escape)) {
                        return self.update(Message::NoteCancel);
                    }
                    if modifiers.command() && char_lower.as_deref() == Some("q") {
                        return self.update(Message::Quit);
                    }
                    return Task::none();
                }

                if self.print_dialog.is_some() {
                    if matches!(key, Key::Named(Named::Escape)) {
                        return self.update(Message::ClosePrintDialog);
                    }
                    if modifiers.command() && char_lower.as_deref() == Some("q") {
                        return self.update(Message::Quit);
                    }
                    return Task::none();
                }

                if self.show_properties || self.show_shortcuts || self.show_preferences {
                    if matches!(key, Key::Named(Named::Escape)) {
                        self.show_properties = false;
                        self.show_shortcuts = false;
                        self.show_preferences = false;
                    } else if modifiers.command() {
                        match char_lower.as_deref() {
                            Some(",") => return self.update(Message::TogglePreferences),
                            Some("d") => return self.update(Message::ToggleProperties),
                            Some("q") => return self.update(Message::Quit),
                            _ => {}
                        }
                    }
                    return Task::none();
                }

                // Global Alt + Left/Right Navigation History
                if modifiers.alt() && !modifiers.command() {
                    match key {
                        Key::Named(Named::ArrowLeft) => return self.update(Message::NavigateBack),
                        Key::Named(Named::ArrowRight) => return self.update(Message::NavigateForward),
                        _ => {}
                    }
                }

                // Global Ctrl/Cmd + Alt UI Scale Shortcuts
                if modifiers.command() && modifiers.alt() {
                    match char_lower.as_deref() {
                        Some("=") | Some("+") => return self.update(Message::UiScaleUp),
                        Some("-") | Some("_") => return self.update(Message::UiScaleDown),
                        Some("0") => return self.update(Message::SetUiScale(1.0)),
                        _ => {}
                    }
                }

                // Global Ctrl/Cmd Shortcuts
                if modifiers.command() {
                    if let Some(ch) = char_lower.as_deref() {
                        match ch {
                            "o" => return self.update(Message::TriggerFilePicker),
                            "w" => {
                                if let Some(idx) = self.active_tab_index {
                                    return self.update(Message::CloseTab(idx));
                                }
                            }
                            "q" => return self.update(Message::Quit),
                            "f" => return self.update(Message::ToggleSearch),
                            "g" => return self.update(Message::FocusPageInput),
                            "d" => return self.update(Message::ToggleProperties),
                            "p" => return self.update(Message::OpenPrintDialog),
                            "," => return self.update(Message::TogglePreferences),
                            "c" if modifiers.shift() => return self.update(Message::CopyPageText),
                            "c" => return self.update(Message::CopySelection),
                            "r" if modifiers.shift() => return self.update(Message::ReadPageAloud),
                            "a" => return self.update(Message::SelectAllPage),
                            "h" => return self.update(Message::HighlightSelection),
                            "m" => return self.update(Message::OpenNoteDialog),
                            "i" => return self.update(Message::ToggleInvertLightness),
                            "r" => return self.update(Message::ReloadActiveTab),
                            "t" if modifiers.shift() => return self.update(Message::ReopenClosedTab),
                            "1" => return self.update(Message::ZoomActual),
                            "2" => return self.update(Message::FitPage),
                            "3" => return self.update(Message::FitWidth),
                            "6" => return self.update(Message::SetViewMode(ViewMode::Single)),
                            "7" => return self.update(Message::SetViewMode(ViewMode::Facing)),
                            "8" => return self.update(Message::SetViewMode(ViewMode::Book)),
                            _ => {}
                        }
                    }
                    match key {
                        Key::Named(Named::Tab) => {
                            if modifiers.shift() {
                                return self.update(Message::PrevTab);
                            } else {
                                return self.update(Message::NextTab);
                            }
                        }
                        Key::Named(Named::ArrowRight) if modifiers.shift() => {
                            return self.update(Message::RotateRight);
                        }
                        Key::Named(Named::ArrowLeft) if modifiers.shift() => {
                            return self.update(Message::RotateLeft);
                        }
                        _ => {}
                    }
                }

                // Global Fn Key Shortcuts
                match key {
                    Key::Named(Named::F3) => {
                        if modifiers.shift() {
                            return self.update(Message::FindPrev);
                        } else {
                            return self.update(Message::FindNext);
                        }
                    }
                    Key::Named(Named::ArrowUp) if self.hud_open => {
                        self.hud_selected_index = self.hud_selected_index.saturating_sub(1);
                    }
                    Key::Named(Named::ArrowDown) if self.hud_open => {
                        if self.hud_selected_index + 1 < self.hud_results.len() {
                            self.hud_selected_index += 1;
                        }
                    }
                    Key::Named(Named::F5) => return self.update(Message::TogglePresentation),
                    Key::Named(Named::F8) => return self.update(Message::ToggleToolbar),
                    Key::Named(Named::F11) => return self.update(Message::ToggleFullscreen),
                    Key::Named(Named::F12) => return self.update(Message::ToggleSidebar),
                    Key::Named(Named::ArrowRight) if self.presentation.is_some() && !self.hud_open => {
                        return self.update(Message::NextPage);
                    }
                    Key::Named(Named::ArrowLeft) if self.presentation.is_some() && !self.hud_open => {
                        return self.update(Message::PrevPage);
                    }
                    _ if char_lower.as_deref() == Some("c") && !self.hud_open && !self.search_open => {
                        return self.update(Message::ToggleContinuous);
                    }
                    _ if char_lower.as_deref() == Some("r") && !self.hud_open && !self.search_open => {
                        return self.update(Message::ReloadActiveTab);
                    }
                    Key::Named(Named::Escape) => {
                        if self.speech.is_speaking() {
                            self.speech.stop();
                            self.status_notice = Some("Stopped reading".to_string());
                            return Task::none();
                        }
                        self.status_notice = None;
                        if let Some(idx) = self.active_tab_index {
                            if let Some(tab) = self.tabs.get_mut(idx) {
                                if tab.canvas.has_selection() {
                                    tab.canvas.set_selection(None);
                                    self.selected_text_cache = None;
                                }
                            }
                        }
                        if self.presentation.is_some() {
                            return self.update(Message::TogglePresentation);
                        }
                        if self.active_menu.is_some() {
                            self.active_menu = None;
                        }
                        self.show_properties = false;
                        self.show_shortcuts = false;
                        self.show_preferences = false;
                        self.error_msg = None;
                        if self.hud_open {
                            self.hud_open = false;
                        }
                        if self.search_open {
                            self.search_open = false;
                            self.search_no_matches = false;
                            if let Some(idx) = self.active_tab_index {
                                if let Some(tab) = self.tabs.get_mut(idx) {
                                    tab.canvas.set_search_query(None);
                                }
                            }
                        }
                    }
                    _ if matches!(char_lower.as_deref(), Some("=") | Some("+")) => {
                        return self.update(Message::ZoomIn);
                    }
                    _ if matches!(char_lower.as_deref(), Some("-") | Some("_")) => {
                        return self.update(Message::ZoomOut);
                    }
                    _ if char_lower.as_deref() == Some("0") => {
                        return self.update(Message::ZoomActual);
                    }
                    Key::Named(Named::PageDown) | Key::Named(Named::ArrowDown) | Key::Named(Named::Space)
                        if !self.hud_open && !modifiers.shift() => return self.update(Message::NextPage),
                    _ if matches!(char_lower.as_deref(), Some("j") | Some("n"))
                        && !self.hud_open && !modifiers.shift() => return self.update(Message::NextPage),
                    Key::Named(Named::Space) if !self.hud_open => return self.update(Message::PrevPage),
                    Key::Named(Named::PageUp) | Key::Named(Named::ArrowUp)
                        if !self.hud_open => return self.update(Message::PrevPage),
                    _ if matches!(char_lower.as_deref(), Some("k") | Some("p"))
                        && !self.hud_open => return self.update(Message::PrevPage),
                    Key::Named(Named::Home) if !self.hud_open => return self.update(Message::FirstPage),
                    Key::Named(Named::End) if !self.hud_open => return self.update(Message::LastPage),
                    _ if char_lower.as_deref() == Some(":") => {
                        if !self.hud_open {
                            self.hud_open = true;
                            self.hud_input = ":".to_string();
                            self.update_hud_results();
                            return iced::widget::operation::focus(self.hud_input_id.clone());
                        }
                    }
                    _ if char_lower.as_deref() == Some("/") => {
                        if !self.hud_open {
                            self.hud_open = true;
                            self.hud_input = "/".to_string();
                            self.update_hud_results();
                            return iced::widget::operation::focus(self.hud_input_id.clone());
                        }
                    }
                    _ => {}
                }
            }
            Message::FileMenuSelected(opt) => match opt {
                FileOption::Open => return self.update(Message::TriggerFilePicker),
                FileOption::CloseActiveTab => {
                    if let Some(idx) = self.active_tab_index {
                        return self.update(Message::CloseTab(idx));
                    }
                }
                FileOption::Exit => return self.update(Message::Quit),
            },
            Message::EditMenuSelected(opt) => match opt {
                EditOption::FindText => return self.update(Message::ToggleSearch),
                EditOption::CommandHud => return self.update(Message::ToggleHud(String::new())),
            },
            Message::ViewMenuSelected(opt) => match opt {
                ViewOption::ZoomIn => return self.update(Message::ZoomIn),
                ViewOption::ZoomOut => return self.update(Message::ZoomOut),
                ViewOption::ZoomActual => return self.update(Message::ZoomActual),
                ViewOption::ToggleContinuous => return self.update(Message::ToggleContinuous),
                ViewOption::RotateLeft => return self.update(Message::RotateLeft),
                ViewOption::RotateRight => return self.update(Message::RotateRight),
            },
            Message::TabsMenuSelected(opt) => {
                if let TabsOption::SwitchTo(idx, _) = opt {
                    return self.update(Message::SetActiveTab(idx));
                }
            }
            Message::BookmarksMenuSelected(opt) => match opt {
                BookmarksOption::Placeholder => {}
                BookmarksOption::AddCurrent => return self.update(Message::AddBookmark),
                BookmarksOption::JumpTo(page, _) => return self.update(Message::JumpToBookmark(page)),
            },
            Message::HelpMenuSelected(opt) => match opt {
                HelpOption::Shortcuts => {
                    self.show_shortcuts = true;
                }
            },
        }
        Task::none()
    }


    /// The modal dialog to show, if any (command palette > properties > shortcuts).
    fn dialog_view(&self) -> Option<Element<'_, Message>> {
        let title_row = |title: &'static str| {
            row![
                text(title).size(16.0),
                Space::new().width(Length::Fill),
                button(
                    text("×")
                        .size(13.0)
                        .align_x(iced::alignment::Horizontal::Center)
                        .align_y(iced::alignment::Vertical::Center),
                )
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .padding(0)
                .style(Self::style_tab_close_btn)
                .on_press(Message::CloseDialogs),
            ]
            .align_y(Alignment::Center)
        };
        fn card<'a>(content: Element<'a, Message>, width: f32) -> Element<'a, Message> {
            container(content)
                .width(Length::Fixed(width))
                .padding(20)
                .style(hud_style)
                .into()
        }
        let kv_rows = |pairs: Vec<(&'static str, String)>| {
            let mut col = column![].spacing(6);
            for (k, v) in pairs.into_iter().filter(|(_, v)| !v.is_empty()) {
                col = col.push(
                    row![
                        text(k).size(13.0).width(Length::Fixed(130.0)).color(self.muted_text_color()),
                        text(v).size(13.0),
                    ]
                    .spacing(8),
                );
            }
            col
        };

        if self.hud_open {
            let mut results = column![].spacing(4);
            for (i, r) in self.hud_results.iter().enumerate() {
                let selected = i == self.hud_selected_index;
                results = results.push(
                    button(text(if selected { format!(">  {}", r) } else { format!("   {}", r) }).size(13.0))
                        .width(Length::Fill)
                        .padding([5, 8])
                        .style(if selected {
                            Self::style_sidebar_btn_active
                        } else {
                            Self::style_sidebar_btn
                        })
                        .on_press(Message::HudSelect(i)),
                );
            }
            let content = column![
                text_input("Command, :page or /search text", &self.hud_input)
                    .id(self.hud_input_id.clone())
                    .padding(8)
                    .size(14.0)
                    .on_input(Message::HudInputChanged)
                    .on_submit(Message::HudSubmit),
                results,
            ]
            .spacing(12);
            return Some(card(content.into(), 480.0));
        }

        if let Some(ref path) = self.password_prompt_path {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "document.pdf".to_string());
            let mut content = column![
                title_row("Password Required"),
                text(format!("Enter password to unlock \"{}\"", name)).size(13.0),
                text_input("Enter password...", &self.password_input)
                    .id(self.password_input_id.clone())
                    .secure(true)
                    .on_input(Message::PasswordInputChanged)
                    .on_submit(Message::PasswordSubmit)
                    .padding(8)
                    .width(Length::Fill),
            ]
            .spacing(12);
            if let Some(ref err) = self.password_error {
                content = content.push(
                    text(err.as_str())
                        .size(12.5)
                        .color(self.error_text_color()),
                );
            }
            content = content.push(
                row![
                    Space::new().width(Length::Fill),
                    button(text("Cancel").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_secondary)
                        .on_press(Message::PasswordCancel),
                    button(text("Unlock").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_primary)
                        .on_press(Message::PasswordSubmit),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            return Some(card(content.into(), 440.0));
        }

        if self.note_dialog_sel.is_some() {
            let content = column![
                title_row("Add Note"),
                text_input("Enter note for highlighted region...", &self.note_input)
                    .id(self.note_input_id.clone())
                    .on_input(Message::NoteInputChanged)
                    .on_submit(Message::NoteSubmit)
                    .padding(8)
                    .width(Length::Fill),
                row![
                    Space::new().width(Length::Fill),
                    button(text("Cancel").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_secondary)
                        .on_press(Message::NoteCancel),
                    button(text("Save Note").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_primary)
                        .on_press(Message::NoteSubmit),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(12);
            return Some(card(content.into(), 440.0));
        }

        if let Some(ref st) = self.print_dialog {
            let tab_info = self
                .active_tab()
                .map(|t| {
                    let name = t.path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    (name, t.canvas.page_count())
                })
                .unwrap_or_else(|| ("document.pdf".to_string(), 0));
            let mut printer_row = row![
                text("Printer:").size(13.0).width(Length::Fixed(90.0)),
                button(text("Default").size(12.0))
                    .padding([4, 10])
                    .style(if st.selected_printer.is_none() {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintSelectPrinter(None)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            for (i, p) in st.printers.iter().take(3).enumerate() {
                printer_row = printer_row.push(
                    button(text(p.as_str()).size(12.0))
                        .padding([4, 10])
                        .style(if st.selected_printer == Some(i) {
                            Self::style_sidebar_btn_active
                        } else {
                            Self::style_secondary
                        })
                        .on_press(Message::PrintSelectPrinter(Some(i))),
                );
            }

            let range_row = row![
                text("Pages:").size(13.0).width(Length::Fixed(90.0)),
                button(text("All").size(12.0))
                    .padding([4, 10])
                    .style(if st.range_mode == PrintRangeMode::All {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintRangeModeChanged(PrintRangeMode::All)),
                button(text("Current").size(12.0))
                    .padding([4, 10])
                    .style(if st.range_mode == PrintRangeMode::Current {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintRangeModeChanged(PrintRangeMode::Current)),
                button(text("Custom").size(12.0))
                    .padding([4, 10])
                    .style(if st.range_mode == PrintRangeMode::Custom {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintRangeModeChanged(PrintRangeMode::Custom)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let copies_row = row![
                text("Copies:").size(13.0).width(Length::Fixed(90.0)),
                button(text("-").size(13.0))
                    .padding([4, 10])
                    .style(Self::style_secondary)
                    .on_press(Message::PrintCopiesDelta(-1)),
                text(format!("{}", st.copies)).size(13.0).width(Length::Fixed(28.0)),
                button(text("+").size(13.0))
                    .padding([4, 10])
                    .style(Self::style_secondary)
                    .on_press(Message::PrintCopiesDelta(1)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let mut content = column![
                title_row("Print Document"),
                text(format!("{} ({} pages)", tab_info.0, tab_info.1)).size(13.0),
                printer_row,
                range_row,
            ]
            .spacing(10);
            if st.range_mode == PrintRangeMode::Custom {
                content = content.push(
                    text_input("e.g. 1-5, 8", &st.custom_range)
                        .on_input(Message::PrintCustomRangeChanged)
                        .on_submit(Message::PrintSubmit)
                        .padding(6)
                        .width(Length::Fill),
                );
            }
            content = content.push(copies_row);
            if let Some(ref err) = st.error {
                content = content.push(
                    text(err.as_str())
                        .size(12.5)
                        .color(self.error_text_color()),
                );
            }
            content = content.push(
                row![
                    Space::new().width(Length::Fill),
                    button(text("Cancel").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_secondary)
                        .on_press(Message::ClosePrintDialog),
                    button(text("Print").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_primary)
                        .on_press(Message::PrintSubmit),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            return Some(card(content.into(), 460.0));
        }

        if self.show_preferences {
            let section_hdr = |label: &'static str| {
                text(label).size(13.0).color(self.accent_heading_color())
            };
            let is_hc = self.settings.main_window.high_contrast;
            let is_light = self.settings.main_window.light_theme && !is_hc;
            let theme_row = row![
                text("UI Theme:").size(13.0).width(Length::Fixed(110.0)),
                button(text("Dark").size(12.5))
                    .padding([5, 14])
                    .style(if !is_light && !is_hc { Self::style_sidebar_btn_active } else { Self::style_secondary })
                    .on_press(Message::SetLightTheme(false)),
                button(text("Light").size(12.5))
                    .padding([5, 14])
                    .style(if is_light { Self::style_sidebar_btn_active } else { Self::style_secondary })
                    .on_press(Message::SetLightTheme(true)),
                button(text("High Contrast").size(12.5))
                    .padding([5, 14])
                    .style(if is_hc { Self::style_sidebar_btn_active } else { Self::style_secondary })
                    .on_press(Message::SetHighContrast(true)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let cur_scale = self.settings.main_window.clamped_ui_scale();
            let cur_pct = (cur_scale * 100.0).round() as u32;
            let mut scale_row = row![
                text("UI Scale:").size(13.0).width(Length::Fixed(110.0)),
                button(text("-").size(13.0))
                    .padding([4, 10])
                    .style(Self::style_secondary)
                    .on_press(Message::UiScaleDown),
                text(format!("{}%", cur_pct)).size(13.0).width(Length::Fixed(44.0)),
                button(text("+").size(13.0))
                    .padding([4, 10])
                    .style(Self::style_secondary)
                    .on_press(Message::UiScaleUp),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            for (label, val) in [("100%", 1.0), ("125%", 1.25), ("150%", 1.5), ("175%", 1.75), ("200%", 2.0)] {
                let active = (cur_scale - val).abs() < 0.02;
                scale_row = scale_row.push(
                    button(text(label).size(11.5))
                        .padding([4, 7])
                        .style(if active { Self::style_sidebar_btn_active } else { Self::style_secondary })
                        .on_press(Message::SetUiScale(val)),
                );
            }

            let cur_default_zoom = self.settings.document_view.default_scale_mode;
            let mut default_zoom_row = row![text("Default zoom:").size(13.0).width(Length::Fixed(105.0))]
                .spacing(6)
                .align_y(Alignment::Center);
            for (label, mode_id) in [("Fit Width", 1usize), ("Fit Page", 2usize), ("100%", 0usize)] {
                let active = cur_default_zoom == mode_id;
                default_zoom_row = default_zoom_row.push(
                    button(text(label).size(12.0))
                        .padding([4, 10])
                        .style(if active { Self::style_primary } else { Self::style_secondary })
                        .on_press(Message::SetDefaultScaleMode(mode_id)),
                );
            }

            let content = column![
                title_row("Preferences"),
                section_hdr("Appearance"),
                theme_row,
                scale_row,
                checkbox(self.settings.main_window.show_file_path_in_status).label("Show file path in status bar").on_toggle(|_| Message::ToggleStatusFilePath)
                    .size(16)
                    .text_size(13),
                section_hdr("Reading Defaults"),
                default_zoom_row,
                checkbox(self.settings.document_view.default_continuous).label("Continuous scroll by default").on_toggle(|_| Message::ToggleDefaultContinuous)
                    .size(16)
                    .text_size(13),
                checkbox(self.settings.document_view.invert_lightness).label("Invert page lightness (dark pages)").on_toggle(|_| Message::ToggleInvertLightness)
                    .size(16)
                    .text_size(13),
                checkbox(self.settings.document_view.sepia_tint).label("Sepia warm-paper page tint").on_toggle(|_| Message::ToggleSepiaTint)
                    .size(16)
                    .text_size(13),
                checkbox(self.settings.document_view.unwrap_copied_text).label("Unwrap line breaks when copying text").on_toggle(|_| Message::ToggleUnwrapCopiedText)
                    .size(16)
                    .text_size(13),
                section_hdr("Session & History"),
                checkbox(self.settings.main_window.restore_tabs).label("Restore open tabs on startup").on_toggle(|_| Message::ToggleRestoreTabs)
                    .size(16)
                    .text_size(13),
                checkbox(self.settings.main_window.restore_per_file_settings).label("Remember per-file reading position").on_toggle(|_| Message::ToggleRestorePerFile)
                    .size(16)
                    .text_size(13),
                checkbox(self.settings.main_window.track_recently_used).label("Track recently opened files").on_toggle(|_| Message::ToggleTrackRecent)
                    .size(16)
                    .text_size(13),
                section_hdr("Accessibility & Voice (Kokoro-82M)"),
                checkbox(self.settings.accessibility.screen_reader_announcements)
                    .label("Screen reader announcements")
                    .on_toggle(|_| Message::ToggleScreenReaderAnnouncements)
                    .size(16)
                    .text_size(13),
                {
                    let cur_voice = &self.settings.accessibility.tts_voice;
                    let mut vrow = row![text("Voice:").size(13.0).width(Length::Fixed(70.0))]
                        .spacing(6)
                        .align_y(Alignment::Center);
                    for &(id, label) in crate::a11y::KOKORO_VOICES {
                        let active = cur_voice == id;
                        vrow = vrow.push(
                            button(text(label).size(11.5))
                                .padding([4, 8])
                                .style(if active { Self::style_sidebar_btn_active } else { Self::style_secondary })
                                .on_press(Message::SetTtsVoice(id.to_string())),
                        );
                    }
                    vrow
                },
                {
                    let cur_speed = self.settings.accessibility.clamped_tts_speed();
                    let mut srow = row![text("Speed:").size(13.0).width(Length::Fixed(70.0))]
                        .spacing(6)
                        .align_y(Alignment::Center);
                    for (label, val) in [("0.85x", 0.85f32), ("1.0x", 1.0), ("1.15x", 1.15), ("1.3x", 1.3)] {
                        let active = (cur_speed - val).abs() < 0.02;
                        srow = srow.push(
                            button(text(label).size(11.5))
                                .padding([4, 8])
                                .style(if active { Self::style_sidebar_btn_active } else { Self::style_secondary })
                                .on_press(Message::SetTtsSpeed(val)),
                        );
                    }
                    let ready = crate::a11y::kokoro_status(&self.settings.accessibility.tts_voice)
                        == crate::a11y::KokoroStatus::Ready;
                    let dl_label = if self.kokoro_downloading {
                        "Downloading..."
                    } else if ready {
                        "Kokoro-82M Ready"
                    } else {
                        "Download Kokoro Voice (~92 MB)"
                    };
                    let mut dl_btn = button(text(dl_label).size(11.5)).padding([4, 10]);
                    if !self.kokoro_downloading && !ready {
                        dl_btn = dl_btn
                            .style(Self::style_primary)
                            .on_press(Message::DownloadKokoroVoice);
                    } else {
                        dl_btn = dl_btn.style(Self::style_secondary);
                    }
                    srow.push(Space::new().width(Length::Fill)).push(dl_btn)
                },
            ]
            .spacing(10);
            return Some(card(content.into(), 520.0));
        }

        if self.note_dialog_sel.is_some() {
            let content = column![
                title_row("Add Note"),
                text_input("Enter note for highlighted region...", &self.note_input)
                    .id(self.note_input_id.clone())
                    .on_input(Message::NoteInputChanged)
                    .on_submit(Message::NoteSubmit)
                    .padding(8)
                    .width(Length::Fill),
                row![
                    Space::new().width(Length::Fill),
                    button(text("Cancel").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_secondary)
                        .on_press(Message::NoteCancel),
                    button(text("Save Note").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_primary)
                        .on_press(Message::NoteSubmit),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(12);
            return Some(card(content.into(), 440.0));
        }

        if let Some(ref st) = self.print_dialog {
            let tab_info = self
                .active_tab()
                .map(|t| {
                    let name = t.path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    (name, t.canvas.page_count())
                })
                .unwrap_or_else(|| ("document.pdf".to_string(), 0));
            let mut printer_row = row![
                text("Printer:").size(13.0).width(Length::Fixed(90.0)),
                button(text("Default").size(12.0))
                    .padding([4, 10])
                    .style(if st.selected_printer.is_none() {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintSelectPrinter(None)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            for (i, p) in st.printers.iter().take(3).enumerate() {
                printer_row = printer_row.push(
                    button(text(p.as_str()).size(12.0))
                        .padding([4, 10])
                        .style(if st.selected_printer == Some(i) {
                            Self::style_sidebar_btn_active
                        } else {
                            Self::style_secondary
                        })
                        .on_press(Message::PrintSelectPrinter(Some(i))),
                );
            }

            let range_row = row![
                text("Pages:").size(13.0).width(Length::Fixed(90.0)),
                button(text("All").size(12.0))
                    .padding([4, 10])
                    .style(if st.range_mode == PrintRangeMode::All {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintRangeModeChanged(PrintRangeMode::All)),
                button(text("Current").size(12.0))
                    .padding([4, 10])
                    .style(if st.range_mode == PrintRangeMode::Current {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintRangeModeChanged(PrintRangeMode::Current)),
                button(text("Custom").size(12.0))
                    .padding([4, 10])
                    .style(if st.range_mode == PrintRangeMode::Custom {
                        Self::style_sidebar_btn_active
                    } else {
                        Self::style_secondary
                    })
                    .on_press(Message::PrintRangeModeChanged(PrintRangeMode::Custom)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let copies_row = row![
                text("Copies:").size(13.0).width(Length::Fixed(90.0)),
                button(text("-").size(13.0))
                    .padding([4, 10])
                    .style(Self::style_secondary)
                    .on_press(Message::PrintCopiesDelta(-1)),
                text(format!("{}", st.copies)).size(13.0).width(Length::Fixed(28.0)),
                button(text("+").size(13.0))
                    .padding([4, 10])
                    .style(Self::style_secondary)
                    .on_press(Message::PrintCopiesDelta(1)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let mut content = column![
                title_row("Print Document"),
                text(format!("{} ({} pages)", tab_info.0, tab_info.1)).size(13.0),
                printer_row,
                range_row,
            ]
            .spacing(10);
            if st.range_mode == PrintRangeMode::Custom {
                content = content.push(
                    text_input("e.g. 1-5, 8", &st.custom_range)
                        .on_input(Message::PrintCustomRangeChanged)
                        .on_submit(Message::PrintSubmit)
                        .padding(6)
                        .width(Length::Fill),
                );
            }
            content = content.push(copies_row);
            if let Some(ref err) = st.error {
                content = content.push(
                    text(err.as_str())
                        .size(12.5)
                        .color(self.error_text_color()),
                );
            }
            content = content.push(
                row![
                    Space::new().width(Length::Fill),
                    button(text("Cancel").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_secondary)
                        .on_press(Message::ClosePrintDialog),
                    button(text("Print").size(13.0))
                        .padding([6, 14])
                        .style(Self::style_primary)
                        .on_press(Message::PrintSubmit),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            return Some(card(content.into(), 460.0));
        }

        if self.show_properties {
            let tab = self.active_tab()?;
            let m = tab.backend.document_metadata();
            let size = std::fs::metadata(&tab.path)
                .map(|f| format!("{:.2} MB ({} bytes)", f.len() as f64 / 1_048_576.0, f.len()))
                .unwrap_or_default();
            let page_size = tab.canvas.page_sizes.get(tab.current_page)
                .map(|(w, h)| format!("{:.0} × {:.0} pt ({:.1} × {:.1} cm)", w, h, w / 72.0 * 2.54, h / 72.0 * 2.54))
                .unwrap_or_default();
            let pairs = vec![
                ("File:", tab.path.to_string_lossy().to_string()),
                ("Title:", m.title),
                ("Subject:", m.subject),
                ("Author:", m.author),
                ("Keywords:", m.keywords),
                ("Created:", m.created),
                ("Modified:", m.modified),
                ("Application:", m.creator),
                ("PDF Producer:", m.producer),
                ("PDF Version:", m.pdf_version),
                ("File Size:", size),
                ("Pages:", tab.canvas.page_count().to_string()),
                ("Page Size:", page_size),
            ];
            let content = column![title_row("Document Properties"), kv_rows(pairs)].spacing(14);
            return Some(card(content.into(), 560.0));
        }

        if self.show_shortcuts {
            let pairs = vec![
                ("Ctrl+O", "Open document".to_string()),
                ("R / Ctrl+R", "Reload document".to_string()),
                ("Ctrl+W / Ctrl+Q", "Close tab / Exit".to_string()),
                ("Ctrl+Tab", "Next tab (Shift: previous)".to_string()),
                ("Ctrl+Shift+T", "Reopen closed tab".to_string()),
                ("Ctrl+F, F3", "Find, find next (Shift+F3: previous)".to_string()),
                ("Ctrl+G", "Go to page".to_string()),
                ("Ctrl+D", "Document properties".to_string()),
                ("Ctrl+P", "Print document".to_string()),
                ("Ctrl+,", "Preferences".to_string()),
                ("N/P, J/K, PgDn/PgUp", "Next / previous page".to_string()),
                ("Space", "Next page (Shift: previous)".to_string()),
                ("Home / End", "First / last page".to_string()),
                ("Ctrl+6 / 7 / 8", "Single / Facing / Book view".to_string()),
                ("C", "Toggle continuous".to_string()),
                ("+ / - / 0", "Zoom in / out / actual size".to_string()),
                ("Ctrl+Alt+= / - / 0", "UI scale larger / smaller / 100%".to_string()),
                ("Ctrl+1 / 2 / 3", "Actual size / Fit page / Fit width".to_string()),
                ("Ctrl + Wheel", "Zoom in / out".to_string()),
                ("Click & Drag", "Pan zoomed page (hand tool)".to_string()),
                ("Shift+Drag / Ctrl+C", "Select text / copy to clipboard".to_string()),
                ("Alt+Left / Alt+Right", "Navigate Back / Forward in history".to_string()),
                ("Middle-click", "Toggle Pan / Text Select (on page) or Close tab".to_string()),
                ("Right / Middle-drag", "Pan document anytime".to_string()),
                ("Ctrl+A", "Select all text on current page".to_string()),
                ("Ctrl+H / Ctrl+M", "Highlight selection / add note".to_string()),
                ("Ctrl+Shift+Left/Right", "Rotate left / right".to_string()),
                ("Ctrl+I", "Invert lightness (dark pages)".to_string()),
                ("F5 / F8 / F11 / F12", "Presentation / toolbar / fullscreen / sidebar".to_string()),
                ("F10", "Menu bar (Arrows / Enter)".to_string()),
                (":  /  /", "Command palette: page / search".to_string()),
            ];
            let content = column![title_row("Keyboard Shortcuts"), kv_rows(pairs)].spacing(14);
            return Some(card(content.into(), 520.0));
        }
        None
    }

    /// Contents of each dropdown, built fresh from current state (check marks, tabs, bookmarks).
    fn menu_entries(&self, menu: ActiveMenu) -> Vec<MenuEntry<Message>> {
        use MenuEntry as E;
        let tab = self.active_tab();
        let mode = tab.map(|t| t.canvas.view_mode());
        let continuous = tab.map_or(false, |t| t.canvas.is_continuous());
        match menu {
            ActiveMenu::File => {
                let mut v = vec![E::item("Open...", "Ctrl+O", Message::TriggerFilePicker)];
                if let Some(i) = self.active_tab_index {
                    v.push(E::item("Close", "Ctrl+W", Message::CloseTab(i)));
                    v.push(E::item("Reload", "R", Message::ReloadActiveTab));
                    v.push(E::item("Print...", "Ctrl+P", Message::OpenPrintDialog));
                    v.push(E::item("Export Annotations (Markdown)...", "", Message::ExportAnnotations));
                    v.push(E::item("Export Annotated PDF...", "", Message::ExportAnnotatedPdf));
                }
                if !self.recent_files.is_empty() {
                    v.push(E::Separator);
                    for path in self.recent_files.iter().take(8) {
                        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                        v.push(E::item(name, "", Message::OpenFile(path.clone())));
                    }
                }
                v.push(E::Separator);
                if self.active_tab().is_some() {
                    v.push(E::item("Open Containing Folder", "", Message::OpenContainingFolder));
                    v.push(E::item("Copy File Path", "", Message::CopyActiveFilePath));
                }
                v.extend([
                    E::item("Properties", "Ctrl+D", Message::ToggleProperties),
                    E::Separator,
                    E::item("Exit", "Ctrl+Q", Message::Quit),
                ]);
                v
            }
            ActiveMenu::Edit => vec![
                E::item("Copy", "Ctrl+C", Message::CopySelection),
                E::item("Copy Page Text", "Ctrl+Shift+C", Message::CopyPageText),
                E::item("Select Page Text", "Ctrl+A", Message::SelectAllPage),
                E::item("Highlight Selection", "Ctrl+H", Message::HighlightSelection),
                E::item("Add Note...", "Ctrl+M", Message::OpenNoteDialog),
                E::check("Text Select Mode", "Shift+Drag", self.text_select_mode, Message::ToggleTextSelectMode),
                E::Separator,
                E::item("Find...", "Ctrl+F", Message::ToggleSearch),
                E::item("Find Next", "F3", Message::FindNext),
                E::item("Find Previous", "Shift+F3", Message::FindPrev),
                E::Separator,
                E::item("Go to Page...", "Ctrl+G", Message::FocusPageInput),
                E::item("Command Palette", ":", Message::ToggleHud(String::new())),
                E::Separator,
                E::item("Preferences...", "Ctrl+,", Message::TogglePreferences),
            ],
            ActiveMenu::View => vec![
                E::check("Single Page", "Ctrl+6", mode == Some(ViewMode::Single), Message::SetViewMode(ViewMode::Single)),
                E::check("Facing", "Ctrl+7", mode == Some(ViewMode::Facing), Message::SetViewMode(ViewMode::Facing)),
                E::check("Book View", "Ctrl+8", mode == Some(ViewMode::Book), Message::SetViewMode(ViewMode::Book)),
                E::check("Continuous", "C", continuous, Message::ToggleContinuous),
                E::Separator,
                E::item("Rotate Left", "Ctrl+Shift+Left", Message::RotateLeft),
                E::item("Rotate Right", "Ctrl+Shift+Right", Message::RotateRight),
                E::Separator,
                E::item("Zoom In", "+", Message::ZoomIn),
                E::item("Zoom Out", "-", Message::ZoomOut),
                E::item("Actual Size", "Ctrl+1", Message::ZoomActual),
                E::check("Fit Page", "Ctrl+2", self.active_tab().map(|t| t.canvas.zoom_mode()) == Some(ZoomMode::FitPage), Message::FitPage),
                E::check("Fit Width", "Ctrl+3", self.active_tab().map(|t| t.canvas.zoom_mode()) == Some(ZoomMode::FitWidth), Message::FitWidth),
                E::Separator,
                E::check("Invert Lightness", "Ctrl+I", self.settings.document_view.invert_lightness, Message::ToggleInvertLightness),
                E::check("Sepia Paper Tint", "", self.settings.document_view.sepia_tint, Message::ToggleSepiaTint),
                E::Separator,
                E::item("Read Page Aloud", "Ctrl+Shift+R", Message::ReadPageAloud),
                E::item("Stop Reading", "Esc", Message::StopReading),
                E::Separator,
                E::check("Toolbar", "F8", self.toolbar_visible, Message::ToggleToolbar),
                E::check("Sidebar", "F12", self.sidebar_visible, Message::ToggleSidebar),
                E::check("Fullscreen", "F11", self.fullscreen && self.presentation.is_none(), Message::ToggleFullscreen),
                E::check("Presentation", "F5", self.presentation.is_some(), Message::TogglePresentation),
            ],
            ActiveMenu::Tabs => {
                let mut v: Vec<_> = self.tabs.iter().enumerate().map(|(i, t)| {
                    let name = t.path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    E::check(name, "", Some(i) == self.active_tab_index, Message::SetActiveTab(i))
                }).collect();
                if self.tabs.len() > 1 {
                    v.extend([
                        E::Separator,
                        E::item("Next Tab", "Ctrl+Tab", Message::NextTab),
                        E::item("Previous Tab", "Ctrl+Shift+Tab", Message::PrevTab),
                        E::item("Close Other Tabs", "", Message::CloseOtherTabs),
                    ]);
                }
                if !self.closed_tabs.is_empty() {
                    if !v.is_empty() {
                        v.push(E::Separator);
                    }
                    v.push(E::item("Reopen Closed Tab", "Ctrl+Shift+T", Message::ReopenClosedTab));
                }
                if v.is_empty() {
                    v.push(E::item("No open documents", "", Message::CloseMenu));
                }
                v
            }
            ActiveMenu::Bookmarks => {
                let mut v = vec![E::item("Add Bookmark", "", Message::AddBookmark)];
                if let Some(t) = tab {
                    if !t.bookmarks.is_empty() {
                        v.push(E::Separator);
                    }
                    v.extend(t.bookmarks.iter().map(|b| {
                        E::item(b.label.clone(), format!("p. {}", b.page + 1), Message::JumpToBookmark(b.page))
                    }));
                }
                v
            }
            ActiveMenu::Help => vec![
                E::item("Keyboard Shortcuts", "", Message::HelpMenuSelected(HelpOption::Shortcuts)),
            ],
        }
    }

    fn context_menu_entries(&self) -> Vec<MenuEntry<Message>> {
        use MenuEntry as E;
        let mut v = Vec::new();
        let Some(tab) = self.active_tab() else {
            return vec![E::item("Open...", "Ctrl+O", Message::TriggerFilePicker)];
        };
        if tab.canvas.has_selection() {
            v.push(E::item("Copy", "Ctrl+C", Message::CopySelection));
            v.push(E::item("Highlight Selection", "Ctrl+H", Message::HighlightSelection));
            v.push(E::item("Add Note...", "Ctrl+M", Message::OpenNoteDialog));
            v.push(E::item("Clear Selection", "Esc", Message::ClearSelection));
            v.push(E::Separator);
        }
        if tab.nav_history.can_go_back() || tab.nav_history.can_go_forward() {
            if tab.nav_history.can_go_back() {
                v.push(E::item("Back", "Alt+Left", Message::NavigateBack));
            }
            if tab.nav_history.can_go_forward() {
                v.push(E::item("Forward", "Alt+Right", Message::NavigateForward));
            }
            v.push(E::Separator);
        }
        v.push(E::check("Text Select Mode", "Middle-click", self.text_select_mode, Message::ToggleTextSelectMode));
        v.push(E::check("Fit Width", "Ctrl+3", tab.canvas.zoom_mode() == ZoomMode::FitWidth, Message::FitWidth));
        v.push(E::check("Fit Page", "Ctrl+2", tab.canvas.zoom_mode() == ZoomMode::FitPage, Message::FitPage));
        v.push(E::item("Actual Size", "Ctrl+1", Message::ZoomActual));
        v.push(E::Separator);
        v.push(E::item("Rotate Left", "Ctrl+Shift+Left", Message::RotateLeft));
        v.push(E::item("Rotate Right", "Ctrl+Shift+Right", Message::RotateRight));
        v.push(E::item("Add Bookmark", "", Message::AddBookmark));
        v.push(E::Separator);
        v.push(E::item("Find...", "Ctrl+F", Message::ToggleSearch));
        v.push(E::item("Document Properties", "Ctrl+D", Message::ToggleProperties));
        v.push(E::item("Print...", "Ctrl+P", Message::OpenPrintDialog));
        v.push(E::item("Open Containing Folder", "", Message::OpenContainingFolder));
        v
    }

    fn is_light(&self) -> bool {
        self.settings.main_window.light_theme
    }

    fn accent_heading_color(&self) -> Color {
        if self.is_light() {
            Color::from_rgb(0.08, 0.36, 0.72)
        } else {
            Color::from_rgb(0.20, 0.60, 1.0)
        }
    }

    fn muted_text_color(&self) -> Color {
        if self.is_light() {
            Color::from_rgb(0.32, 0.32, 0.38)
        } else {
            Color::from_rgb(0.60, 0.60, 0.65)
        }
    }

    fn error_text_color(&self) -> Color {
        if self.is_light() {
            Color::from_rgb(0.70, 0.12, 0.12)
        } else {
            Color::from_rgb(0.90, 0.42, 0.42)
        }
    }

    fn step_menu_selection(&self, menu: ActiveMenu, delta: isize) -> Option<usize> {
        let entries = self.menu_entries(menu);
        let item_indices: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| matches!(e, MenuEntry::Item { .. }).then_some(i))
            .collect();
        if item_indices.is_empty() {
            return None;
        }
        let pos = self
            .menu_selected_index
            .and_then(|cur| item_indices.iter().position(|&i| i == cur));
        let next_pos = match pos {
            Some(p) => (p as isize + delta).rem_euclid(item_indices.len() as isize) as usize,
            None if delta >= 0 => 0,
            None => item_indices.len() - 1,
        };
        Some(item_indices[next_pos])
    }

    fn tip<'a>(el: impl Into<Element<'a, Message>>, label: &'static str) -> Element<'a, Message> {
        tooltip(el, label, tooltip::Position::Bottom)
            .style(tooltip_style)
            .into()
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.active_tab_index.and_then(|i| self.tabs.get(i))
    }

    fn apply_ui_scale(&mut self, new_scale: f64) {
        let old_scale = self.settings.main_window.clamped_ui_scale();
        let clamped = if new_scale.is_finite() {
            new_scale.clamp(crate::settings::UI_SCALE_MIN, crate::settings::UI_SCALE_MAX)
        } else {
            1.0
        };
        if (clamped - old_scale).abs() > f64::EPSILON {
            let ratio = (old_scale / clamped) as f32;
            self.window_size = (self.window_size.0 * ratio, self.window_size.1 * ratio);
            self.settings.main_window.ui_scale = clamped;
            let _ = self.settings.save(&self.settings_path);
        }
    }

    fn viewport_size(&self) -> (f32, f32) {
        if self.presentation.is_some() {
            return (self.window_size.0.max(200.0), self.window_size.1.max(200.0));
        }
        let sidebar_w = if self.sidebar_visible && self.active_tab().is_some() {
            260.0
        } else {
            0.0
        };
        let vw = (self.window_size.0 - sidebar_w - 24.0).max(200.0);
        let chrome_h = if self.fullscreen {
            0.0
        } else {
            30.0 + 34.0 + 28.0
                + if self.toolbar_visible { 44.0 } else { 0.0 }
                + if self.search_open { 42.0 } else { 0.0 }
        };
        let vh = (self.window_size.1 - chrome_h).max(200.0);
        (vw, vh)
    }

    fn apply_default_zoom_to_canvas(&self, canvas: &mut DocumentCanvas, current_page: usize) {
        let (vw, vh) = self.viewport_size();
        match self.settings.document_view.default_scale_mode {
            1 => canvas.fit_width(current_page, vw),
            2 => canvas.fit_page(current_page, vw, vh),
            _ => canvas.set_zoom(self.settings.document_view.default_scale_factor as f32),
        }
    }

    fn reapply_active_fit_mode(&mut self) -> Task<Message> {
        let (vw, vh) = self.viewport_size();
        let changed = if let Some(idx) = self.active_tab_index {
            if let Some(tab) = self.tabs.get_mut(idx) {
                tab.canvas.apply_fit_mode(tab.current_page, vw, vh)
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            self.scroll_to_active_page()
        } else {
            Task::none()
        }
    }

    fn reapply_active_fit_mode_live(&mut self) -> Task<Message> {
        let (vw, vh) = self.viewport_size();
        let changed = if let Some(idx) = self.active_tab_index {
            if let Some(tab) = self.tabs.get_mut(idx) {
                tab.canvas.apply_fit_mode_live(tab.current_page, vw, vh)
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            self.resize_deadline =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(150));
            self.scroll_to_active_page()
        } else {
            Task::none()
        }
    }

    /// Single entry point for page changes: clamps, syncs the page box, scrolls the
    /// continuous view to the page, and persists the session.
    fn go_to_page(&mut self, page: usize) -> Task<Message> {
        self.go_to_page_with_history(page, true)
    }

    fn go_to_page_with_history(&mut self, page: usize, record_history: bool) -> Task<Message> {
        self.status_notice = None;
        let Some(tab) = self.active_tab_index.and_then(|i| self.tabs.get_mut(i)) else {
            return Task::none();
        };
        let count = tab.canvas.page_count();
        if count == 0 {
            return Task::none();
        }
        let page = page.min(count - 1);
        if record_history {
            tab.nav_history.record_jump(tab.current_page, page);
        }
        tab.current_page = page;
        let cmd = tab.canvas.scroll_to_page(page).map(Message::CanvasAction);
        self.page_input_value = (page + 1).to_string();
        self.save_session();
        cmd
    }

    /// Scrolls the active tab's continuous view to its current page without mutating state or rewriting the DB.
    fn scroll_to_active_page(&self) -> Task<Message> {
        let Some(tab) = self.active_tab() else {
            return Task::none();
        };
        tab.canvas.scroll_to_page(tab.current_page).map(Message::CanvasAction)
    }

    /// Next page (wrapping) containing the current search text, scanning forward or backward
    /// from the current page. `include_current` lets a fresh search match the page in view.
    fn find_match_page(&self, forward: bool, include_current: bool) -> Option<usize> {
        let tab = self.active_tab()?;
        let query = self.search_input.trim();
        let total = tab.canvas.page_count();
        if query.is_empty() || total == 0 {
            return None;
        }
        let start = if include_current { 0 } else { 1 };
        (start..=total).map(|step| {
            if forward {
                (tab.current_page + step) % total
            } else {
                (tab.current_page + total * 2 - step) % total
            }
        })
        .find(|&p| tab.backend.search_page(p, query).map_or(false, |m| !m.is_empty()))
    }

    fn refresh_recent_files(&mut self) {
        if !self.settings.main_window.track_recently_used {
            self.recent_files.clear();
            return;
        }
        let limit = self.settings.main_window.recently_used_count;
        self.recent_files = self
            .db
            .as_ref()
            .and_then(|db_mgr| db_mgr.recent_files(limit).ok())
            .unwrap_or_default()
            .into_iter()
            .map(PathBuf::from)
            .filter(|p| p.exists())
            .collect();
    }

    fn push_closed_tab(&mut self, path: PathBuf) {
        self.closed_tabs.retain(|p| p != &path);
        self.closed_tabs.push(path);
        if self.closed_tabs.len() > 20 {
            self.closed_tabs.remove(0);
        }
    }

    fn save_tab_per_file(db_mgr: &DatabaseManager, tab: &Tab) {
        let _ = db_mgr.save_per_file_settings(&PerFileSettings {
            file_path: tab.path.to_string_lossy().to_string(),
            current_page: tab.current_page,
            continuous_mode: tab.canvas.is_continuous(),
            scale_mode: 0,
            scale_factor: tab.canvas.scale() as f64,
            rotation: tab.canvas.rotation.to_degrees(),
            view_mode: tab.canvas.view_mode().to_db(),
        });
    }

    fn apply_per_file_settings(canvas: &mut DocumentCanvas, pfs: &PerFileSettings) -> usize {
        canvas.set_zoom(pfs.scale_factor as f32);
        canvas.set_continuous(pfs.continuous_mode);
        canvas.set_view_mode(ViewMode::from_db(pfs.view_mode));
        canvas.set_rotation(crate::canvas::PageRotation::from_degrees(pfs.rotation));
        pfs.current_page.min(canvas.page_count().saturating_sub(1))
    }

    fn save_session(&self) {
        let Some(ref db_mgr) = self.db else { return; };
        let mut saved_states = Vec::new();
        for tab in &self.tabs {
            saved_states.push(TabState {
                file_path: tab.path.to_string_lossy().to_string(),
                current_page: tab.current_page,
                continuous_mode: tab.canvas.is_continuous(),
                scale_mode: 0,
                scale_factor: tab.canvas.scale() as f64,
                rotation: tab.canvas.rotation.to_degrees(),
                view_mode: tab.canvas.view_mode().to_db(),
            });
            Self::save_tab_per_file(db_mgr, tab);
        }
        let _ = db_mgr.save_tabs(&saved_states);
    }

    fn update_hud_results(&mut self) {
        self.hud_results.clear();
        self.hud_selected_index = 0;

        let input = self.hud_input.trim();
        if input.starts_with(':') {
            let page_str = &input[1..];
            if let Ok(page) = page_str.parse::<usize>() {
                self.hud_results.push(format!("Go to page {}", page));
            }
        } else if input.starts_with('/') {
            let query = &input[1..];
            if !query.is_empty() {
                self.hud_results.push(format!("Search document for '{}'", query));
            }
        } else {
            let commands = vec![
                "Open Document",
                "Reload Document",
                "Zoom In",
                "Zoom Out",
                "Add Bookmark",
                "Fit Page Width",
                "Fit Page Height",
                "Invert Lightness",
                "Toggle Dark Mode",
                "Preferences",
                "Print Document",
                "Reopen Closed Tab",
                "Close Other Tabs",
                "Open Containing Folder",
                "Highlight Selection",
                "Add Note",
                "Presentation Mode",
                "Copy Selection",
                "Select Page Text",
                "Toggle Text Select Mode",
                "Toggle Status Bar File Path",
                "Copy File Path",
                "UI Scale Larger",
                "UI Scale Smaller",
                "UI Scale 100%",
                "UI Scale 125%",
                "UI Scale 150%",
                "UI Scale 175%",
                "UI Scale 200%",
            ];
            for cmd in commands {
                if input.is_empty() || cmd.to_lowercase().contains(&input.to_lowercase()) {
                    self.hud_results.push(cmd.to_string());
                }
            }
        }
    }
}

fn truncate_path_left(path: &str, max_chars: usize) -> String {
    let count = path.chars().count();
    if count <= max_chars {
        return path.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let tail: String = path.chars().skip(count.saturating_sub(keep)).collect();
    format!("…{}", tail)
}

fn open_containing_folder(path: &std::path::Path) {
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(target_os = "linux")]
    if let Some(parent) = canon.parent() {
        let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(&canon).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", canon.display()))
            .spawn();
    }
}

fn open_external_uri(uri: &str) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(uri).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(uri).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", uri])
        .spawn();
}

fn file_mtime(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn is_pdf_extension(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map_or(false, |e| e.eq_ignore_ascii_case("pdf"))
}

#[cfg(test)]
mod tests {
    use super::is_pdf_extension;
    use std::path::Path;

    #[test]
    fn is_pdf_extension_accepts_pdf_case_insensitively() {
        assert!(is_pdf_extension(Path::new("book.pdf")));
        assert!(is_pdf_extension(Path::new("/tmp/MANUAL.PDF")));
        assert!(!is_pdf_extension(Path::new("notes.txt")));
        assert!(!is_pdf_extension(Path::new("image.png")));
        assert!(!is_pdf_extension(Path::new("no_extension")));
    }

    #[test]
    fn truncate_path_left_preserves_filename_end() {
        assert_eq!(super::truncate_path_left("/short/a.pdf", 20), "/short/a.pdf");
        let long = "/home/user/Documents/RPGs/Changeling/PlayersGuide.pdf";
        let truncated = super::truncate_path_left(long, 24);
        assert!(truncated.starts_with('…'));
        assert!(truncated.ends_with("PlayersGuide.pdf"));
        assert_eq!(truncated.chars().count(), 24);
    }

    #[test]
    fn nav_history_back_forward_round_trip_and_branching() {
        let mut h = super::NavHistory::default();
        assert!(!h.can_go_back());
        assert!(!h.can_go_forward());

        h.record_jump(2, 18);
        h.record_jump(18, 45);
        assert!(h.can_go_back());
        assert_eq!(h.go_back(45), Some(18));
        assert!(h.can_go_forward());
        assert_eq!(h.go_back(18), Some(2));
        assert!(!h.can_go_back());
        assert_eq!(h.go_forward(2), Some(18));

        // New jump clears forward history
        h.record_jump(18, 90);
        assert!(!h.can_go_forward());
        assert_eq!(h.go_back(90), Some(18));
    }

    #[test]
    fn format_annotations_markdown_renders_bookmarks_and_notes() {
        let bm = vec![crate::db::Bookmark {
            file_path: "Guide.pdf".to_string(),
            page: 4,
            label: "Chapter 2".to_string(),
            comment: String::new(),
            modified: "0".to_string(),
        }];
        let anns = vec![
            crate::db::Annotation {
                id: 1,
                file_path: "Guide.pdf".to_string(),
                page: 1,
                u0: 0.1,
                v0: 0.1,
                u1: 0.5,
                v1: 0.2,
                note: String::new(),
            },
            crate::db::Annotation {
                id: 2,
                file_path: "Guide.pdf".to_string(),
                page: 7,
                u0: 0.2,
                v0: 0.3,
                u1: 0.6,
                v1: 0.4,
                note: "Key rule".to_string(),
            },
        ];
        let md = super::format_annotations_markdown("Guide.pdf", &bm, &anns);
        assert!(md.starts_with("# Guide.pdf\n\n"));
        assert!(md.contains("## Bookmarks\n\n- **Page 5** — Chapter 2\n"));
        assert!(md.contains("- **Page 2** — *Highlight*\n"));
        assert!(md.contains("- **Page 8** — Key rule\n"));
    }
}

fn format_annotations_markdown(
    doc_title: &str,
    bookmarks: &[crate::db::Bookmark],
    annotations: &[crate::db::Annotation],
) -> String {
    let mut out = format!("# {}\n\n", doc_title);
    if bookmarks.is_empty() && annotations.is_empty() {
        out.push_str("_No bookmarks or annotations._\n");
        return out;
    }
    if !bookmarks.is_empty() {
        out.push_str("## Bookmarks\n\n");
        for bm in bookmarks {
            out.push_str(&format!("- **Page {}** — {}\n", bm.page + 1, bm.label));
        }
        out.push('\n');
    }
    if !annotations.is_empty() {
        out.push_str("## Highlights & Notes\n\n");
        for ann in annotations {
            let body = if ann.note.trim().is_empty() {
                "*Highlight*".to_string()
            } else {
                ann.note.trim().to_string()
            };
            out.push_str(&format!("- **Page {}** — {}\n", ann.page + 1, body));
        }
    }
    out
}
