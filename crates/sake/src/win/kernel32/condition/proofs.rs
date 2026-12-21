//! InitializeConditionVariable が書く値 (`idle_condition`) の性質。ゲストのメモリへの書き込みと Windows 実機との
//! 照合は guest/sysmisc.c の縦断試験。

use super::idle_condition;

#[kani::proof]
#[kani::unwind(1)]
fn condition_variable_init() {
    // 待つスレッドの列の指し先 (下位のビットは印) が全て 0。
    assert_eq!(u32::from_le_bytes(idle_condition()), 0);
}
