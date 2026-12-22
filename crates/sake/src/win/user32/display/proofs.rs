//! 画面の設定の番号の種類。

use super::{BARE_FIELDS, CURRENT_FIELDS, MODE_FIELDS, mode, setting};

/// 全ての番号と画面の組について、設定の有無と欄の種類が番号の種類で決まる。今の設定は今の画面、登録の設定は始めの画面。
#[kani::proof]
#[kani::unwind(1)]
fn user_display_settings() {
    let index: u32 = kani::any();
    let any = || if kani::any() { crate::run::Screen::Xga } else { crate::run::Screen::Hd };
    let screens = [any(), any()];
    let size = |screen: crate::run::Screen| (screen.size().0 as u32, screen.size().1 as u32);
    let found = setting(index, screens);
    match index {
        0xFFFF_FFFF => assert!(found.is_some_and(|found| found.fields == CURRENT_FIELDS && found.bits == 32 && found.size == size(screens[0]))),
        0xFFFF_FFFE => assert!(found.is_some_and(|found| found.fields == CURRENT_FIELDS && found.bits == 32 && found.size == size(screens[1]))),
        0xFFFF_FFFD => assert!(found.is_some_and(|found| found.fields == BARE_FIELDS && found.bits == 0 && found.size == size(screens[0]))),
        _ => {
            assert_eq!(found.is_some(), index < 39);
            assert_eq!(found.map(|found| (found.bits, found.size)), mode(index));
            assert!(found.is_none_or(|found| found.fields == MODE_FIELDS));
        }
    }
}
