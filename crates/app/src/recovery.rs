use crate::{Workspace, recovery_paths};
use glyph_document::{BookRevision, Editor};
use glyph_storage::recovery::Session;
use gpui::{Context, Window};
use std::{
    io,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Default)]
struct Slot {
    session: Option<Session>,
    closed: bool,
}

#[derive(Default)]
pub(crate) struct Recovery {
    slot: Arc<Mutex<Slot>>,
    scheduled: bool,
    written: Option<BookRevision>,
}

impl Recovery {
    /// Prevent a pending writer for the old document from resurrecting a closed session.
    pub(crate) fn retire(&mut self) -> io::Result<()> {
        let mut slot = self
            .slot
            .lock()
            .map_err(|_| io::Error::other("recovery writer lock"))?;
        let result = if let Some(session) = slot.session.as_mut() {
            let result = session.retire();
            if !session.is_closed() {
                return result;
            }
            result
        } else {
            Ok(())
        };
        slot.closed = true;
        drop(slot);
        *self = Self::default();
        result
    }
}

impl Workspace {
    pub(crate) fn schedule_recovery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dirty() {
            if (self.recovery.scheduled || self.recovery.written.is_some())
                && let Err(e) = self.recovery.retire()
            {
                self.file_error("Close recovery draft", e);
            }
            return;
        }
        if self.recovery.scheduled
            || self
                .recovery
                .written
                .as_ref()
                .is_some_and(|stamp| self.editor.is_at(stamp))
        {
            return;
        }
        let slot = self.recovery.slot.clone();
        self.recovery.scheduled = true;
        let delay = cx.background_executor().timer(Duration::from_millis(250));
        cx.spawn_in(window, async move |view, cx| {
            delay.await;
            let snapshot = view
                .update(cx, |v, _| {
                    if !Arc::ptr_eq(&slot, &v.recovery.slot) {
                        return None;
                    }
                    if !v.dirty() {
                        v.recovery.scheduled = false;
                        return None;
                    }
                    Some((v.editor.snapshot(), v.editor.book_revision()))
                })
                .ok()
                .flatten();
            let Some((document, revision)) = snapshot else {
                return;
            };
            let writer = slot.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut state = writer
                        .lock()
                        .map_err(|_| io::Error::other("recovery writer lock"))?;
                    if state.closed {
                        return Ok(());
                    }
                    if state.session.is_none() {
                        let root = recovery_paths::root().ok_or_else(|| {
                            io::Error::other("local recovery directory unavailable")
                        })?;
                        state.session = Some(Session::create(&root)?);
                    }
                    state.session.as_mut().unwrap().checkpoint(&document)
                })
                .await;
            let failed = result.is_err();
            let _ = view.update(cx, |v, cx| {
                if !Arc::ptr_eq(&slot, &v.recovery.slot) {
                    return;
                }
                match result {
                    Ok(()) => {
                        v.recovery.written = Some(revision);
                        v.recovery.scheduled = false;
                    }
                    Err(e) => v.file_error("Draft recovery", e),
                }
                cx.notify();
            });
            if failed {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                let _ = view.update(cx, |v, cx| {
                    if Arc::ptr_eq(&slot, &v.recovery.slot) {
                        v.recovery.scheduled = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn restore_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = recovery_paths::root() else {
            return;
        };
        self.busy = true;
        let job = cx
            .background_executor()
            .spawn(async move { glyph_storage::recovery::recover_next(&root) });
        cx.spawn_in(window, async move |view, cx| {
            let result = job.await;
            let _ = view.update_in(cx, |v, window, cx| {
                v.busy = false;
                match result {
                    Ok(Some((session, doc))) => {
                        v.install_document(Editor::new(doc), None, None, window, cx);
                        v.recovery.slot = Arc::new(Mutex::new(Slot {
                            session: Some(session),
                            closed: false,
                        }));
                        v.recovery.written = Some(v.editor.book_revision());
                        v.saved_revision = None;
                        v.status =
                            Some(("Recovered draft · Save a copy with Ctrl+S".into(), false));
                    }
                    Ok(None) => {}
                    Err(e) => v.file_error("Restore draft", e),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
