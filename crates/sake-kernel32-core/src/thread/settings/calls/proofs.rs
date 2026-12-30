//! 覚えて答える設定の値の決まりの証明。Windows 実機との照合は guest/procthr.c の縦断試験。

use super::{NO_ALIGNMENT_FAULT, combined};

/// 全ての前の値と渡した値で、新しいエラーモードは渡したビットを全て含み、他に加わるのは降りないビットだけ。二度目の同じ値では変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn process_error_modes() {
    let before: u32 = kani::any();
    let asked: u32 = kani::any();
    let after = combined(before, asked);
    assert!(after & asked == asked);
    assert!(after & !asked == before & !asked & NO_ALIGNMENT_FAULT);
    assert!(combined(after, asked) == after);
}
