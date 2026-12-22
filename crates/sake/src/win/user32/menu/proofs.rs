//! メニューのハンドル (`minted`) と、ModifyMenuA が取り替えた後の行き先 (`replaced`) の性質。Windows 実機との照合は guest/menuedit.c の縦断試験。

use super::{Target, minted, replaced};

fn any_target() -> Target {
    match kani::any::<u8>() % 3 {
        0 => Target::Command(kani::any()),
        1 => Target::Separator(kani::any()),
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
    match (before, after) {
        (Target::Popup(_), Target::Command(_) | Target::Separator(_)) => assert_eq!(target, before),
        (Target::Popup(_) | Target::Command(_) | Target::Separator(_), _) => assert_eq!(target, after),
    }
    if let Some(sub) = dropped {
        assert_eq!(before, Target::Popup(sub));
        assert!(target != before);
    } else if let Target::Popup(_) = before {
        assert_eq!(target, before);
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
