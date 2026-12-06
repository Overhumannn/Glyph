use std::ops::Range;

use glyph_document::Selection;
use gpui::{Context, Window, point, px};

use crate::{Workspace, controls::Menu, input::from_utf16};

pub(crate) struct Correction {
    pub(crate) original: String,
    pub(crate) replacement: Option<String>,
    range: Range<usize>,
}

impl Workspace {
    pub(crate) fn check_spelling(
        &mut self,
        language: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_composition();
        self.show_controls(Menu::Spelling, point(px(18.), px(80.)), window, cx);
        self.controls.spelling.clear();
        self.busy = true;
        self.status = Some(("Checking spelling…".into(), false));
        let document = self.editor.document().clone();
        let task = cx
            .background_executor()
            .spawn(async move { system_spelling(&document.plain_text(), language) });
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, _, cx| {
                view.busy = false;
                match result {
                    Ok(corrections) => {
                        view.status = Some((
                            if corrections.is_empty() {
                                "No spelling issues found"
                            } else {
                                "Select a word or apply a correction"
                            }
                            .into(),
                            false,
                        ));
                        view.controls.spelling = corrections;
                    }
                    Err(error) => view.file_error("Spelling", error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn apply_spelling(
        &mut self,
        index: usize,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        let Some(correction) = self.controls.spelling.get(index) else {
            return;
        };
        let range = from_utf16(self.editor.document(), correction.range.clone());
        let original_selection = self.editor.selection();
        if !self.editor.select(Selection {
            anchor: range.start,
            head: range.end,
        }) || self.editor.selected_text() != correction.original
        {
            self.editor.select(original_selection);
            self.file_error("Spelling", "the text changed. Check spelling again");
            cx.notify();
            return;
        }
        if replace && let Some(text) = &correction.replacement {
            self.editor.replace(text);
            self.controls.spelling.clear();
        }
        self.close_controls(window, cx);
        self.refresh_editor(cx);
    }
}

#[cfg(not(windows))]
fn system_spelling(_: &str, _: &str) -> Result<Vec<Correction>, String> {
    Err("the system spelling checker is available on Windows".into())
}

#[cfg(windows)]
fn system_spelling(text: &str, language: &str) -> Result<Vec<Correction>, String> {
    use windows::{
        Win32::{
            Globalization::{
                CORRECTIVE_ACTION_DELETE, CORRECTIVE_ACTION_NONE, CORRECTIVE_ACTION_REPLACE,
                ISpellCheckerFactory, SpellCheckerFactory,
            },
            System::Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize,
            },
        },
        core::{PCWSTR, PWSTR},
    };

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // Balanced with the successful initialization on this worker.
            unsafe {
                CoUninitialize();
            }
        }
    }

    fn take_string(pointer: PWSTR) -> Option<String> {
        if pointer.0.is_null() {
            return None;
        }
        // The spell checker returns COM-allocated strings that the caller must release.
        unsafe {
            let string = pointer.to_string().ok();
            CoTaskMemFree(Some(pointer.0.cast()));
            string
        }
    }

    // The spell checker and all its returned interfaces are kept inside this worker apartment.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|error| error.to_string())?;
        let _apartment = Apartment;
        let factory: ISpellCheckerFactory =
            CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| error.to_string())?;
        let tag = language.encode_utf16().chain([0]).collect::<Vec<_>>();
        let checker = factory
            .CreateSpellChecker(PCWSTR(tag.as_ptr()))
            .map_err(|_| format!("the {language} spelling dictionary is unavailable in Windows"))?;
        let mut corrections = Vec::new();
        let mut base = 0;
        for paragraph in text.split('\n') {
            let wide = paragraph
                .encode_utf16()
                .map(|unit| if unit == 0 { 32 } else { unit })
                .chain([0])
                .collect::<Vec<_>>();
            if wide.len() == 1 {
                base += 1;
                continue;
            }
            let matches = checker
                .Check(PCWSTR(wide.as_ptr()))
                .map_err(|error| error.to_string())?;
            loop {
                let mut error = None;
                matches
                    .Next(&mut error)
                    .ok()
                    .map_err(|error| error.to_string())?;
                let Some(error) = error else { break };
                let action = error
                    .CorrectiveAction()
                    .map_err(|error| error.to_string())?;
                if action == CORRECTIVE_ACTION_NONE {
                    continue;
                }
                let start = error.StartIndex().map_err(|error| error.to_string())? as usize;
                let len = error.Length().map_err(|error| error.to_string())? as usize;
                let Some(word) = wide.get(start..start.saturating_add(len)) else {
                    continue;
                };
                let original = String::from_utf16_lossy(word);
                let replacement = if action == CORRECTIVE_ACTION_REPLACE {
                    error.Replacement().ok().and_then(take_string)
                } else if action == CORRECTIVE_ACTION_DELETE {
                    Some(String::new())
                } else {
                    let query = word.iter().copied().chain([0]).collect::<Vec<_>>();
                    checker
                        .Suggest(PCWSTR(query.as_ptr()))
                        .ok()
                        .and_then(|suggestions| {
                            let mut first = [PWSTR::null()];
                            suggestions.Next(&mut first, None).ok().ok()?;
                            take_string(first[0])
                        })
                };
                corrections.push(Correction {
                    original,
                    replacement,
                    range: base + start..base + start + len,
                });
                if corrections.len() >= 20 {
                    return Ok(corrections);
                }
            }
            base += wide.len();
        }
        Ok(corrections)
    }
}
