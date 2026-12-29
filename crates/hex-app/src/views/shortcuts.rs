//! The sheet with every key (`F1`), read from the bindings.

use gpui_kit::*;
use hex_core::layout::Step;
use rust_i18n::t;
use telaio_ui::components::{Shortcut, ShortcutGroup, open_shortcuts_dialog};

use crate::actions::*;

use super::keys::hint;
use super::root::AppView;

/// The keys of the app in groups, for the sheet and for the settings.
fn groups(cx: &App) -> Vec<ShortcutGroup> {
    let row = |label: &str, action: &dyn Action| {
        let keys = hint(action, cx).unwrap_or_default();
        // The key can be the plus sign itself.
        let keys: Vec<&str> = match keys.as_str() {
            "+" => vec!["+"],
            keys => keys.split('+').collect(),
        };
        Shortcut::new(t!(label), &keys)
    };
    let step = |label: &str, step: Step, extend: bool| row(label, &Move { step, extend });
    vec![
        ShortcutGroup {
            title: t!("shortcuts.move").into_owned(),
            shortcuts: vec![
                row("action.go_to", &GoToOffset),
                step("shortcuts.start", Step::Start, false),
                step("shortcuts.end", Step::End, false),
                step("shortcuts.extend", Step::Right, true),
                row("shortcuts.side", &SwitchSide),
                row("action.select_all", &SelectAll),
            ],
        },
        ShortcutGroup {
            title: t!("shortcuts.edit").into_owned(),
            shortcuts: vec![
                row("shortcuts.insert", &ToggleInsert),
                row("action.undo", &Undo),
                row("action.redo", &Redo),
                row("shortcuts.replace", &Replace),
                row("action.fill", &FillSelection),
                row("action.paste", &Paste),
                row("action.paste_text", &PasteText),
            ],
        },
        ShortcutGroup {
            title: t!("shortcuts.view").into_owned(),
            shortcuts: vec![
                row("shortcuts.records", &ToggleRecords),
                row("shortcuts.ebcdic", &ToggleEbcdic),
                row("action.encoding", &ChooseEncoding),
                row("action.byte_order", &ToggleByteOrder),
                row("action.inspector", &ShowInspector),
                row("shortcuts.larger", &ZoomIn),
                row("shortcuts.smaller", &ZoomOut),
            ],
        },
        ShortcutGroup {
            title: t!("shortcuts.find_copy").into_owned(),
            shortcuts: vec![
                row("action.find", &Find),
                row("action.find_next", &FindNext),
                row("action.find_previous", &FindPrevious),
                row("action.copy_hex", &CopyHex),
                row("action.copy_text", &CopyText),
            ],
        },
        ShortcutGroup {
            title: t!("shortcuts.file").into_owned(),
            shortcuts: vec![
                row("action.open_file", &OpenFile),
                row("action.save", &Save),
                row("action.save_as", &SaveAs),
                row("action.reload", &Reload),
                row("action.information", &ShowInformation),
                row("shortcuts.close_tab", &CloseTab),
                row("shortcuts.next_tab", &NextTab),
                row("settings.title", &OpenSettings),
                Shortcut::open_sheet(),
            ],
        },
    ]
}

impl AppView {
    pub(super) fn open_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        open_shortcuts_dialog(groups(cx), window, cx);
    }
}
