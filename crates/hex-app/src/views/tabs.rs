//! The tabs, one for each open file.

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::prelude::*;
use gpui_kit::*;
use telaio_ui::components::{
    CloseScope, DocumentTab, DocumentTabs, PathItems, TabMenuTarget, close_targets, path_items,
    tab_close_items,
};

use crate::actions::CloseTab;
use crate::state::launch::name_of;
use crate::theme::PaletteExt;

use super::root::AppView;

impl AppView {
    pub(super) fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        let palette = cx.palette();
        let dirty = self.dirty_tabs();
        let reorder = weak.clone();
        let mut tabs = DocumentTabs::new("tabs").on_reorder(move |from, to, _, cx| {
            let _ = reorder.update(cx, |view, cx| view.move_tab(from, to, cx));
        });
        for (index, document) in self.documents.iter().enumerate() {
            let (id, path) = (document.id, document.path.clone());
            let (select, close, menu) = (weak.clone(), weak.clone(), weak.clone());
            let target = TabMenuTarget::new(index, &dirty);
            tabs = tabs.item(
                DocumentTab::new(name_of(&path))
                    .icon(IconName::Binary)
                    .icon_color(palette.fg_muted)
                    .selected(index == self.active)
                    .dirty(dirty[index])
                    .tooltip(path.display().to_string())
                    .on_click(move |window, cx| {
                        let _ = select.update(cx, |view, cx| {
                            if let Some(index) = view.tab_index(id) {
                                view.active = index;
                                view.focus.focus(window, cx);
                                view.tab_changed(cx);
                            }
                        });
                    })
                    .on_close(move |window, cx| {
                        let _ = close.update(cx, |view, cx| {
                            if let Some(index) = view.tab_index(id) {
                                view.close_tab(index, window, cx);
                            }
                        });
                    })
                    .context_menu(move |popup: PopupMenu, _, _| {
                        let menu = menu.clone();
                        let popup = tab_close_items(
                            popup,
                            &target,
                            Some(&CloseTab),
                            move |scope, window, cx| {
                                let _ = menu.update(cx, |view, cx| {
                                    view.close_scope(id, scope, window, cx);
                                });
                            },
                        );
                        path_items(popup.separator(), PathItems::new(path.clone()))
                    }),
            );
        }
        tabs
    }

    pub(super) fn tab_index(&self, id: u64) -> Option<usize> {
        self.documents.iter().position(|document| document.id == id)
    }

    /// Another file is on screen.
    pub(super) fn tab_changed(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        self.auto_scroll = None;
        self.panel_scroll.set_offset(Point::default());
        self.sync_search(cx);
        cx.notify();
    }

    pub(super) fn go_to_tab(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.documents.len() as isize;
        if count > 1 {
            self.active = (self.active as isize + by).rem_euclid(count) as usize;
            self.tab_changed(cx);
        }
    }

    pub(super) fn close_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.documents.get(index).map(|document| document.id) {
            self.close_documents(vec![id], window, cx, |_, _, _| {});
        }
    }

    /// Closes some tabs, whatever they have.
    pub(super) fn close_now(&mut self, ids: &[u64], window: &mut Window, cx: &mut Context<Self>) {
        for id in ids {
            let Some(index) = self.tab_index(*id) else {
                continue;
            };
            self.documents.remove(index);
            if index < self.active || self.active == self.documents.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
        if self.documents.is_empty() {
            self.find.open = false;
        }
        self.focus.focus(window, cx);
        self.tab_changed(cx);
    }

    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from >= self.documents.len() {
            return;
        }
        let shown = self.document().map(|document| document.id);
        let document = self.documents.remove(from);
        // On the empty part of the bar it goes to the end.
        let to = to.min(self.documents.len());
        self.documents.insert(to, document);
        self.active = shown.and_then(|id| self.tab_index(id)).unwrap_or(0);
        cx.notify();
    }

    fn close_scope(
        &mut self,
        id: u64,
        scope: CloseScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tab_index(id) else {
            return;
        };
        let ids: Vec<u64> = close_targets(&self.dirty_tabs(), index, scope)
            .into_iter()
            .map(|index| self.documents[index].id)
            .collect();
        self.close_documents(ids, window, cx, |_, _, _| {});
    }
}
