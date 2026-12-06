use std::{cell::RefCell, rc::Rc, sync::Arc};

use glyph_document::{Alignment, Kind, List, Mark, ParagraphFormat, Selection, Style};
use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, MouseButton, Pixels, Point, Stateful, Window,
    canvas, div, fill, point, prelude::*, px, rgb, size,
};

use crate::{
    Workspace,
    files::Export,
    page,
    search::{Search, text_field},
    theme::Theme,
    ui::{Icon, Tip, command, icon, separator},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Menu {
    File,
    Edit,
    View,
    Insert,
    Format,
    Tools,
    Extensions,
    Snippets,
    Help,
    Share,
    Zoom,
    Paragraph,
    Font,
    Size,
    Color,
    Highlight,
    Alignment,
    Spacing,
    Lists,
    Image,
    Search,
    Find,
    RenameTab,
    Link,
    Comment,
    AltText,
    Spelling,
    WordLayout,
}

impl Menu {
    fn is_panel(self) -> bool {
        matches!(
            self,
            Self::Search
                | Self::Snippets
                | Self::Find
                | Self::RenameTab
                | Self::Link
                | Self::Comment
                | Self::AltText
                | Self::Spelling
                | Self::WordLayout
                | Self::Help
        )
    }

    fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::View => "View",
            Self::Insert => "Insert",
            Self::Format => "Format",
            Self::Tools => "Tools",
            Self::Extensions => "Extensions",
            Self::Snippets => "Text snippets",
            Self::Help => "Help",
            Self::Share => "Share a copy",
            Self::Zoom => "Zoom",
            Self::Paragraph => "Paragraph style",
            Self::Font => "Font family",
            Self::Size => "Font size",
            Self::Color => "Text color",
            Self::Highlight => "Highlight",
            Self::Alignment => "Alignment",
            Self::Spacing => "Line spacing",
            Self::Lists => "Lists",
            Self::Image => "Image options",
            Self::Search => "Search commands",
            Self::Find => "Поиск по документу",
            Self::RenameTab => "Переименовать вкладку",
            Self::Link => "Link",
            Self::Comment => "Comments",
            Self::AltText => "Image description",
            Self::Spelling => "Check spelling",
            Self::WordLayout => "Tables & page text",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Show(Menu),
    New,
    Open,
    Save,
    SaveAs,
    Export(Export),
    Print,
    CopyPath,
    RevealFile,
    Star,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Zoom(u16),
    Ruler,
    Outline,
    Toolbar,
    Kind(Kind),
    Mark(Mark),
    Font(Option<&'static str>),
    Size(u16),
    StepSize(i16),
    Align(Alignment),
    List(List),
    Space(u16),
    Indent(i16),
    Clear,
    Paint,
    PageBreak,
    InsertImage,
    ImportSnippets,
    ResizeImage(u16),
    RemoveImage,
    RemoveLink,
    FollowLink,
    WordCount,
    CheckSpelling(&'static str),
}

#[derive(Clone, Copy)]
struct Entry(&'static str, Action);

const MENU_BAR: [Menu; 8] = [
    Menu::File,
    Menu::Edit,
    Menu::View,
    Menu::Insert,
    Menu::Format,
    Menu::Tools,
    Menu::Extensions,
    Menu::Help,
];
const FILE: &[Entry] = &[
    Entry("New document", Action::New),
    Entry("Open…", Action::Open),
    Entry("Save", Action::Save),
    Entry("Save Glyph copy…", Action::SaveAs),
    Entry("Export as Word (.docx)…", Action::Export(Export::Word)),
    Entry("Export as PDF…", Action::Export(Export::Pdf)),
    Entry("Export as text…", Action::Export(Export::Text)),
    Entry("Print…", Action::Print),
    Entry("Favorite / unfavorite", Action::Star),
    Entry("Copy file path", Action::CopyPath),
    Entry("Show in folder", Action::RevealFile),
];
const SHARE: &[Entry] = &[
    Entry("Save a Word copy…", Action::Export(Export::Word)),
    Entry("Save a PDF copy…", Action::Export(Export::Pdf)),
    Entry("Save a Glyph copy…", Action::SaveAs),
    Entry("Copy saved file path", Action::CopyPath),
    Entry("Show saved file in folder", Action::RevealFile),
];
const EDIT: &[Entry] = &[
    Entry("Undo", Action::Undo),
    Entry("Redo", Action::Redo),
    Entry("Cut", Action::Cut),
    Entry("Copy", Action::Copy),
    Entry("Paste", Action::Paste),
    Entry("Select all", Action::SelectAll),
    Entry("Find and replace…", Action::Show(Menu::Find)),
];
const VIEW: &[Entry] = &[
    Entry("Zoom", Action::Show(Menu::Zoom)),
    Entry("Show / hide ruler", Action::Ruler),
    Entry("Show / hide document tabs", Action::Outline),
    Entry("Show / hide formatting toolbar", Action::Toolbar),
];
const INSERT: &[Entry] = &[
    Entry("Link…", Action::Show(Menu::Link)),
    Entry("Comment…", Action::Show(Menu::Comment)),
    Entry("Image…", Action::InsertImage),
    Entry("Tables, header & footer…", Action::Show(Menu::WordLayout)),
    Entry("Page break before paragraph", Action::PageBreak),
];
const FORMAT: &[Entry] = &[
    Entry("Paragraph style", Action::Show(Menu::Paragraph)),
    Entry("Font family", Action::Show(Menu::Font)),
    Entry("Font size", Action::Show(Menu::Size)),
    Entry("Bold", Action::Mark(Mark::Bold)),
    Entry("Italic", Action::Mark(Mark::Italic)),
    Entry("Underline", Action::Mark(Mark::Underline)),
    Entry("Strikethrough", Action::Mark(Mark::Strike)),
    Entry("Text color", Action::Show(Menu::Color)),
    Entry("Highlight", Action::Show(Menu::Highlight)),
    Entry("Alignment", Action::Show(Menu::Alignment)),
    Entry("Line spacing", Action::Show(Menu::Spacing)),
    Entry("Lists", Action::Show(Menu::Lists)),
    Entry("Decrease indent", Action::Indent(-18)),
    Entry("Increase indent", Action::Indent(18)),
    Entry("Clear formatting", Action::Clear),
    Entry("Paint formatting", Action::Paint),
    Entry("Image options", Action::Show(Menu::Image)),
];
const TOOLS: &[Entry] = &[
    Entry("Search commands…", Action::Show(Menu::Search)),
    Entry("Check spelling…", Action::Show(Menu::Spelling)),
    Entry("Word count", Action::WordCount),
];
const EXTENSIONS: &[Entry] = &[
    Entry("Text snippets…", Action::Show(Menu::Snippets)),
    Entry("Import snippet pack (.json)…", Action::ImportSnippets),
];
const ZOOM: &[Entry] = &[
    Entry("60%", Action::Zoom(60)),
    Entry("80%", Action::Zoom(80)),
    Entry("100%", Action::Zoom(100)),
    Entry("125%", Action::Zoom(125)),
    Entry("150%", Action::Zoom(150)),
    Entry("200%", Action::Zoom(200)),
];
const PARAGRAPH: &[Entry] = &[
    Entry("Body", Action::Kind(Kind::Body)),
    Entry("Title", Action::Kind(Kind::Title)),
    Entry("Heading 1", Action::Kind(Kind::Heading1)),
    Entry("Heading 2", Action::Kind(Kind::Heading2)),
    Entry("Heading 3", Action::Kind(Kind::Heading3)),
];
const FONT: &[Entry] = &[
    Entry("Default", Action::Font(None)),
    Entry("Arial", Action::Font(Some("Arial"))),
    Entry("Calibri", Action::Font(Some("Calibri"))),
    Entry("Georgia", Action::Font(Some("Georgia"))),
    Entry("Times New Roman", Action::Font(Some("Times New Roman"))),
    Entry("Courier New", Action::Font(Some("Courier New"))),
    Entry("Segoe UI", Action::Font(Some("Segoe UI"))),
    Entry("Verdana", Action::Font(Some("Verdana"))),
];
const SIZE: &[Entry] = &[
    Entry("8 pt", Action::Size(16)),
    Entry("10 pt", Action::Size(20)),
    Entry("11 pt", Action::Size(22)),
    Entry("12 pt", Action::Size(24)),
    Entry("14 pt", Action::Size(28)),
    Entry("16 pt", Action::Size(32)),
    Entry("18 pt", Action::Size(36)),
    Entry("24 pt", Action::Size(48)),
    Entry("32 pt", Action::Size(64)),
    Entry("48 pt", Action::Size(96)),
    Entry("72 pt", Action::Size(144)),
];
const ALIGNMENT: &[Entry] = &[
    Entry("Align left", Action::Align(Alignment::Left)),
    Entry("Align center", Action::Align(Alignment::Center)),
    Entry("Align right", Action::Align(Alignment::Right)),
    Entry("Justify", Action::Align(Alignment::Justify)),
];
const SPACING: &[Entry] = &[
    Entry("Single", Action::Space(100)),
    Entry("1.15", Action::Space(115)),
    Entry("1.5", Action::Space(150)),
    Entry("Double", Action::Space(200)),
];
const LISTS: &[Entry] = &[
    Entry("Bulleted list", Action::List(List::Bullet)),
    Entry("Numbered list", Action::List(List::Numbered)),
    Entry("Checklist", Action::List(List::Checklist)),
    Entry("Toggle checkbox", Action::List(List::Checked)),
    Entry("Remove list", Action::List(List::None)),
];
const IMAGE: &[Entry] = &[
    Entry("Image description…", Action::Show(Menu::AltText)),
    Entry("Small image", Action::ResizeImage(160)),
    Entry("Medium image", Action::ResizeImage(280)),
    Entry("Wide image", Action::ResizeImage(420)),
    Entry("Original image size", Action::ResizeImage(0)),
    Entry("Remove image", Action::RemoveImage),
];

const COLORS: &[(&str, u32)] = &[
    ("Black", 0x181522),
    ("Gray", 0x686175),
    ("White", 0xffffff),
    ("Red", 0xc34155),
    ("Orange", 0xe37e39),
    ("Yellow", 0xf6da65),
    ("Green", 0x288955),
    ("Teal", 0x1cbdb0),
    ("Blue", 0x3c67dc),
    ("Purple", 0x7946d6),
    ("Pink", 0xd6569c),
    ("Lavender", 0xdcd0fb),
];

struct FindCache {
    query: String,
    scope: Option<usize>,
    revision: glyph_document::BookRevision,
    hits: Rc<Vec<glyph_document::TabMatch>>,
}

pub(crate) struct Controls {
    current_tab_only: bool,
    find_cache: RefCell<Option<FindCache>>,
    popup: Option<(Menu, Point<Pixels>)>,
    pub(crate) field: Entity<Search>,
    replacement: Entity<Search>,
    paint: Option<(Style, Kind, ParagraphFormat)>,
    pub(crate) spelling: Vec<crate::spell::Correction>,
}

impl Controls {
    pub(crate) fn new(cx: &mut Context<Workspace>) -> Self {
        let field = cx.new(Search::new);
        let replacement = cx.new(Search::new);
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        cx.observe(&replacement, |_, _, cx| cx.notify()).detach();
        Self {
            current_tab_only: false,
            find_cache: RefCell::default(),
            popup: None,
            field,
            replacement,
            paint: None,
            spelling: Vec::new(),
        }
    }

    pub(crate) fn close(&mut self) {
        self.popup = None;
    }

    pub(crate) fn reset(&mut self) {
        self.close();
        self.current_tab_only = false;
        self.find_cache.borrow_mut().take();
        self.paint = None;
        self.spelling.clear();
    }

    pub(crate) fn open_menu(&self) -> Option<Menu> {
        self.popup.map(|(menu, _)| menu)
    }
}

impl Workspace {
    pub(crate) fn editor_controls(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.editor.active_paragraph();
        let format = active.format();
        let style = self.editor.active_style();
        let half_points = style.size.unwrap_or(if format.size == 0 {
            active.kind().default_size()
        } else {
            format.size
        });
        let top = div()
            .h(px(34.))
            .w_full()
            .px(px(13.))
            .gap(px(2.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(rgb(theme.line))
            .text_color(rgb(theme.muted))
            .children(MENU_BAR.into_iter().map(|menu| {
                self.control(
                    menu.label(),
                    Action::Show(menu),
                    theme,
                    self.controls.open_menu() == Some(menu),
                    cx,
                )
                .h(px(25.))
                .child(menu.label())
            }))
            .child(div().flex_1())
            .child(
                self.control(
                    "Search commands",
                    Action::Show(Menu::Search),
                    theme,
                    false,
                    cx,
                )
                .h(px(26.))
                .gap(px(6.))
                .child(icon(Icon::Search, theme.muted))
                .child("Commands"),
            )
            .child(
                self.control(
                    "Comments",
                    Action::Show(Menu::Comment),
                    theme,
                    !active.comments().is_empty(),
                    cx,
                )
                .h(px(26.))
                .gap(px(6.))
                .child(icon(Icon::Comment, theme.muted))
                .child("Comments"),
            )
            .child(
                self.control(
                    "Share a copy",
                    Action::Show(Menu::Share),
                    theme,
                    self.controls.open_menu() == Some(Menu::Share),
                    cx,
                )
                .h(px(26.))
                .gap(px(6.))
                .child(icon(Icon::Upload, theme.accent))
                .child("Share"),
            )
            .child(self.tool_icon(
                if self.toolbar_visible {
                    "Hide formatting toolbar"
                } else {
                    "Show formatting toolbar"
                },
                if self.toolbar_visible {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                Action::Toolbar,
                theme,
                true,
                cx,
            ));
        let toolbar = div()
            .id("formatting-toolbar")
            .w_full()
            .px(px(12.))
            .py(px(6.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .bg(rgb(theme.panel))
            .border_b_1()
            .border_color(rgb(theme.line))
            .child(self.tool_icon(
                "Undo",
                Icon::Undo,
                Action::Undo,
                theme,
                self.editor.can_undo(),
                cx,
            ))
            .child(self.tool_icon(
                "Redo",
                Icon::Redo,
                Action::Redo,
                theme,
                self.editor.can_redo(),
                cx,
            ))
            .child(self.tool_icon("Print", Icon::Print, Action::Print, theme, true, cx))
            .child(self.tool_icon(
                "Check spelling",
                Icon::Spell,
                Action::Show(Menu::Spelling),
                theme,
                true,
                cx,
            ))
            .child(self.tool_icon(
                "Paint formatting",
                Icon::Paint,
                Action::Paint,
                theme,
                true,
                cx,
            ))
            .child(div().px(px(2.)).child(separator(theme)))
            .child(self.dropdown(Menu::Zoom, format!("{}%", self.zoom), px(62.), theme, cx))
            .child(self.dropdown(
                Menu::Paragraph,
                kind_label(active.kind()),
                px(95.),
                theme,
                cx,
            ))
            .child(
                self.dropdown(
                    Menu::Font,
                    style
                        .family
                        .as_deref()
                        .unwrap_or_else(|| page::default_family())
                        .to_owned(),
                    px(102.),
                    theme,
                    cx,
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(1.))
                    .child(
                        self.control("Decrease font size", Action::StepSize(-2), theme, false, cx)
                            .px(px(5.))
                            .child("−"),
                    )
                    .child(self.dropdown(
                        Menu::Size,
                        format!("{}", f32::from(half_points) / 2.),
                        px(44.),
                        theme,
                        cx,
                    ))
                    .child(
                        self.control("Increase font size", Action::StepSize(2), theme, false, cx)
                            .px(px(5.))
                            .child("+"),
                    ),
            )
            .child(div().px(px(2.)).child(separator(theme)))
            .child(self.mark_button("Bold", "B", Mark::Bold, theme, cx))
            .child(self.mark_button("Italic", "I", Mark::Italic, theme, cx))
            .child(self.mark_button("Underline", "U", Mark::Underline, theme, cx))
            .child(self.mark_button("Strikethrough", "S", Mark::Strike, theme, cx))
            .child(
                self.control("Text color", Action::Show(Menu::Color), theme, false, cx)
                    .flex_col()
                    .justify_center()
                    .gap(px(1.))
                    .px(px(6.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("A"))
                    .child(
                        div()
                            .w(px(14.))
                            .h(px(3.))
                            .rounded_full()
                            .bg(rgb(style.color.unwrap_or(theme.ink))),
                    ),
            )
            .child(
                self.control("Highlight", Action::Show(Menu::Highlight), theme, false, cx)
                    .flex_col()
                    .justify_center()
                    .gap(px(1.))
                    .px(px(6.))
                    .child(icon(Icon::Highlight, theme.ink))
                    .child(
                        div()
                            .w(px(14.))
                            .h(px(3.))
                            .rounded_full()
                            .bg(rgb(style.highlight.unwrap_or(0xf6da65))),
                    ),
            )
            .child(self.tool_icon(
                "Insert link",
                Icon::Link,
                Action::Show(Menu::Link),
                theme,
                true,
                cx,
            ))
            .child(self.tool_icon(
                "Insert image",
                Icon::Image,
                Action::InsertImage,
                theme,
                true,
                cx,
            ))
            .child(div().px(px(2.)).child(separator(theme)))
            .child(self.tool_icon(
                "Alignment",
                align_icon(format.alignment),
                Action::Show(Menu::Alignment),
                theme,
                true,
                cx,
            ))
            .child(self.tool_icon(
                "Line spacing",
                Icon::Spacing,
                Action::Show(Menu::Spacing),
                theme,
                true,
                cx,
            ))
            .child(self.tool_icon(
                "Lists",
                Icon::List,
                Action::Show(Menu::Lists),
                theme,
                true,
                cx,
            ))
            .child(self.tool_icon(
                "Decrease indent",
                Icon::IndentOut,
                Action::Indent(-18),
                theme,
                true,
                cx,
            ))
            .child(self.tool_icon(
                "Increase indent",
                Icon::IndentIn,
                Action::Indent(18),
                theme,
                true,
                cx,
            ))
            .child(self.tool_icon(
                "Clear formatting",
                Icon::Clear,
                Action::Clear,
                theme,
                true,
                cx,
            ))
            .when(active.picture().is_some(), |bar| {
                bar.child(
                    self.control("Image options", Action::Show(Menu::Image), theme, false, cx)
                        .child("Image options"),
                )
            });
        div()
            .flex_shrink_0()
            .child(top)
            .when(self.toolbar_visible, |bar| bar.child(toolbar))
    }

    fn control(
        &self,
        label: &'static str,
        action: Action,
        theme: Theme,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        command(label, theme, selected, !self.busy)
            .flex_shrink_0()
            .tooltip(move |_, cx| {
                cx.new(|_| Tip {
                    text: label.into(),
                    theme,
                })
                .into()
            })
            .on_click(
                cx.listener(move |view, event: &gpui::ClickEvent, window, cx| {
                    view.run_control(action, event.position(), window, cx);
                }),
            )
    }

    fn tool_icon(
        &self,
        label: &'static str,
        glyph: Icon,
        action: Action,
        theme: Theme,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = matches!(action, Action::Paint) && self.controls.paint.is_some();
        self.control(label, action, theme, selected, cx)
            .w(px(27.))
            .px_0()
            .justify_center()
            .when(!enabled, |button| button.opacity(0.44))
            .child(icon(glyph, if selected { theme.accent } else { theme.ink }))
    }

    fn dropdown(
        &self,
        menu: Menu,
        label: impl Into<gpui::SharedString>,
        width: Pixels,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.control(
            menu.label(),
            Action::Show(menu),
            theme,
            self.controls.open_menu() == Some(menu),
            cx,
        )
        .w(width)
        .px(px(7.))
        .justify_between()
        .border_1()
        .border_color(rgb(theme.line))
        .child(div().flex_1().min_w_0().truncate().child(label.into()))
        .child(
            div()
                .text_size(px(10.))
                .text_color(rgb(theme.muted))
                .child("⌄"),
        )
    }

    fn mark_button(
        &self,
        label: &'static str,
        text: &'static str,
        mark: Mark,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.control(
            label,
            Action::Mark(mark),
            theme,
            self.editor.active_mark(mark),
            cx,
        )
        .w(px(25.))
        .px_0()
        .justify_center()
        .when(matches!(mark, Mark::Bold), |button| {
            button.font_weight(FontWeight::BOLD)
        })
        .when(matches!(mark, Mark::Italic), |button| button.italic())
        .when(matches!(mark, Mark::Underline), |button| button.underline())
        .when(matches!(mark, Mark::Strike), |button| button.line_through())
        .child(text)
    }

    pub(crate) fn ruler(
        &self,
        theme: Theme,
        available: Pixels,
        paper_width: Pixels,
        gutter: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let text_width = paper_width - gutter * 2.;
        let scale = f32::from(self.zoom) / 100.;
        let tick = px(96. / 2.54 * scale);
        let indent =
            px(f32::from(self.editor.active_paragraph().format().indent) * 4. / 3. * scale);
        let visible = text_width.min(available - px(2.));
        let left = ((available - visible) / 2.).max(px(1.));
        div()
            .id("indent-ruler")
            .h(px(25.))
            .flex_shrink_0()
            .relative()
            .overflow_hidden()
            .bg(rgb(theme.chrome))
            .border_b_1()
            .border_color(rgb(theme.line))
            .child(
                div()
                    .id("indent-ruler-scale")
                    .absolute()
                    .left(left)
                    .top_0()
                    .h_full()
                    .w(visible)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, event: &gpui::MouseDownEvent, window, cx| {
                            if view.busy {
                                return;
                            }
                            let x = event.position.x
                                - (window.viewport_size().width - available)
                                - left;
                            let points = ((x / px(scale * 4. / 3.)).max(0.) as u16).min(300);
                            view.editor
                                .format_paragraphs(|format| format.indent = points);
                            view.focus.focus(window);
                            view.refresh_editor(cx);
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let steps =
                                    ((bounds.size.width / tick) * 4.).floor().max(0.) as usize;
                                for i in 0..=steps {
                                    let x = bounds.left() + tick * (i as f32 / 4.);
                                    let height = if i % 4 == 0 {
                                        px(11.)
                                    } else if i % 2 == 0 {
                                        px(8.)
                                    } else {
                                        px(5.)
                                    };
                                    window.paint_quad(fill(
                                        gpui::Bounds::new(
                                            point(x, bounds.bottom() - height),
                                            size(px(1.), height),
                                        ),
                                        rgb(theme.muted),
                                    ));
                                }
                                let x = bounds.left() + indent.min(bounds.size.width) - px(2.);
                                window.paint_quad(fill(
                                    gpui::Bounds::new(
                                        point(x, bounds.top() + px(7.)),
                                        size(px(4.), px(17.)),
                                    ),
                                    rgb(theme.accent),
                                ));
                            },
                        )
                        .size_full(),
                    )
                    .children((1..=(visible / tick).floor().max(0.) as usize).map(|mark| {
                        div()
                            .absolute()
                            .left(tick * mark - px(3.))
                            .top(px(1.))
                            .text_size(px(9.))
                            .text_color(rgb(theme.muted))
                            .child(mark.to_string())
                    })),
            )
    }

    pub(crate) fn control_overlay(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (menu, anchor) = self.controls.popup?;
        let screen = window.viewport_size();
        let width = px(if menu == Menu::Find {
            326.
        } else if menu.is_panel() {
            392.
        } else {
            246.
        })
        .min(screen.width - px(16.));
        let (left, top) = if menu == Menu::Find {
            (screen.width - width - px(10.), px(137.))
        } else if menu.is_panel() {
            ((screen.width - width) / 2., px(110.))
        } else {
            (
                anchor.x.min(screen.width - width - px(9.)).max(px(8.)),
                (anchor.y + px(19.)).max(px(77.)),
            )
        };
        let body = if menu.is_panel() {
            self.control_panel(menu, theme, window, cx)
                .into_any_element()
        } else if matches!(menu, Menu::Color | Menu::Highlight) {
            self.color_panel(menu, theme, cx).into_any_element()
        } else {
            let mut items = self.menu_entries(entries(menu).iter().copied(), theme, cx);
            if menu == Menu::Image && self.editor.active_paragraph().picture().is_none() {
                items = div()
                    .px(px(11.))
                    .py(px(7.))
                    .text_color(rgb(theme.muted))
                    .child("Select the paragraph with an image.");
            }
            items.into_any_element()
        };
        Some(
            div()
                .id("controls-overlay")
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("dismiss-controls")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .when(menu.is_panel() && menu != Menu::Find, |modal| {
                            modal.bg(gpui::rgba(0x00000069))
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _, window, cx| view.close_controls(window, cx)),
                        ),
                )
                .child(
                    div()
                        .id("control-popup")
                        .absolute()
                        .left(left)
                        .top(top)
                        .w(width)
                        .max_h((screen.height - top - px(12.)).max(px(100.)))
                        .overflow_y_scroll()
                        .occlude()
                        .bg(rgb(theme.chrome))
                        .rounded(px(11.))
                        .border_1()
                        .border_color(rgb(theme.line))
                        .shadow_lg()
                        .p(px(7.))
                        .child(body),
                )
                .into_any_element(),
        )
    }

    fn menu_entries(
        &self,
        items: impl IntoIterator<Item = Entry>,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut pane = div().flex().flex_col().gap(px(2.));
        for Entry(label, action) in items {
            pane = pane.child(
                self.control(label, action, theme, self.action_selected(action), cx)
                    .w_full()
                    .h(px(30.))
                    .justify_between()
                    .child(label)
                    .when(self.action_selected(action), |row| {
                        row.child(icon(Icon::Check, theme.accent))
                    }),
            );
        }
        pane
    }

    fn action_selected(&self, action: Action) -> bool {
        let block = self.editor.active_paragraph();
        let format = block.format();
        match action {
            Action::Zoom(zoom) => self.zoom == zoom,
            Action::Kind(kind) => block.kind() == kind,
            Action::Font(family) => self.editor.active_style().family.as_deref() == family,
            Action::Size(size) => {
                self.editor
                    .active_style()
                    .size
                    .unwrap_or(if format.size == 0 {
                        block.kind().default_size()
                    } else {
                        format.size
                    })
                    == size
            }
            Action::Align(alignment) => format.alignment == alignment,
            Action::Space(spacing) => format.spacing == spacing,
            Action::List(list) => format.list == list,
            Action::Ruler => self.ruler_visible,
            Action::Outline => self.outline_visible,
            Action::Toolbar => self.toolbar_visible,
            Action::Mark(mark) => mark.is_set(&self.editor.active_style()),
            Action::Paint => self.controls.paint.is_some(),
            _ => false,
        }
    }

    fn color_panel(&self, menu: Menu, theme: Theme, cx: &mut Context<Self>) -> Div {
        let style = self.editor.active_style();
        let active = if menu == Menu::Highlight {
            style.highlight
        } else {
            style.color
        };
        let mut colors = div().flex().flex_wrap().gap(px(7.)).p(px(7.));
        for &(label, color) in COLORS {
            colors = colors.child(
                command(label, theme, active == Some(color), true)
                    .size(px(29.))
                    .p(px(3.))
                    .justify_center()
                    .border_1()
                    .border_color(rgb(if active == Some(color) {
                        theme.accent
                    } else {
                        theme.line
                    }))
                    .child(div().size(px(19.)).rounded(px(4.)).bg(rgb(color)))
                    .tooltip(move |_, cx| {
                        cx.new(|_| Tip {
                            text: label.into(),
                            theme,
                        })
                        .into()
                    })
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.set_color(menu, Some(color), window, cx)
                    })),
            );
        }
        div()
            .child(
                div()
                    .px(px(8.))
                    .pt(px(4.))
                    .text_color(rgb(theme.muted))
                    .child(menu.label()),
            )
            .child(colors)
            .child(
                command("automatic-color", theme, active.is_none(), true)
                    .w_full()
                    .child(if menu == Menu::Highlight {
                        "Remove highlight"
                    } else {
                        "Automatic color"
                    })
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.set_color(menu, None, window, cx)
                    })),
            )
    }

    fn control_panel(
        &self,
        menu: Menu,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let field = |id, placeholder| {
            text_field(
                self.controls.field.clone(),
                id,
                placeholder,
                theme,
                window,
                cx,
            )
        };
        let mut panel = div().p(px(7.)).flex().flex_col().gap(px(8.)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(menu.label()),
                )
                .child(
                    command("dismiss-panel", theme, false, true)
                        .child("×")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.close_controls(window, cx)),
                        ),
                ),
        );
        match menu {
            Menu::WordLayout => panel = panel.child(self.layout_controls(theme, window, cx)),
            Menu::Search => {
                let matches: Vec<_> = matching_commands(self.controls.field.read(cx).text())
                    .take(11)
                    .collect();
                panel = panel.child(field("command-query", "Search commands…"));
                panel = if matches.is_empty() {
                    panel.child(
                        div()
                            .text_color(rgb(theme.muted))
                            .child("No matching commands"),
                    )
                } else {
                    panel.child(self.menu_entries(matches, theme, cx))
                };
            }
            Menu::RenameTab => {
                panel = panel
                    .child(field("tab-name", "Название вкладки"))
                    .child(self.confirm_field("Сохранить название", menu, theme, cx));
            }
            Menu::Find => {
                let query = self.controls.field.read(cx).text();
                let hits = self.document_matches(query);
                panel = panel.child(field("find-query", "Найти текст")).child(
                    div().flex().gap(px(4.)).children(
                        [(false, "Все вкладки"), (true, "Текущая вкладка")]
                            .into_iter()
                            .map(|(current, label)| {
                                command(
                                    label,
                                    theme,
                                    self.controls.current_tab_only == current,
                                    true,
                                )
                                .child(label)
                                .on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        v.controls.current_tab_only = current;
                                        cx.notify();
                                    },
                                ))
                            }),
                    ),
                );
                if !query.is_empty() {
                    let current = hits.iter().position(|h| {
                        h.tab == self.editor.active_index()
                            && h.selection == self.editor.selection()
                    });
                    let message = if hits.is_empty() {
                        "Совпадений нет".into()
                    } else if let Some(i) = current {
                        format!(
                            "{} из {} · {}",
                            i + 1,
                            hits.len(),
                            self.editor.tab_name(hits[i].tab)
                        )
                    } else {
                        format!("Совпадений: {}", hits.len())
                    };
                    panel = panel.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(theme.muted))
                            .child(message),
                    );
                }
                panel = panel.child(
                    div()
                        .flex()
                        .gap(px(5.))
                        .child(
                            command("find-prev", theme, false, !hits.is_empty())
                                .child("↑ Назад")
                                .on_click(cx.listener(|v, _, w, cx| v.step_match(true, w, cx))),
                        )
                        .child(
                            command("find-next", theme, true, !hits.is_empty())
                                .child("↓ Далее")
                                .on_click(cx.listener(|v, _, w, cx| v.step_match(false, w, cx))),
                        ),
                );
                for (i, &hit) in hits.iter().take(5).enumerate() {
                    let doc = self.editor.editor_at(hit.tab).document();
                    let block = &doc.blocks()[hit.paragraph];
                    let label = format!(
                        "{}  ·  {}",
                        self.editor.tab_name(hit.tab),
                        block.text()[hit.selection.anchor.byte..]
                            .chars()
                            .take(48)
                            .collect::<String>()
                    );
                    panel = panel.child(
                        command(("find-hit", i), theme, false, true)
                            .w_full()
                            .justify_start()
                            .child(div().min_w_0().truncate().child(label))
                            .on_click(cx.listener(move |v, _, w, cx| v.show_match(hit, w, cx))),
                    );
                }
                panel = panel
                    .child(text_field(
                        self.controls.replacement.clone(),
                        "replace-query",
                        "Заменить на",
                        theme,
                        window,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(5.))
                            .child(
                                command("replace-one", theme, false, !hits.is_empty())
                                    .child("Заменить")
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.replace_found(false, w, cx)),
                                    ),
                            )
                            .child(
                                command("replace-all", theme, false, !hits.is_empty())
                                    .child("Заменить все")
                                    .on_click(
                                        cx.listener(|v, _, w, cx| v.replace_found(true, w, cx)),
                                    ),
                            ),
                    );
            }
            Menu::Link => {
                panel = panel
                    .child(field("link-address", "https://example.com"))
                    .child(self.confirm_field("Apply link", menu, theme, cx))
                    .when(self.editor.active_style().link.is_some(), |panel| {
                        panel.child(self.menu_entries(
                            [
                                Entry("Open link", Action::FollowLink),
                                Entry("Remove link", Action::RemoveLink),
                            ],
                            theme,
                            cx,
                        ))
                    });
            }
            Menu::Comment => {
                let block = self.editor.active_paragraph();
                panel = panel
                    .child(div().text_size(px(12.)).text_color(rgb(theme.muted)).child(
                        if block.comments().is_empty() {
                            "Add a local note to this paragraph."
                        } else {
                            "Notes on this paragraph"
                        },
                    ))
                    .children(block.comments().iter().enumerate().map(|(index, note)| {
                        div()
                            .flex()
                            .gap(px(5.))
                            .items_center()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .bg(rgb(theme.panel))
                            .child(div().flex_1().min_w_0().child(note.clone()))
                            .child(
                                command(("remove-comment", index), theme, false, true)
                                    .child("Remove")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.editor.remove_comment(index);
                                        cx.notify();
                                    })),
                            )
                    }))
                    .child(field("comment-body", "Write a comment"))
                    .child(self.confirm_field("Add comment", menu, theme, cx));
            }
            Menu::Snippets => {
                panel = panel.children(self.library.data.snippets.iter().enumerate().map(
                    |(idx, item)| {
                        let text = item.text.clone();
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                command(("insert-snippet", idx), theme, false, true)
                                    .child(item.name.clone())
                                    .on_click(cx.listener(move |view, _, window, cx| {
                                        view.editor.replace(&text);
                                        view.close_controls(window, cx);
                                        view.refresh_editor(cx);
                                    })),
                            )
                            .child(
                                command(("remove-snippet", idx), theme, false, true)
                                    .child("Remove")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.library.data.snippets.remove(idx);
                                        view.library.persist();
                                        cx.notify();
                                    })),
                            )
                    },
                ));
                if self.editor.selection().is_empty() {
                    panel = panel.child(
                        div()
                            .text_color(rgb(theme.muted))
                            .child("Select text in your document to save a new snippet."),
                    );
                } else {
                    panel = panel
                        .child(field("snippet-name", "Name for selected text"))
                        .child(self.confirm_field("Save selection", menu, theme, cx));
                }
            }
            Menu::AltText => {
                panel = panel
                    .child(field("picture-description", "Describe this image"))
                    .child(self.confirm_field("Save description", menu, theme, cx));
            }
            Menu::Spelling => {
                panel = panel.child(self.menu_entries(
                    [
                        Entry("Check English", Action::CheckSpelling("en-US")),
                        Entry("Check Russian", Action::CheckSpelling("ru-RU")),
                    ],
                    theme,
                    cx,
                ));
                if let Some((message, error)) = &self.status {
                    panel = panel.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(if *error { theme.alert } else { theme.muted }))
                            .child(message.clone()),
                    );
                }
                panel = panel.children(self.controls.spelling.iter().take(20).enumerate().map(
                    |(index, result)| {
                        let entry = div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .px(px(6.))
                            .bg(rgb(theme.panel))
                            .rounded(px(6.))
                            .child(
                                command(("go-to-spelling", index), theme, false, true)
                                    .child(result.original.clone())
                                    .on_click(cx.listener(move |view, _, window, cx| {
                                        view.apply_spelling(index, false, window, cx)
                                    })),
                            );
                        if let Some(suggestion) = &result.replacement {
                            entry.child(
                                command(("replace-spelling", index), theme, false, true)
                                    .child(format!("→ {suggestion}"))
                                    .on_click(cx.listener(move |view, _, window, cx| {
                                        view.apply_spelling(index, true, window, cx)
                                    })),
                            )
                        } else {
                            entry
                        }
                    },
                ));
            }
            Menu::Help => {
                panel = panel
                    .child(
                        div()
                            .text_color(rgb(theme.muted))
                            .child("Keyboard shortcuts"),
                    )
                    .children(
                        [
                            ("Open a file", "Ctrl+O"),
                            ("Save a Glyph document", "Ctrl+S"),
                            ("Search commands", "Ctrl+Shift+P"),
                            ("Print", "Ctrl+P"),
                            ("Find and replace", "Ctrl+F"),
                            ("Insert link", "Ctrl+K"),
                            ("Undo / redo", "Ctrl+Z / Ctrl+Y"),
                            ("Bold / italic / underline", "Ctrl+B / I / U"),
                        ]
                        .into_iter()
                        .map(|(label, shortcut)| {
                            div()
                                .flex()
                                .justify_between()
                                .child(label)
                                .child(div().text_color(rgb(theme.accent)).child(shortcut))
                        }),
                    );
            }
            _ => {}
        }
        panel
    }

    fn confirm_field(
        &self,
        label: &'static str,
        menu: Menu,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        command(label, theme, true, true)
            .justify_center()
            .on_click(cx.listener(move |view, _, window, cx| view.submit_field(menu, window, cx)))
    }

    pub(crate) fn close_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.controls.close();
        self.focus.focus(window);
        cx.notify();
    }

    pub(crate) fn show_controls(
        &mut self,
        menu: Menu,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_composition();
        self.theme_open = false;
        let text = match menu {
            Menu::Find => self.editor.selected_text(),
            Menu::RenameTab => self.editor.tab_name(self.editor.active_index()).to_owned(),
            Menu::Link => self
                .editor
                .active_style()
                .link
                .as_deref()
                .unwrap_or_default()
                .to_owned(),
            Menu::AltText => self
                .editor
                .active_paragraph()
                .picture()
                .map_or_else(String::new, |picture| picture.alt.clone()),
            _ => String::new(),
        };
        self.controls.field.update(cx, |field, cx| {
            field.set_text(&text, cx);
            if matches!(menu, Menu::RenameTab | Menu::Find) {
                field.select_all();
            }
        });
        self.controls
            .replacement
            .update(cx, |field, cx| field.set_text("", cx));
        self.controls.popup = Some((menu, anchor));
        if menu == Menu::WordLayout {
            self.load_layout_panel(window, cx);
        }
        if matches!(
            menu,
            Menu::Search
                | Menu::Find
                | Menu::RenameTab
                | Menu::Link
                | Menu::Comment
                | Menu::AltText
        ) || (menu == Menu::Snippets && !self.editor.selection().is_empty())
        {
            self.controls.field.read(cx).focus.focus(window);
        } else {
            self.focus.focus(window);
        }
        cx.notify();
    }

    fn set_color(
        &mut self,
        menu: Menu,
        color: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_composition();
        self.editor.format_text(|style| {
            if menu == Menu::Highlight {
                style.highlight = color;
            } else {
                style.color = color;
            }
        });
        self.close_controls(window, cx);
        self.refresh_editor(cx);
    }

    pub(crate) fn run_control(
        &mut self,
        action: Action,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || matches!(self.screen, crate::Screen::Library(_)) {
            return;
        }
        if let Action::Show(menu) = action {
            if self.controls.open_menu() == Some(menu) {
                self.close_controls(window, cx);
            } else {
                self.show_controls(menu, anchor, window, cx);
            }
            return;
        }
        self.close_controls(window, cx);
        self.finish_composition();
        match action {
            Action::New => self.new_file(window, cx),
            Action::Open => self.open_file(window, cx),
            Action::Save => self.save(false, window, cx),
            Action::SaveAs => self.save(true, window, cx),
            Action::Export(kind) => self.export_file(kind, window, cx),
            Action::Print => self.print(window, cx),
            Action::CopyPath | Action::RevealFile | Action::Star => {
                self.local_file_action(action, cx)
            }
            Action::Undo => self.history(false, window, cx),
            Action::Redo => self.history(true, window, cx),
            Action::Copy => {
                self.copy(cx);
            }
            Action::Cut => {
                if self.copy(cx) {
                    self.editor.replace("");
                    self.refresh_editor(cx);
                }
            }
            Action::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.editor.replace(&text);
                    self.refresh_editor(cx);
                }
            }
            Action::SelectAll => {
                let document = self.editor.document();
                self.editor.select(Selection {
                    anchor: document.start(),
                    head: document.end(),
                });
                self.refresh_editor(cx);
            }
            Action::Zoom(value) => {
                self.zoom = value;
                self.refresh_editor(cx);
            }
            Action::Ruler => self.ruler_visible = !self.ruler_visible,
            Action::Outline => self.outline_visible = !self.outline_visible,
            Action::Toolbar => self.toolbar_visible = !self.toolbar_visible,
            Action::Kind(kind) => self.set_kind(kind, window, cx),
            Action::Mark(mark) => self.toggle_mark(mark, window, cx),
            Action::Font(family) => {
                self.editor
                    .format_text(|style| style.family = family.map(Arc::from));
                self.refresh_editor(cx);
            }
            Action::Size(size) => {
                self.editor.format_text(|style| style.size = Some(size));
                self.refresh_editor(cx);
            }
            Action::StepSize(step) => {
                let block = self.editor.active_paragraph();
                let size = self
                    .editor
                    .active_style()
                    .size
                    .unwrap_or(if block.format().size == 0 {
                        block.kind().default_size()
                    } else {
                        block.format().size
                    });
                let size = (size as i16 + step).clamp(12, 192) as u16;
                self.editor.format_text(|style| style.size = Some(size));
                self.refresh_editor(cx);
            }
            Action::Align(alignment) => {
                self.update_format(|format| format.alignment = alignment, cx)
            }
            Action::List(list) => self.update_format(
                |format| {
                    format.list = match (list, format.list) {
                        (List::Checked, List::Checked) => List::Checklist,
                        (List::Checklist, List::Checked) | (List::Checklist, List::Checklist) => {
                            List::None
                        }
                        _ if list == format.list => List::None,
                        _ => list,
                    }
                },
                cx,
            ),
            Action::Space(spacing) => self.update_format(
                |format| {
                    format.line_height = None;
                    format.spacing = spacing;
                },
                cx,
            ),
            Action::Indent(amount) => self.update_format(
                |format| {
                    format.indent = (format.indent as i16 + amount).clamp(0, 300) as u16;
                },
                cx,
            ),
            Action::PageBreak => {
                self.update_format(|format| format.page_break = !format.page_break, cx)
            }
            Action::Clear => {
                self.editor.clear_formatting();
                self.refresh_editor(cx);
            }
            Action::Paint => {
                if self.controls.paint.is_some() {
                    if self.editor.selection().is_empty() {
                        self.controls.paint = None;
                    } else {
                        self.apply_paint(cx);
                    }
                } else {
                    let block = self.editor.active_paragraph();
                    self.controls.paint =
                        Some((self.editor.active_style(), block.kind(), block.format()));
                    self.status =
                        Some(("Select the text to receive this formatting".into(), false));
                }
            }
            Action::InsertImage => self.choose_image(window, cx),
            Action::ImportSnippets => self.choose_snippet_pack(window, cx),
            Action::ResizeImage(width) => {
                self.edit_picture(|picture| picture.display_width = (width > 0).then_some(width));
                self.refresh_editor(cx);
            }
            Action::RemoveImage => {
                self.editor.set_picture(None);
                self.refresh_editor(cx);
            }
            Action::RemoveLink => {
                self.select_current_link();
                self.editor.format_text(|style| style.link = None);
                self.refresh_editor(cx);
            }
            Action::FollowLink => {
                if let Some(url) = self
                    .editor
                    .active_style()
                    .link
                    .filter(|url| glyph_formats::web_link(url))
                {
                    cx.open_url(&url);
                }
            }
            Action::WordCount => {
                use unicode_segmentation::UnicodeSegmentation;
                let text = if self.editor.selection().is_empty() {
                    self.editor.snapshot().plain_text()
                } else {
                    self.editor.selected_text()
                };
                self.status = Some((
                    format!(
                        "{} words · {} characters",
                        text.unicode_words().count(),
                        text.graphemes(true).count()
                    ),
                    false,
                ));
            }
            Action::CheckSpelling(language) => self.check_spelling(language, window, cx),
            Action::Show(_) => {}
        }
        cx.notify();
    }

    fn update_format(&mut self, update: impl Fn(&mut ParagraphFormat), cx: &mut Context<Self>) {
        self.editor.format_paragraphs(update);
        self.refresh_editor(cx);
    }

    fn local_file_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(path) = self.path.as_ref().or(self.source_path.as_ref()) else {
            self.status = Some(("Save the document to use this command".into(), true));
            return;
        };
        match action {
            Action::CopyPath => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                    path.to_string_lossy().into_owned(),
                ));
                self.status = Some(("File path copied".into(), false));
            }
            Action::RevealFile => cx.reveal_path(path),
            Action::Star => {
                self.library.star(path);
                let status = if self.library.is_starred(path) {
                    "Added to Favorites"
                } else {
                    "Removed from Favorites"
                };
                self.status = Some((status.into(), false));
            }
            _ => {}
        }
    }

    pub(crate) fn apply_paint(&mut self, cx: &mut Context<Self>) {
        if !self.editor.selection().is_empty()
            && let Some((style, kind, format)) = self.controls.paint.take()
        {
            self.editor.begin_group();
            self.editor.format_text(|target| *target = style.clone());
            self.editor.set_kind(kind);
            self.editor.format_paragraphs(|target| {
                let list = target.list;
                let page_break = target.page_break;
                *target = ParagraphFormat {
                    list,
                    page_break,
                    ..format
                };
            });
            self.editor.end_group();
            self.refresh_editor(cx);
        }
    }

    fn edit_picture(&mut self, edit: impl FnOnce(&mut glyph_document::Picture)) {
        if let Some(mut picture) = self.editor.active_paragraph().picture().cloned() {
            edit(&mut picture);
            self.editor.set_picture(Some(picture));
        }
    }

    pub(crate) fn submit_field(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        if menu == Menu::WordLayout {
            self.submit_layout(window, cx);
            return;
        }
        let value = self.controls.field.read(cx).text().trim().to_owned();
        match menu {
            Menu::Snippets => {
                let item = crate::library::Snippet {
                    name: value,
                    text: self.editor.selected_text(),
                };
                self.close_controls(window, cx);
                match self.library.data.add_snippets(vec![item]) {
                    Ok(()) => {
                        self.library.persist();
                        self.status = Some(("Snippet saved".into(), false));
                    }
                    Err(error) => self.file_error("Save snippet", error),
                }
                cx.notify();
                return;
            }
            Menu::Search => {
                if let Some(Entry(_, action)) = matching_commands(&value).next() {
                    let anchor = self
                        .controls
                        .popup
                        .map_or(point(px(14.), px(78.)), |(_, point)| point);
                    self.run_control(action, anchor, window, cx);
                }
                return;
            }
            Menu::Find => {
                self.step_match(false, window, cx);
                return;
            }
            Menu::RenameTab => {
                if !self.editor.rename_active(&value) {
                    self.status =
                        Some(("Введите название длиной от 1 до 120 символов".into(), true));
                    cx.notify();
                    return;
                }
                self.tab_filter
                    .update(cx, |field, cx| field.set_text("", cx));
            }
            Menu::Comment if !value.is_empty() => self.editor.add_comment(value),
            Menu::AltText => self.edit_picture(|picture| picture.alt = value),
            Menu::Link if glyph_formats::web_link(&value) => {
                self.editor.begin_group();
                if self.editor.selection().is_empty() {
                    self.select_current_link();
                    if self.editor.selection().is_empty() {
                        let range = self.editor.replace(&value);
                        self.editor.select(Selection {
                            anchor: range.start,
                            head: range.end,
                        });
                    }
                }
                self.editor
                    .format_text(|style| style.link = Some(Arc::from(value.as_str())));
                self.editor.end_group();
            }
            Menu::Link => {
                self.file_error(
                    "Insert link",
                    "enter an https://, http://, or mailto: address",
                );
                self.close_controls(window, cx);
                return;
            }
            _ => return,
        }
        self.close_controls(window, cx);
        self.refresh_editor(cx);
    }

    fn select_current_link(&mut self) {
        if !self.editor.selection().is_empty() {
            return;
        }
        let block = self.editor.active_paragraph();
        let caret = self.editor.selection().head.byte;
        let mut start = 0;
        let selection = block.runs().find_map(|(text, style)| {
            let end = start + text.len();
            let selection =
                ((start..=end).contains(&caret) && style.link.is_some()).then(|| Selection {
                    anchor: block.position(start),
                    head: block.position(end),
                });
            start = end;
            selection
        });
        if let Some(selection) = selection {
            self.editor.select(selection);
        }
    }

    fn document_matches(&self, query: &str) -> Rc<Vec<glyph_document::TabMatch>> {
        let scope = self
            .controls
            .current_tab_only
            .then(|| self.editor.active_index());
        let mut cache = self.controls.find_cache.borrow_mut();
        if let Some(prev) = cache.as_ref()
            && prev.query == query
            && prev.scope == scope
            && self.editor.is_at(&prev.revision)
        {
            return prev.hits.clone();
        }
        let hits = Rc::new(self.editor.search_tabs(query, scope));
        *cache = Some(FindCache {
            query: query.to_owned(),
            scope,
            revision: self.editor.book_revision(),
            hits: hits.clone(),
        });
        hits
    }

    fn show_match(
        &mut self,
        hit: glyph_document::TabMatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .editor
            .tab_name(hit.tab)
            .to_lowercase()
            .contains(&self.tab_filter.read(cx).text().trim().to_lowercase())
        {
            self.tab_filter
                .update(cx, |field, cx| field.set_text("", cx));
        }
        self.switch_tab(hit.tab, window, cx);
        self.editor.select(hit.selection);
        self.refresh_editor(cx);
        self.controls.field.read(cx).focus.focus(window);
    }

    pub(crate) fn step_match(
        &mut self,
        backwards: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hits = self.document_matches(self.controls.field.read(cx).text());
        if hits.is_empty() {
            return;
        }
        let tab = self.editor.active_index();
        let doc = self.editor.document();
        let position = if backwards {
            self.editor.ordered_selection().start
        } else {
            self.editor.ordered_selection().end
        };
        let caret = (doc.block_index(position.block).unwrap_or(0), position.byte);
        let hit = if backwards {
            hits.iter()
                .rev()
                .find(|h| {
                    h.tab < tab || (h.tab == tab && (h.paragraph, h.selection.head.byte) <= caret)
                })
                .unwrap_or(hits.last().unwrap())
        } else {
            hits.iter()
                .find(|h| {
                    h.tab > tab || (h.tab == tab && (h.paragraph, h.selection.anchor.byte) >= caret)
                })
                .unwrap_or(&hits[0])
        };
        self.show_match(*hit, window, cx);
    }

    fn replace_found(&mut self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let hits = self.document_matches(self.controls.field.read(cx).text());
        if hits.is_empty() {
            return;
        }
        let replacement = self.controls.replacement.read(cx).text().to_owned();
        if all {
            self.editor.replace_matches(&hits, &replacement);
            self.refresh_editor(cx);
            self.status = Some((format!("Заменено: {}", hits.len()), false));
        } else {
            if !hits.iter().any(|hit| {
                hit.tab == self.editor.active_index() && hit.selection == self.editor.selection()
            }) {
                self.step_match(false, window, cx);
            }
            self.editor.replace(&replacement);
            self.refresh_editor(cx);
        }
        self.controls.field.read(cx).focus.focus(window);
    }
}

fn matching_commands(query: &str) -> impl Iterator<Item = Entry> + use<> {
    let query = query.trim().to_lowercase();
    [
        FILE, EDIT, INSERT, FORMAT, VIEW, TOOLS, EXTENSIONS, ALIGNMENT, LISTS, PARAGRAPH, SHARE,
        FONT, SIZE, SPACING, IMAGE,
    ]
    .into_iter()
    .flatten()
    .copied()
    .filter(move |Entry(label, action)| {
        !matches!(action, Action::Show(Menu::Search)) && label.to_lowercase().contains(&query)
    })
}

fn entries(menu: Menu) -> &'static [Entry] {
    match menu {
        Menu::File => FILE,
        Menu::Share => SHARE,
        Menu::Edit => EDIT,
        Menu::View => VIEW,
        Menu::Insert => INSERT,
        Menu::Format => FORMAT,
        Menu::Tools => TOOLS,
        Menu::Extensions => EXTENSIONS,
        Menu::Zoom => ZOOM,
        Menu::Paragraph => PARAGRAPH,
        Menu::Font => FONT,
        Menu::Size => SIZE,
        Menu::Alignment => ALIGNMENT,
        Menu::Spacing => SPACING,
        Menu::Lists => LISTS,
        Menu::Image => IMAGE,
        _ => &[],
    }
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Body => "Body",
        Kind::Title => "Title",
        Kind::Heading1 => "Heading 1",
        Kind::Heading2 => "Heading 2",
        Kind::Heading3 => "Heading 3",
    }
}

fn align_icon(alignment: Alignment) -> Icon {
    match alignment {
        Alignment::Left => Icon::AlignLeft,
        Alignment::Center => Icon::AlignCenter,
        Alignment::Right => Icon::AlignRight,
        Alignment::Justify => Icon::AlignJustify,
    }
}
