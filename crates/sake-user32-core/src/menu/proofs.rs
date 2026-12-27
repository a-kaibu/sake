//! メニューのハンドル (`minted`) と DestroyMenu の壊し方と印の絵の大きさの性質。

use super::calls::edit::{Ending, Held, MARK_SIZE, ending};
use super::handle::minted;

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

/// DestroyMenu の壊し方: システムメニューかサブメニューならいつも拒み、他はウィンドウのメニューのときだけ行を残す。三つの真偽の全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_destroyed_menu_ending() {
    let held = Held { system: kani::any(), submenu: kani::any(), bar: kani::any() };
    match ending(held) {
        Ok(ended) => assert!(!held.system && !held.submenu && (ended == Ending::KeepsRow) == held.bar),
        Err(_) => assert!(held.system || held.submenu),
    }
}

/// 印の絵の大きさの答えは、下位の語が幅の 15、上位の語が高さの 15。
#[kani::proof]
#[kani::unwind(1)]
fn user_menu_mark_size() {
    assert_eq!((MARK_SIZE & 0xFFFF, MARK_SIZE >> 16), (15, 15));
}
