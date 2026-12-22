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
