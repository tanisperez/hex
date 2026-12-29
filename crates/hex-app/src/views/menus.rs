//! The menu of the bytes.

use rust_i18n::t;
use telaio_ui::components::{MenuEntries, MenuItem};

use crate::actions::*;

use super::copying::MAX_NEEDLE;
use super::root::AppView;

impl AppView {
    /// What can be done with the selection.
    pub(super) fn byte_menu(&self) -> MenuEntries {
        let len = self
            .document()
            .map_or(0, |document| document.selection.count());
        MenuEntries::new()
            .action(t!("action.copy_hex"), Box::new(CopyHex))
            .action(t!("action.copy_text"), Box::new(CopyText))
            .action(t!("action.copy_base64"), Box::new(CopyBase64))
            .action(t!("action.copy_c"), Box::new(CopyC))
            .action(t!("action.copy_rust"), Box::new(CopyRust))
            .separator()
            .action(t!("action.copy_offset"), Box::new(CopyOffset))
            .item(
                MenuItem::action(t!("action.find_selection"), Box::new(FindSelection))
                    .disabled(len > MAX_NEEDLE),
            )
            .action(t!("action.save_selection"), Box::new(SaveSelection))
            .separator()
            .action(t!("action.select_all"), Box::new(SelectAll))
    }
}
