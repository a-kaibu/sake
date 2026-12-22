//! 入力文脈の状態の変化の知らせ (`notices`) の性質。Windows 実機との照合は guest/imewnd.c の縦断試験。

use super::{Status, notices};

/// 変わった欄だけを、開け閉め・変換の方式・文の方式の決まった番号で知らせる。任意の二つの状態。
#[kani::proof]
#[kani::unwind(1)]
fn imm_status_notices() {
    let before = Status { open: kani::any(), conversion: kani::any(), sentence: kani::any() };
    let after = Status { open: kani::any(), conversion: kani::any(), sentence: kani::any() };
    let [open, conversion, sentence] = notices(before, after);
    assert!(open == if before.open == after.open { None } else { Some(8) });
    assert!(conversion == if before.conversion == after.conversion { None } else { Some(6) });
    assert!(sentence == if before.sentence == after.sentence { None } else { Some(7) });
    assert_eq!(before == after, open.is_none() && conversion.is_none() && sentence.is_none());
}
