//! CloseHandle が何もせずに TRUE を返す疑似ハンドル (`current_pseudo`) の性質。表のハンドルを閉じることと Windows
//! 実機との照合は guest/headless.c・guest/sysmisc.c の縦断試験。

use crate::close::current_pseudo;

/// 範囲: CloseHandle が何もしない疑似ハンドルは 0xFFFFFFFF と 0xFFFFFFFE だけ。
#[kani::proof]
#[kani::unwind(1)]
fn close_pseudo_handles() {
    let handle: u32 = kani::any();
    assert_eq!(current_pseudo(handle), handle >= 0xFFFF_FFFE);
}
