use gpui::{
    AnyElement, Context, Entity, FontWeight, MouseButton, Pixels, Point, PromptButton, PromptLevel,
    Window, div, prelude::*, px, rgb,
};
use std::path::PathBuf;

use crate::{
    Workspace,
    search::{Search, text_field},
    theme::Theme,
    ui::command,
};

use crate::entry_files::{ACTIONS, Action, FileChange};

pub(crate) struct EntryMenu {
    path: PathBuf,
    position: Point<Pixels>,
    selected: usize,
    rename: Option<Entity<Search>>,
}

impl Workspace {
    pub(crate) fn show_entry_menu(
        &mut self,
        path: PathBuf,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.entry_menu = Some(EntryMenu {
            path,
            position,
            selected: 0,
            rename: None,
        });
        self.theme_open = false;
        self.focus.focus(window);
        cx.notify();
    }

    fn dismiss_entry_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.entry_menu = None;
        self.focus.focus(window);
        cx.notify();
    }

    pub(crate) fn entry_menu_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.entry_menu.as_mut() else {
            return;
        };
        match key {
            "escape" => self.dismiss_entry_menu(window, cx),
            "enter" if menu.rename.is_some() => self.commit_entry_name(window, cx),
            "enter" => {
                let action = ACTIONS[menu.selected];
                self.entry_action(action, window, cx);
            }
            "up" | "down" if menu.rename.is_none() => {
                let step = if key == "up" { ACTIONS.len() - 1 } else { 1 };
                menu.selected = (menu.selected + step) % ACTIONS.len();
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(crate) fn entry_overlay(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.entry_menu.as_ref()?;
        let screen = window.viewport_size();
        let width = px(if menu.rename.is_some() { 300. } else { 244. });
        let height = px(if menu.rename.is_some() { 130. } else { 300. });
        let left = menu
            .position
            .x
            .min(screen.width - width - px(6.))
            .max(px(4.));
        let top = menu
            .position
            .y
            .min(screen.height - height - px(6.))
            .max(px(4.));
        let name = menu
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut pane = div()
            .id("entry-options")
            .absolute()
            .left(left)
            .top(top)
            .w(width)
            .max_h(screen.height - px(12.))
            .overflow_y_scroll()
            .occlude()
            .flex()
            .flex_col()
            .p(px(6.))
            .gap(px(1.))
            .bg(rgb(theme.chrome))
            .border_1()
            .border_color(rgb(theme.line))
            .rounded(px(9.))
            .shadow_lg()
            .child(
                div()
                    .w_full()
                    .px(px(8.))
                    .py(px(5.))
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            );
        if let Some(field) = &menu.rename {
            pane = pane
                .child(text_field(
                    field.clone(),
                    "entry-name",
                    "File name",
                    theme,
                    window,
                    cx,
                ))
                .child(
                    command("apply-entry-name", theme, true, true)
                        .child("Rename")
                        .on_click(
                            cx.listener(|view, _, window, cx| view.commit_entry_name(window, cx)),
                        ),
                );
        } else {
            let starred = self.library.is_starred(&menu.path);
            for (i, action) in ACTIONS.iter().copied().enumerate() {
                let label = action.label(starred);
                pane = pane.child(
                    command(("entry-option", i), theme, i == menu.selected, true)
                        .w_full()
                        .h(px(29.))
                        .when(action == Action::Trash, |b| b.text_color(rgb(theme.alert)))
                        .child(label)
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.entry_action(action, window, cx)
                        })),
                );
            }
        }
        Some(
            div()
                .id("entry-context-menu")
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("dismiss-entry-options")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _, window, cx| view.dismiss_entry_menu(window, cx)),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|view, _, window, cx| view.dismiss_entry_menu(window, cx)),
                        ),
                )
                .child(pane)
                .into_any_element(),
        )
    }

    fn entry_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.entry_menu.as_mut() else {
            return;
        };
        let path = menu.path.clone();
        if action == Action::Rename {
            let field = cx.new(Search::new);
            cx.observe(&field, |_, _, cx| cx.notify()).detach();
            field.update(cx, |field, cx| {
                field.set_text(&path.file_stem().unwrap_or_default().to_string_lossy(), cx)
            });
            field.read(cx).focus.focus(window);
            menu.rename = Some(field);
            cx.notify();
            return;
        }
        self.dismiss_entry_menu(window, cx);
        match action {
            Action::Open => self.open_recent(path, window, cx),
            Action::Share => self.share_entry(path, window, cx),
            Action::Favorite => self.library.star(&path),
            Action::Reveal => cx.reveal_path(&path),
            Action::Forget => {
                self.library.forget(&path);
                self.status = Some(("Removed from recent documents".into(), false));
            }
            Action::Duplicate => self.change_entry(path, FileChange::Duplicate, window, cx),
            Action::Trash => {
                self.busy = true;
                let choice = window.prompt(
                    PromptLevel::Warning,
                    "Move this file to Trash?",
                    Some(&path.to_string_lossy()),
                    &[
                        PromptButton::cancel("Cancel"),
                        PromptButton::new("Move to Trash"),
                    ],
                    cx,
                );
                cx.spawn_in(window, async move |view, cx| {
                    let accepted = choice.await.ok() == Some(1);
                    let _ = view.update_in(cx, |view, window, cx| {
                        view.busy = false;
                        if accepted {
                            view.change_entry(path, FileChange::Trash, window, cx);
                        } else {
                            view.focus.focus(window);
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Action::Rename => {}
        }
        cx.notify();
    }

    fn commit_entry_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.entry_menu.as_ref() else {
            return;
        };
        let Some(field) = &menu.rename else { return };
        let name = field.read(cx).text().trim().to_owned();
        let path = menu.path.clone();
        self.dismiss_entry_menu(window, cx);
        self.change_entry(path, FileChange::Rename(name), window, cx);
    }

    fn change_entry(
        &mut self,
        path: PathBuf,
        change: FileChange,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        let source = path.clone();
        let task = cx.background_executor().spawn(async move {
            let result = change.apply(&source);
            (change, result)
        });
        cx.spawn_in(window, async move |view, cx| {
            let (change, result) = task.await;
            let _ = view.update_in(cx, |view, _, cx| {
                view.busy = false;
                match result {
                    Ok(Some(new)) if new != path => {
                        let rename = matches!(change, FileChange::Rename(_));
                        if rename {
                            if view.path.as_ref() == Some(&path) {
                                view.path = Some(new.clone());
                            }
                            if view.source_path.as_ref() == Some(&path) {
                                view.source_path = Some(new.clone());
                            }
                        }
                        view.library.file_changed(&path, &new, rename);
                        view.status = Some((
                            if rename {
                                "File renamed"
                            } else {
                                "Copy created"
                            }
                            .into(),
                            false,
                        ));
                    }
                    Ok(None) => {
                        view.library.forget(&path);
                        if view.path.as_ref().or(view.source_path.as_ref()) == Some(&path) {
                            view.path = None;
                            view.source_path = None;
                            if !view.dirty() {
                                view.editor_open = false;
                                view.pdf = None;
                            }
                        }
                        view.status = Some(("File moved to Trash".into(), false));
                    }
                    Ok(Some(_)) => {}
                    Err(error) => view.file_error("File action", error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    #[cfg(windows)]
    fn share_entry(&mut self, path: PathBuf, window: &Window, cx: &mut Context<Self>) {
        self.file_share.take();
        self.busy = true;
        cx.spawn_in(window, async move |view, cx| {
            let item = crate::shell_actions::share_item(&path)
                .await
                .map_err(|e| e.to_string());
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                match item.and_then(|item| crate::shell_actions::FileShare::show(window, item)) {
                    Ok(share) => view.file_share = Some(share),
                    Err(error) => view.file_error("Share file", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(not(windows))]
    fn share_entry(&mut self, path: PathBuf, _window: &Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        let result = std::process::Command::new("open")
            .args(["-a", "Mail"])
            .arg(path)
            .spawn();
        #[cfg(not(target_os = "macos"))]
        let result = std::process::Command::new("xdg-email")
            .arg("--attach")
            .arg(path)
            .spawn();
        if let Err(error) = result {
            self.file_error("Share file", error);
        }
        cx.notify();
    }
}

#[cfg(windows)]
impl crate::shell_actions::FileShare {
    fn show(
        window: &Window,
        item: crate::shell_actions::ShareItem,
    ) -> std::result::Result<Self, String> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows::Win32::Foundation::HWND;
        let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(window)
            .map_err(|e| e.to_string())?
            .as_raw()
        else {
            return Err("Windows window handle unavailable".into());
        };
        let hwnd = HWND(handle.hwnd.get() as *mut _);
        Self::for_hwnd(hwnd, item)
    }
}
