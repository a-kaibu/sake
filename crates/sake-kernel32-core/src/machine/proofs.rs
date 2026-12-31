//! 機械の名前の入れ物の答え (`fitting`) の性質。Windows 実機との照合は guest/wideenv.c の縦断試験。

use super::{NAME_LEN, fitting};

/// 全ての大きさで、名前と終わりの 0 が収まるときだけ書き、伝えた要る大きさで呼び直せば収まる。
#[kani::proof]
#[kani::unwind(1)]
fn computer_name_answer() {
    let size: u32 = kani::any();
    let (fits, told) = fitting(size);
    assert_eq!(fits, size >= NAME_LEN + 1);
    if fits {
        assert_eq!(told, NAME_LEN);
    } else {
        assert!(fitting(told).0);
    }
}
