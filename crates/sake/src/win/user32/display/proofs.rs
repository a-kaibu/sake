//! 画面の設定の番号の種類。

use super::{BARE_FIELDS, CURRENT_FIELDS, MODE_FIELDS, mode, setting};

/// 全ての番号について、設定の有無と欄の種類が番号の種類で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn display_setting_kinds() {
    let index: u32 = kani::any();
    let found = setting(index);
    match index {
        0xFFFF_FFFE | 0xFFFF_FFFF => assert!(found.is_some_and(|found| found.fields == CURRENT_FIELDS && found.bits == 32 && found.size == (1024, 768))),
        0xFFFF_FFFD => assert!(found.is_some_and(|found| found.fields == BARE_FIELDS && found.bits == 0 && found.size == (1024, 768))),
        _ => {
            assert_eq!(found.is_some(), index < 39);
            assert_eq!(found.map(|found| (found.bits, found.size)), mode(index));
            assert!(found.is_none_or(|found| found.fields == MODE_FIELDS));
        }
    }
}
