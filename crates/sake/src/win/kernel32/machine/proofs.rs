//! 機械の名前の入れ物の答え (`answer`) の性質。Windows 実機との照合は guest/wideenv.c の縦断試験。

use super::{NAME_LEN, answer};

/// 全ての大きさで、名前と終わりの 0 が収まるときだけ書き、伝えた要る大きさで呼び直せば収まる。
#[kani::proof]
#[kani::unwind(1)]
fn computer_name_answer() {
    let size: u32 = kani::any();
    let (fits, told) = answer(size);
    assert_eq!(fits, size >= NAME_LEN + 1);
    if fits {
        assert_eq!(told, NAME_LEN);
    } else {
        assert!(answer(told).0);
    }
}
