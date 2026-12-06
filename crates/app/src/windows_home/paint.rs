//! The library uses ordinary GDI while no editor or GPU device is needed.
use super::{Home, Target, wide};
use crate::{
    library::{
        CARD_GAP, CARD_MAX, CARD_PREVIEW_RATIO, PREVIEW_PAPER, Section, Thumbnail, grid_columns,
    },
    theme::Appearance,
};
use std::{collections::HashMap, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx},
};

#[derive(Clone, Copy, Default)]
pub(super) struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn rect(self) -> RECT {
        RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}
pub(super) fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
pub(super) struct Fonts(HashMap<(i32, bool), HFONT>);
impl Fonts {
    pub fn new() -> Self {
        Self(HashMap::new())
    }
    pub fn get(&mut self, px: i32, bold: bool) -> HFONT {
        *self.0.entry((px, bold)).or_insert_with(|| unsafe {
            CreateFontW(
                -px,
                0,
                0,
                0,
                if bold { 600 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                windows_sys::w!("Segoe UI"),
            )
        })
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        for font in self.0.values() {
            unsafe {
                DeleteObject(*font);
            }
        }
    }
}

struct Canvas<'a> {
    dc: HDC,
    fonts: &'a mut Fonts,
}
impl Canvas<'_> {
    fn raster(&self, paper: Area, thumbnail: &Thumbnail) {
        let Some(bits) = thumbnail.pixels() else {
            return;
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: thumbnail.width as i32,
                biHeight: -(thumbnail.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mode = SetStretchBltMode(self.dc, HALFTONE);
            SetBrushOrgEx(self.dc, 0, 0, null_mut());
            StretchDIBits(
                self.dc,
                paper.x,
                paper.y,
                paper.w,
                paper.h,
                0,
                0,
                thumbnail.width as i32,
                thumbnail.height as i32,
                bits.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            SetStretchBltMode(self.dc, mode);
        }
    }
    fn box_(&self, a: Area, fill: u32, line: u32, r: i32) {
        unsafe {
            SelectObject(self.dc, GetStockObject(DC_BRUSH));
            SelectObject(self.dc, GetStockObject(DC_PEN));
            SetDCBrushColor(self.dc, color(fill));
            SetDCPenColor(self.dc, color(line));
            if r > 0 {
                RoundRect(self.dc, a.x, a.y, a.x + a.w, a.y + a.h, 2 * r, 2 * r);
            } else {
                Rectangle(self.dc, a.x, a.y, a.x + a.w, a.y + a.h);
            }
        }
    }
    fn label(&mut self, text: &str, a: Area, px: i32, bold: bool, ink: u32, align: u32) {
        self.text(
            text,
            a,
            px,
            bold,
            ink,
            align | DT_END_ELLIPSIS | DT_VCENTER | DT_SINGLELINE,
        );
    }
    fn text(&mut self, text: &str, a: Area, px: i32, bold: bool, ink: u32, flags: u32) {
        unsafe {
            SelectObject(self.dc, self.fonts.get(px, bold));
            SetTextColor(self.dc, color(ink));
            let mut rect = a.rect();
            let buf = wide(text);
            DrawTextW(
                self.dc,
                buf.as_ptr(),
                (buf.len() - 1) as i32,
                &mut rect,
                flags | DT_NOPREFIX,
            );
        }
    }
}

impl Home {
    pub(super) fn paint(&mut self, dc: HDC, width: i32, height: i32) {
        let old = unsafe { SaveDC(dc) };
        unsafe {
            SetMapMode(dc, MM_ANISOTROPIC);
            SetWindowExtEx(dc, 96, 96, null_mut());
            SetViewportExtEx(dc, self.dpi, self.dpi, null_mut());
            SetBkMode(dc, TRANSPARENT as i32);
        }
        let t = self.theme();
        let mut c = Canvas {
            dc,
            fonts: &mut self.fonts,
        };
        self.targets.clear();
        c.box_(Area::new(0, 0, width, height), t.chrome, t.chrome, 0);
        c.box_(Area::new(0, 0, width, 61), t.panel, t.line, 0);
        let icon = if t.dark { self.dark_icon } else { self.icon };
        unsafe {
            DrawIconEx(dc, 22, 14, icon, 32, 32, 0, null_mut(), DI_NORMAL);
        }
        c.label("Glyph", Area::new(62, 6, 125, 48), 23, true, t.ink, DT_LEFT);
        let search = Self::search_area(width);
        if self.session.resume {
            let back = Area::new(search.x - 145, 14, 135, 34);
            c.box_(back, t.panel, t.line, 7);
            c.label("←  Back to editor", back, 13, false, t.ink, DT_CENTER);
            self.targets.push((back, Target::Resume));
        }
        c.box_(search, t.rail, t.line, 7);
        let theme_pos = Area::new(width - 55, 12, 37, 36);
        c.box_(theme_pos, t.rail, t.line, 6);
        let x = theme_pos.x + (theme_pos.w - 20) / 2;
        let y = theme_pos.y + (theme_pos.h - 20) / 2;
        unsafe {
            let pen = CreatePen(PS_SOLID, 2, color(t.accent));
            let previous = SelectObject(dc, pen);
            for path in crate::theme::PALETTE_PATHS {
                let points: Vec<_> = path
                    .iter()
                    .map(|&(dx, dy)| windows_sys::Win32::Foundation::POINT {
                        x: x + (dx * 1.25).round() as i32,
                        y: y + (dy * 1.25).round() as i32,
                    })
                    .collect();
                Polyline(dc, points.as_ptr(), points.len() as i32);
            }
            SelectObject(dc, previous);
            DeleteObject(pen);
        }
        self.targets.push((theme_pos, Target::Theme));
        let rail = if width < 815 { 62 } else { 184 };
        c.box_(Area::new(0, 61, rail, height - 90), t.rail, t.line, 0);
        for (i, (section, icon)) in [
            (Section::Home, "⌂"),
            (Section::Recent, "◷"),
            (Section::Documents, "▤"),
            (Section::Favorites, "☆"),
        ]
        .iter()
        .enumerate()
        {
            let a = Area::new(10, 80 + i as i32 * 43, rail - 20, 36);
            let selected = self.section == *section;
            if selected {
                c.box_(a, t.tint, t.tint, 6);
            }
            let ink = if selected { t.accent } else { t.muted };
            c.label(
                icon,
                Area::new(a.x + 4, a.y, 29, a.h),
                19,
                false,
                ink,
                DT_CENTER,
            );
            if rail > 70 {
                c.label(
                    section.label(),
                    Area::new(a.x + 40, a.y, a.w - 43, a.h),
                    14,
                    selected,
                    ink,
                    DT_LEFT,
                );
            }
            self.targets.push((a, Target::Section(*section)));
        }
        let visible = self.library.data.entries(self.section, &self.query);
        let body_width = (width - rail - 58).clamp(250, 1090);
        let x = rail + ((width - rail - body_width) / 2).max(12);
        let has_quick = self.section == Section::Home && self.query.trim().is_empty();
        let header_y = if has_quick { 276 } else { 150 };
        let list = self.library.data.list_view;
        let columns = if list { 1 } else { grid_columns(body_width) };
        let card_width = if list {
            body_width
        } else {
            ((body_width - CARD_GAP * (columns - 1)) / columns).min(CARD_MAX)
        };
        let preview_height = ((card_width - 2) as f32 * CARD_PREVIEW_RATIO).round() as i32;
        let row_height = if list {
            62
        } else {
            preview_height + 62 + CARD_GAP
        };
        let rows = visible.len().div_ceil(columns as usize) as i32;
        self.scroll_max = (header_y + 48 + rows * row_height + 22 - (height - 30)).max(0);
        self.scroll = self.scroll.clamp(0, self.scroll_max);
        let scroll = self.scroll;
        let clip = unsafe { SaveDC(dc) };
        unsafe {
            IntersectClipRect(dc, rail, 61, width, height - 30);
        }
        c.label(
            self.section.title(),
            Area::new(x, 83 - scroll, body_width, 48),
            31,
            true,
            t.ink,
            DT_LEFT,
        );
        if has_quick {
            let half = (body_width - 14) / 2;
            for (i, (title, detail, mark, action)) in [
                ("New document", "Start with a blank page", "+ ", Target::New),
                (
                    "Open or import",
                    "Word, PDF, Glyph or text",
                    "↥",
                    Target::Open,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let a = Area::new(x + i as i32 * (half + 14), 146 - scroll, half, 108);
                c.box_(a, if i == 0 { t.tint } else { t.panel }, t.line, 9);
                let badge = Area::new(a.x + 16, a.y + 36, 32, 32);
                c.box_(badge, t.tint, t.tint, 6);
                c.label(mark, badge, 18, true, t.accent, DT_CENTER);
                c.label(
                    title,
                    Area::new(a.x + 60, a.y + 28, a.w - 76, 27),
                    16,
                    true,
                    t.ink,
                    DT_LEFT,
                );
                c.label(
                    detail,
                    Area::new(a.x + 60, a.y + 55, a.w - 76, 23),
                    13,
                    false,
                    t.muted,
                    DT_LEFT,
                );
                self.targets.push((a, action));
            }
        }
        c.label(
            if self.query.is_empty() {
                self.section.list_label()
            } else {
                "Search results"
            },
            Area::new(x, header_y - scroll, body_width - 100, 32),
            17,
            true,
            t.ink,
            DT_LEFT,
        );
        let toggle = Area::new(x + body_width - 73, header_y - scroll, 73, 30);
        c.box_(toggle, t.panel, t.line, 6);
        c.label(
            if self.library.data.list_view {
                "▦   Grid"
            } else {
                "☰   List"
            },
            toggle,
            13,
            false,
            t.ink,
            DT_CENTER,
        );
        self.targets.push((toggle, Target::List));
        if visible.is_empty() {
            let a = Area::new(x, header_y + 44 - scroll, body_width, 150);
            c.box_(a, t.panel, t.line, 9);
            let msg = if !self.query.is_empty() {
                "No matching documents"
            } else if self.section == Section::Favorites {
                "No favorites yet"
            } else {
                "No documents yet"
            };
            c.label(
                msg,
                Area::new(x, a.y + 28, a.w, 32),
                19,
                true,
                t.ink,
                DT_CENTER,
            );
            let sample = Area::new(x + (a.w - 205) / 2, a.y + 78, 205, 36);
            c.box_(sample, t.tint, t.line, 6);
            c.label(
                "Open sample document",
                sample,
                14,
                true,
                t.accent,
                DT_CENTER,
            );
            self.targets.push((sample, Target::Sample));
        }
        for (i, entry) in visible.into_iter().enumerate() {
            let col = i as i32 % columns;
            let row = i as i32 / columns;
            let a = Area::new(
                x + col * (card_width + CARD_GAP),
                header_y + 43 + row * row_height - scroll,
                card_width,
                row_height - CARD_GAP,
            );
            if a.y + a.h <= 61 || a.y >= height - 30 {
                continue;
            }
            let focused = self.selected.as_ref() == Some(&entry.path);
            c.box_(a, t.panel, if focused { t.accent } else { t.line }, 8);
            self.targets.push((a, Target::Document(entry.path.clone())));
            let footer = if list {
                a.y
            } else {
                let cover = Area::new(a.x + 1, a.y + 1, a.w - 2, preview_height);
                let preview = self
                    .library
                    .previews
                    .get(&entry.path)
                    .and_then(Option::as_ref);
                let thumbnail = preview
                    .and_then(|p| p.thumbnail.as_ref())
                    .filter(|p| p.pixels().is_some());
                let paper_width = cover.w;
                let paper_height = thumbnail.map_or(paper_width * 141 / 100, |p| {
                    (i64::from(paper_width) * i64::from(p.height) / i64::from(p.width)) as i32
                });
                let paper = Area::new(cover.x, cover.y, paper_width, paper_height);
                let frame = unsafe { SaveDC(dc) };
                unsafe {
                    IntersectClipRect(dc, cover.x, cover.y, cover.x + cover.w, cover.y + cover.h);
                    let corners =
                        CreateRoundRectRgn(cover.x, cover.y, a.x + a.w - 1, a.y + a.h - 1, 14, 14);
                    if !corners.is_null() {
                        ExtSelectClipRgn(dc, corners, RGN_AND);
                        DeleteObject(corners);
                    }
                }
                c.box_(cover, PREVIEW_PAPER, PREVIEW_PAPER, 0);
                if let Some(thumbnail) = thumbnail {
                    c.raster(paper, thumbnail);
                } else if let Some(preview) = preview {
                    let mut top = paper.y + 17;
                    if !preview.title.is_empty() {
                        c.label(
                            &preview.title,
                            Area::new(paper.x + 17, top, paper.w - 34, 18),
                            11,
                            true,
                            0x302b39,
                            DT_LEFT,
                        );
                        top += 20;
                    }
                    let text = preview.paragraphs.join("\n\n");
                    c.text(
                        &text,
                        Area::new(
                            paper.x + 17,
                            top,
                            paper.w - 34,
                            paper.y + paper.h - top - 14,
                        ),
                        8,
                        false,
                        0x403a46,
                        DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL,
                    );
                } else {
                    c.label(
                        &entry.format_label(),
                        Area::new(paper.x + 15, paper.y + 15, 66, 24),
                        10,
                        true,
                        t.accent_fill,
                        DT_LEFT,
                    );
                }
                unsafe {
                    RestoreDC(dc, frame);
                }
                c.box_(
                    Area::new(cover.x, cover.y + cover.h, cover.w, 1),
                    t.line,
                    t.line,
                    0,
                );
                cover.y + cover.h
            };
            let title_inset = if list { 76 } else { 22 };
            let label = entry.format_label();
            let metadata_top = footer + if list { 26 } else { 32 };
            c.label(
                &entry.title(),
                Area::new(
                    a.x + 11,
                    footer + if list { 3 } else { 5 },
                    a.w - title_inset,
                    24,
                ),
                14,
                true,
                t.ink,
                DT_LEFT,
            );
            let chip_width = if label.len() > 4 { 46 } else { 36 };
            let chip = Area::new(a.x + 11, metadata_top + 1, chip_width, 17);
            c.box_(chip, t.tint, t.tint, 3);
            c.label(&label, chip, 9, true, t.accent, DT_CENTER);
            c.label(
                &entry.opened_label(),
                Area::new(chip.x + chip.w + 7, metadata_top, a.w - chip.w - 78, 20),
                if list { 10 } else { 11 },
                false,
                t.muted,
                DT_LEFT,
            );
            let actions_top = footer + if list { 8 } else { 28 };
            let star = Area::new(a.x + a.w - 62, actions_top, 26, 27);
            let more = Area::new(a.x + a.w - 33, actions_top, 26, 27);
            c.label(
                if entry.starred { "★" } else { "☆" },
                star,
                17,
                false,
                if entry.starred { t.accent } else { t.muted },
                DT_CENTER,
            );
            c.label("⋯", more, 19, true, t.muted, DT_CENTER);
            self.targets.push((star, Target::Star(entry.path.clone())));
            self.targets.push((more, Target::More(entry.path.clone())));
        }
        unsafe {
            RestoreDC(dc, clip);
        }
        if let Some((top, thumb, _)) = Self::scrollbar(height, self.scroll, self.scroll_max) {
            c.box_(
                Area::new(width - 15, 61, 15, height - 91),
                t.rail,
                t.rail,
                0,
            );
            c.box_(Area::new(width - 12, top, 8, thumb), t.muted, t.muted, 4);
        }
        c.box_(Area::new(0, height - 30, width, 30), t.panel, t.line, 0);
        let storage_error = self.library.error();
        let status_dot = if self.error || storage_error.is_some() {
            t.alert
        } else {
            t.positive
        };
        c.box_(Area::new(17, height - 17, 7, 7), status_dot, status_dot, 3);
        c.label(
            storage_error.as_deref().unwrap_or(&self.status),
            Area::new(31, height - 29, width - 43, 28),
            12,
            false,
            t.muted,
            DT_LEFT,
        );
        if self.renaming.is_some() {
            let a = Self::rename_area(width, height);
            c.box_(a, t.panel, t.line, 9);
            c.label(
                "Rename document",
                Area::new(a.x + 14, a.y + 6, a.w - 28, 29),
                17,
                true,
                t.ink,
                DT_LEFT,
            );
            let ok = Area::new(a.x + a.w - 100, a.y + 83, 85, 31);
            c.box_(ok, t.tint, t.line, 5);
            c.label("Rename", ok, 13, true, t.accent, DT_CENTER);
            self.targets.push((ok, Target::AcceptName));
        }
        if let Some(focused) = self.theme_choice {
            let popup = Area::new(width - 203, 53, 185, 218);
            c.box_(popup, t.chrome, t.line, 9);
            c.label(
                "Appearance",
                Area::new(popup.x + 16, popup.y + 6, 140, 24),
                12,
                false,
                t.muted,
                DT_LEFT,
            );
            for (i, choice) in Appearance::OPTIONS.into_iter().enumerate() {
                let row = Area::new(popup.x + 8, popup.y + 35 + i as i32 * 35, popup.w - 16, 32);
                let selected = choice == self.library.data.appearance;
                if focused == i || selected {
                    c.box_(row, t.tint, t.tint, 6);
                }
                let palette = choice.colors(self.dark);
                let badge = Area::new(row.x + 7, row.y + 4, 24, 24);
                c.box_(badge, palette.tint, palette.tint, 5);
                c.label(
                    theme_symbol(choice),
                    badge,
                    16,
                    true,
                    palette.accent,
                    DT_CENTER,
                );
                c.label(
                    choice.label(),
                    Area::new(row.x + 38, row.y, 91, row.h),
                    14,
                    false,
                    t.ink,
                    DT_LEFT,
                );
                if selected {
                    c.label(
                        "✓",
                        Area::new(row.x + row.w - 27, row.y, 21, row.h),
                        14,
                        true,
                        t.accent,
                        DT_CENTER,
                    );
                }
                self.targets.push((row, Target::SetTheme(choice)));
            }
        }
        unsafe {
            RestoreDC(dc, old);
        }
    }
}

fn theme_symbol(choice: Appearance) -> &'static str {
    match choice {
        Appearance::System => "▣",
        Appearance::Light => "☀",
        Appearance::Dark => "☾",
        Appearance::Sepia => "▤",
        Appearance::Cyberpunk => "ϟ",
    }
}
