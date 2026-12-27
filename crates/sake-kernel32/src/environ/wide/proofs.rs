//! GetEnvironmentVariableW の書くものと返す値 (`answer`) の性質。Windows 実機との照合は guest/wideenv.c の縦断試験。

use crate::environ::wide::Written;
use crate::environ::wide::answer;

/// 全ての長さと大きさで、入れ物を超えて書かず、収まるときだけ値を書き、返す値から収まったかが分かる。
#[kani::proof]
#[kani::unwind(1)]
fn environ_wide_answer() {
    let whole: u32 = kani::any();
    let size: u32 = kani::any();
    kani::assume(whole > 0);
    let (written, returned) = answer(whole, size);
    match written {
        Written::Value => assert!(whole <= size && returned == whole - 1 && returned < size),
        Written::Empty => assert!(size > 0 && whole > size && returned == whole),
        Written::Nothing => assert!(size == 0 && returned == whole),
    }
}
