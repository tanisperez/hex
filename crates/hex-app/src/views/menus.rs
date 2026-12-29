//! The menu of the bytes.

use rust_i18n::t;
use telaio_ui::components::{MenuEntries, MenuItem};

use crate::actions::*;

use super::copying::MAX_NEEDLE;
use super::root::AppView;

impl AppView {
    /// What can be done with the selection.
    pub(super) fn byte_menu(&self) -> MenuEntries {
        let Some(document) = self.document() else {
            return MenuEntries::new();
        };
        let selected = document.selected();
        let len = selected.end - selected.start;
        let target = document.target();
        let writes = target.is_some();
        let inserts = target.is_some_and(|target| target.insert);
        let item = |label, action, on: bool| MenuItem::action(label, action).disabled(!on);
        let clear = match inserts {
            true => t!("action.delete"),
            false => t!("action.clear"),
        };
        MenuEntries::new()
            // Without inserting, the size of the file does not change.
            .item(item(t!("action.cut"), Box::new(Cut), inserts && len > 0))
            .item(item(t!("action.copy_hex"), Box::new(CopyHex), len > 0))
            .submenu(
                t!("action.copy_as"),
                MenuEntries::new()
                    .action(t!("action.copy_text"), Box::new(CopyText))
                    .action(t!("action.copy_base64"), Box::new(CopyBase64))
                    .action(t!("action.copy_c"), Box::new(CopyC))
                    .action(t!("action.copy_rust"), Box::new(CopyRust)),
            )
            .item(item(t!("action.paste"), Box::new(Paste), writes))
            .item(item(t!("action.paste_text"), Box::new(PasteText), writes))
            .separator()
            .item(item(
                t!("action.fill"),
                Box::new(FillSelection),
                writes && len > 0,
            ))
            .item(item(clear, Box::new(Delete), writes && len > 0))
            .item(item(
                t!("action.insert_bytes"),
                Box::new(InsertBytes),
                inserts,
            ))
            .separator()
            .action(t!("action.copy_offset"), Box::new(CopyOffset))
            .item(item(
                t!("action.find_selection"),
                Box::new(FindSelection),
                (1..=MAX_NEEDLE).contains(&len),
            ))
            .item(item(
                t!("action.save_selection"),
                Box::new(SaveSelection),
                len > 0,
            ))
            .separator()
            .action(t!("action.select_all"), Box::new(SelectAll))
    }
}
