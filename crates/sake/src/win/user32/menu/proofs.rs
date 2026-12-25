//! メニューのハンドル (`minted`) と DestroyMenu の壊し方 (`ending`) の性質。Windows 実機との照合は guest/menuedit.c・formbar.c の縦断試験。

use super::minted;

/// 新しいハンドル (型のとおり 0 にならない) の次に返すハンドルは必ず前のものより大きい (控えが 0 に戻って初めから返し直すこともない)。
#[kani::proof]
#[kani::unwind(1)]
fn menu_handles_never_repeat() {
    let Some((handle, next)) = minted(kani::any()) else { return };
    assert!(next > handle.get());
    if let Some((following, _)) = minted(next) {
        assert!(following > handle);
    }
}

/// WM_UAHINITMENU の既定の処理の答えは、題名の欄 (WS_CAPTION の両方のビット) があってメニューが生きていれば 1、他は 0。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_menu_init_answer() {
    use crate::win::user32::menu::init::answer;
    let style: u32 = kani::any();
    let captioned = style & 0x0080_0000 != 0 && style & 0x0040_0000 != 0;
    let alive: bool = kani::any();
    assert_eq!(answer(style, alive), u32::from(captioned && alive));
}

/// DestroyMenu の壊し方: システムメニューかサブメニューならいつも拒み、他はウィンドウのメニューのときだけ行を残す。三つの真偽の全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_destroyed_menu_ending() {
    use crate::win::user32::menu::edit::{Ending, ending};
    let (system, submenu, bar): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    match ending(system, submenu, bar) {
        Ok(ended) => assert!(!system && !submenu && (ended == Ending::KeepsRow) == bar),
        Err(_) => assert!(system || submenu),
    }
}
