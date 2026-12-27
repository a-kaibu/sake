//! 番号の読み方の証明。Windows 実機との照合は guest/procthr.c の縦断試験。

use crate::identity::numbered;

/// 全ての番号で、答えは 4 の倍数で、渡した番号を超えず、4 以上離れない。
#[kani::proof]
#[kani::unwind(1)]
fn ids_are_multiples_of_four() {
    let id: u32 = kani::any();
    let found = numbered(id);
    assert!(found % 4 == 0 && found <= id && id - found < 4);
}
