//! The actions of the app and their keys. The keys that move the cursor work only while the focus
//! is on the bytes (the `Viewer` context), so typing in a field never moves it.

use gpui_kit::{App, KeyBinding, actions};
use hex_core::layout::Step;

actions!(
    hex,
    [
        OpenFile,
        CloseTab,
        NextTab,
        PreviousTab,
        /// Reads the file again.
        Reload,
        OpenSettings,
        OpenShortcuts,
        ShowInformation,
        ShowInspector,
        /// Goes from the bytes to the records and back.
        ToggleRecords,
        /// Goes from EBCDIC to the other encoding and back.
        ToggleEbcdic,
        ChooseEncoding,
        ToggleByteOrder,
        GoToOffset,
        Find,
        FindNext,
        FindPrevious,
        /// Closes the search, or leaves only the cursor selected.
        Dismiss,
        /// Goes from the bytes to their text and back.
        SwitchSide,
        SelectAll,
        CopyHex,
        CopyText,
        CopyBase64,
        CopyC,
        CopyRust,
        CopyOffset,
        FindSelection,
        SaveSelection,
        Save,
        SaveAs,
        Undo,
        Redo,
        /// Goes from writing over the bytes to inserting, and back.
        ToggleInsert,
        Delete,
        DeleteBefore,
        Cut,
        /// Writes the bytes of the clipboard.
        Paste,
        PasteText,
        FillSelection,
        InsertBytes,
        /// Opens the search with what goes in the place of the results.
        Replace,
        ZoomIn,
        ZoomOut,
        ZoomReset,
    ]
);

/// Moves the cursor. `extend` keeps the other end of the selection.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = hex, no_json)]
pub struct Move {
    pub step: Step,
    pub extend: bool,
}

/// The key contexts of the bytes and of the search bar.
pub const VIEWER: &str = "Viewer";
pub const FIND_BAR: &str = "FindBar";
/// A value of the inspector while it is written.
pub const VALUE_FIELD: &str = "ValueField";

/// Registers every key. The hints of the interface read them back ([`crate::views::keys`]).
pub fn bind_keys(cx: &mut App) {
    let viewer = Some(VIEWER);
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("f5", Reload, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new(
            telaio_ui::components::OPEN_SHORTCUTS_KEYSTROKE,
            OpenShortcuts,
            None,
        ),
        KeyBinding::new("ctrl-i", ShowInformation, None),
        KeyBinding::new("f4", ShowInspector, None),
        KeyBinding::new("ctrl-r", ToggleRecords, None),
        KeyBinding::new("ctrl-e", ToggleEbcdic, None),
        KeyBinding::new("ctrl-shift-e", ChooseEncoding, None),
        KeyBinding::new("ctrl-b", ToggleByteOrder, None),
        KeyBinding::new("ctrl-g", GoToOffset, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("f3", FindNext, None),
        KeyBinding::new("shift-f3", FindPrevious, None),
        KeyBinding::new("ctrl-h", Replace, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("ctrl-shift-s", SaveAs, None),
        KeyBinding::new("insert", ToggleInsert, viewer),
        // The fields have their own, so these are only of the bytes.
        KeyBinding::new("ctrl-z", Undo, viewer),
        KeyBinding::new("ctrl-shift-z", Redo, viewer),
        KeyBinding::new("ctrl-y", Redo, viewer),
        KeyBinding::new("delete", Delete, viewer),
        KeyBinding::new("backspace", DeleteBefore, viewer),
        KeyBinding::new("ctrl-x", Cut, viewer),
        KeyBinding::new("ctrl-v", Paste, viewer),
        KeyBinding::new("ctrl-shift-v", PasteText, viewer),
        KeyBinding::new("ctrl-l", FillSelection, viewer),
        KeyBinding::new("escape", Dismiss, Some(VALUE_FIELD)),
        KeyBinding::new("escape", Dismiss, viewer),
        KeyBinding::new("escape", Dismiss, Some(FIND_BAR)),
        KeyBinding::new("tab", SwitchSide, viewer),
        KeyBinding::new("ctrl-a", SelectAll, viewer),
        KeyBinding::new("ctrl-c", CopyHex, viewer),
        KeyBinding::new("ctrl-shift-c", CopyText, viewer),
        // The first key of each action is the one the hints show.
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
    ]);
    let moves = [
        ("left", "shift-left", Step::Left),
        ("right", "shift-right", Step::Right),
        ("up", "shift-up", Step::Up),
        ("down", "shift-down", Step::Down),
        ("pageup", "shift-pageup", Step::PageUp),
        ("pagedown", "shift-pagedown", Step::PageDown),
        ("home", "shift-home", Step::RowStart),
        ("end", "shift-end", Step::RowEnd),
        ("ctrl-home", "ctrl-shift-home", Step::Start),
        ("ctrl-end", "ctrl-shift-end", Step::End),
    ];
    for (key, shifted, step) in moves {
        let action = |extend| Move { step, extend };
        cx.bind_keys([
            KeyBinding::new(key, action(false), viewer),
            KeyBinding::new(shifted, action(true), viewer),
        ]);
    }
}
