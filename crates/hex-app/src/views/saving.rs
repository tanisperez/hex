//! Saving the files, and asking before their changes are lost.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::notification::Notification;
use gpui_kit::component::*;
use gpui_kit::*;
use hex_file::{Progress, Running, SaveError, SavePlan, Saved};
use rust_i18n::t;
use telaio_ui::components::{
    ConfirmDialog, UnsavedChoice, open_confirm_dialog, open_unsaved_dialog,
};

use crate::state::format;
use crate::state::launch::name_of;

use super::document::{Busy, Content, Document, Notice, Work};
use super::opening::reason;
use super::root::AppView;

/// How often the progress shows.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

impl AppView {
    /// Something long starts with a file, whose bytes cannot change until it ends.
    pub(super) fn start_work(&mut self, id: u64, work: Work, cx: &mut Context<Self>) -> Running {
        let running = Running::default();
        let shown = Running(running.0.clone());
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_EVERY).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        if let Some(document) = self.documents.iter_mut().find(|other| other.id == id) {
            document.busy = Some(Busy {
                work,
                // Closing the file stops it.
                running: shown,
                _tick: tick,
            });
        }
        cx.notify();
        running
    }

    /// Saves the file on screen.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A file without changes is not written again.
        let dirty = self.document().filter(|document| document.is_dirty());
        if let Some(id) = dirty.map(|document| document.id) {
            self.save_document(id, window, cx).detach();
        }
    }

    /// Saves a file. The answer is whether everything is on the disk.
    fn save_document(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        let backup = self.settings.backup;
        self.write_document(id, window, cx, move |plan, progress| {
            plan.save(backup, progress)
        })
    }

    fn write_document(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
        write: impl FnOnce(SavePlan, &Progress) -> Result<Saved, SaveError> + Send + 'static,
    ) -> Task<bool> {
        let Some(document) = self.documents.iter().find(|other| other.id == id) else {
            return Task::ready(false);
        };
        let Some(buffer) = document.buffer().filter(|_| document.busy.is_none()) else {
            return Task::ready(false);
        };
        let plan = buffer.plan();
        let running = self.start_work(id, Work::Saving, cx);
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx
                .background_spawn(async move { write(plan, &running.0) })
                .await;
            this.update_in(cx, |view, window, cx| {
                view.document_saved(id, saved, window, cx)
            })
            .unwrap_or(false)
        })
    }

    fn document_saved(
        &mut self,
        id: u64,
        saved: Result<Saved, SaveError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        cx.notify();
        let Some(document) = self.documents.iter_mut().find(|other| other.id == id) else {
            return false;
        };
        document.busy = None;
        let name = name_of(&document.path);
        let error = match saved {
            Ok(saved) => {
                if let Content::Ready(buffer) = &mut document.content {
                    buffer.saved(saved);
                    document.path = buffer.source().path().to_path_buf();
                }
                if document.notice == Some(Notice::Changed) {
                    document.notice = None;
                }
                return true;
            }
            Err(SaveError::Stopped) => return false,
            Err(SaveError::Changed) => {
                document.notice = Some(Notice::Changed);
                return false;
            }
            Err(error) => error,
        };
        log::warn!("a file cannot be saved: {error}");
        let text = match &error {
            SaveError::Io(error) => t!("save.failed", name = name, reason = reason(error)),
            SaveError::Backup(error) => {
                t!("save.no_backup", name = name, reason = reason(error))
            }
            _ => t!("save.fixed", name = name),
        };
        window.push_notification(Notification::error(text.into_owned()), cx);
        false
    }

    /// Asks for another name and saves there. The tab goes on with the new file.
    pub(super) fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document() else {
            return;
        };
        if document.buffer().is_none() || document.busy.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let id = document.id;
        let name = name_of(&document.path);
        let directory = document.path.parent().unwrap_or(Path::new(""));
        let asked = cx.prompt_for_new_path(directory, Some(&name));
        cx.spawn_in(window, async move |this, cx| match asked.await {
            Ok(Ok(Some(target))) => {
                let _ = this.update_in(cx, |view, window, cx| {
                    view.save_in(id, target, window, cx).detach()
                });
            }
            Ok(Err(error)) => log::warn!("the system could not ask for a file: {error}"),
            _ => {}
        })
        .detach();
    }

    fn save_in(
        &mut self,
        id: u64,
        target: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<bool> {
        self.write_document(id, window, cx, move |plan, progress| {
            plan.save_as(&target, progress)
        })
    }

    /// Reads the file on screen again. With changes, it asks first.
    pub(super) fn ask_reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.document().is_some_and(Document::is_dirty) {
            return self.reload(cx);
        }
        if window.has_active_dialog(cx) {
            return;
        }
        let weak = cx.weak_entity();
        let confirm = ConfirmDialog {
            title: t!("reload.title").into_owned().into(),
            text: t!("reload.text").into_owned().into(),
            confirm_label: t!("reload.confirm").into_owned().into(),
            destructive: true,
            show_cancel: true,
            icon: None,
            on_confirm: Rc::new(move |_, cx| {
                let _ = weak.update(cx, |view, cx| view.reload(cx));
            }),
        };
        open_confirm_dialog(window, cx, confirm);
    }

    /// Which tabs have something to save, in the order of the bar.
    pub(super) fn dirty_tabs(&self) -> Vec<bool> {
        self.documents.iter().map(Document::is_dirty).collect()
    }

    /// Closes some files, after asking what to do with their changes, and goes on when all of them
    /// are closed.
    pub(super) fn close_documents(
        &mut self,
        ids: Vec<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        // The actions reach the window under a dialog too.
        if window.has_active_dialog(cx) {
            return;
        }
        let closing = |document: &&Document| ids.contains(&document.id);
        let saving = self.documents.iter().filter(closing).find(|document| {
            let busy = document.busy.as_ref();
            busy.is_some_and(|busy| busy.work == Work::Saving)
        });
        if let Some(document) = saving {
            let text = t!("save.wait", name = name_of(&document.path)).into_owned();
            return window.push_notification(Notification::warning(text), cx);
        }
        let unsaved: Vec<&Document> = self
            .documents
            .iter()
            .filter(closing)
            .filter(|document| document.is_dirty())
            .collect();
        if unsaved.is_empty() {
            self.close_now(&ids, window, cx);
            return then(self, window, cx);
        }
        let names = unsaved
            .iter()
            .map(|document| {
                let changes = format::changes(document.counts());
                let name = name_of(&document.path);
                match changes.is_empty() {
                    true => name.into(),
                    false => format!("{name}: {changes}").into(),
                }
            })
            .collect();
        let unsaved: Vec<u64> = unsaved.iter().map(|document| document.id).collect();
        let weak = cx.weak_entity();
        open_unsaved_dialog(window, cx, names, move |choice, window, cx| {
            let (ids, unsaved) = (ids.clone(), unsaved.clone());
            let _ = weak.update(cx, |view, cx| match choice {
                UnsavedChoice::Discard => {
                    view.close_now(&ids, window, cx);
                    then(view, window, cx);
                }
                UnsavedChoice::SaveAll => view.save_and_close(ids, unsaved, window, cx, then),
            });
        });
    }

    fn save_and_close(
        &mut self,
        ids: Vec<u64>,
        unsaved: Vec<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: fn(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        let saves: Vec<(u64, Task<bool>)> = unsaved
            .into_iter()
            .map(|id| (id, self.save_document(id, window, cx)))
            .collect();
        cx.spawn_in(window, async move |this, cx| {
            let mut left = Vec::new();
            for (id, save) in saves {
                if !save.await {
                    left.push(id);
                }
            }
            let _ = this.update_in(cx, |view, window, cx| {
                let closed: Vec<u64> = ids.into_iter().filter(|id| !left.contains(id)).collect();
                view.close_now(&closed, window, cx);
                match left.first().and_then(|id| view.tab_index(*id)) {
                    // What went wrong is said over its bytes.
                    Some(index) => {
                        view.active = index;
                        view.tab_changed(cx);
                    }
                    None => then(view, window, cx),
                }
            });
        })
        .detach();
    }

    /// Whether leaving now would lose something: a file has changes, or is still being saved.
    pub(super) fn is_pending(&self) -> bool {
        self.documents
            .iter()
            .any(|document| document.busy.is_some() || document.is_dirty())
    }

    /// Whether the window can close now. Otherwise it asks, and closes it later.
    pub fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.is_pending() {
            return true;
        }
        let ids = self.documents.iter().map(|document| document.id).collect();
        self.close_documents(ids, window, cx, |_, window, _| window.remove_window());
        false
    }
}
