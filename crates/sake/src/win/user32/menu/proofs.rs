//! メニューのハンドル (`minted`) と、ModifyMenuA が取り替えた後の行き先 (`replaced`) の性質。Windows 実機との照合は guest/menuedit.c の縦断試験。

use super::{Target, linked, minted, replaced};


fn any_target() -> Target {
    match kani::any::<u8>() % 4 {
        0 => Target::Command(kani::any()),
        1 => Target::Separator(kani::any()),
        2 => Target::Linked { id: kani::any(), sub: kani::any(), separator: kani::any() },
        _ => Target::Popup(kani::any()),
    }
}

/// サブメニューの項目はいつまでもサブメニューの項目で、壊すのは別のサブメニューに替えたときの前のサブメニューだけ。
/// 残る行き先と壊すサブメニューは決して同じにならない。
#[kani::proof]
#[kani::unwind(1)]
fn modified_menu_targets() {
    let (before, after) = (any_target(), any_target());
    let (target, dropped) = replaced(before, after);
    assert_eq!(target, if before.submenu().is_some() && after.submenu().is_none() { before } else { after });
    if let Some(sub) = dropped {
        assert_eq!(before.submenu(), Some(sub));
        assert!(target.submenu() != before.submenu());
    } else if before.submenu().is_some() {
        assert_eq!(target.submenu(), before.submenu());
    }
}

/// サブメニューをつないだ項目のサブメニューは渡したもので、外れた前のサブメニューだけを壊す。つないで外せば元の項目に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn linked_menu_targets() {
    let before = any_target();
    let sub: Option<u32> = kani::any();
    let Some((target, dropped)) = linked(before, sub) else {
        assert!(matches!(before, Target::Popup(_)));
        return;
    };
    assert_eq!(target.submenu(), sub);
    assert_eq!(dropped, before.submenu().filter(|&old| sub != Some(old)));
    let plain = linked(target, None).map(|(plain, _)| plain);
    match before {
        Target::Command(_) | Target::Separator(_) => assert_eq!(plain, Some(before)),
        Target::Linked { id, separator, .. } => assert_eq!(plain, Some(if separator { Target::Separator(id) } else { Target::Command(id) })),
        Target::Popup(_) => assert!(false),
    }
}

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

/// 全ての欄で足す項目の形: 任意の種類・状態で、測った種類と状態だけを受け、印は状態のビットのまま。
#[kani::proof]
#[kani::unwind(1)]
fn user_full_menu_item_shape() {
    use crate::win::user32::menu::insert::{Shape, full_shape};
    let (kind, state, popup): (u32, u32, bool) = (kani::any(), kani::any(), kani::any());
    let separator = kind == 0x800 && state == 0 && !popup;
    let named = (kind == 0 || kind == 0x200) && (state <= 3 || state == 8);
    match full_shape(kind, state, popup) {
        Ok(Shape::FullSeparator) => assert!(separator),
        Ok(Shape::Full(marks)) => {
            assert!(named && marks.radio == (kind == 0x200));
            assert_eq!(u32::from(marks.grayed) | u32::from(marks.disabled) << 1 | u32::from(marks.checked) << 3, state);
        }
        Ok(Shape::Text { .. } | Shape::Separator) => panic!("全ての欄の形でない"),
        Err(_) => assert!(!separator && !named),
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

/// RemoveMenu の外す項目: 任意の旗・位置・項目の数で、MF_BYPOSITION の他は拒み、答える番号は渡した位置のままで項目の数より小さい。
#[kani::proof]
#[kani::unwind(1)]
fn user_removed_menu_index() {
    use crate::win::user32::menu::system::removed_index;
    let (flags, item): (u32, u32) = (kani::any(), kani::any());
    let count: usize = kani::any();
    match removed_index(flags, item, count) {
        Ok(Some(index)) => assert!(flags == 0x400 && index == item as usize && index < count),
        Ok(None) => assert!(flags == 0x400 && item as usize >= count),
        Err(_) => assert!(flags != 0x400),
    }
}
