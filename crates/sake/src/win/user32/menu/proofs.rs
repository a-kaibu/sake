//! メニューのハンドル (`minted`) と DestroyMenu の壊し方 (`ending`) の性質。Windows 実機との照合は guest/menuedit.c・formbar.c の縦断試験。

use super::minted;

/// 新しいハンドルは 0 でなく、次に返すハンドルは必ず前のものより大きい (控えが 0 に戻って初めから返し直すこともない)。
#[kani::proof]
#[kani::unwind(1)]
fn menu_handles_never_repeat() {
    let Some((handle, next)) = minted(kani::any()) else { return };
    assert!(handle != 0);
    assert!(next > handle);
    if let Some((following, _)) = minted(next) {
        assert!(following > handle);
    }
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
