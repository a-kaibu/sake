//! 状態の変わりと WM_IME_NOTIFY の番号 (`notices`) の性質。日本語版 Windows 実機との照合は guest/imestatus.c の縦断試験。

use super::{IMN_SETCONVERSIONMODE, IMN_SETOPENSTATUS, IMN_SETSENTENCEMODE, Status, notices};

/// 変わった値だけを、開閉・変換の状態・文の状態の順に知らせる。
#[kani::proof]
#[kani::unwind(1)]
fn imm_status_notices() {
    let before = Status { open: kani::any(), conversion: kani::any(), sentence: kani::any() };
    let after = Status { open: kani::any(), conversion: kani::any(), sentence: kani::any() };
    let [open, conversion, sentence] = notices(before, after);
    assert_eq!(open, (before.open != after.open).then_some(IMN_SETOPENSTATUS));
    assert_eq!(conversion, (before.conversion != after.conversion).then_some(IMN_SETCONVERSIONMODE));
    assert_eq!(sentence, (before.sentence != after.sentence).then_some(IMN_SETSENTENCEMODE));
}
