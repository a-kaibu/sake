//! 生の入力のハンドルの性質。Windows 実機との照合は guest/rawmsg.c の縦断試験。

use super::handle;

/// 全ての番号で: ハンドルは 0 でなく、下の 31 ビットの違う番号のハンドルは違う。
#[kani::proof]
#[kani::unwind(1)]
fn raw_handles() {
    let (one, two): (u64, u64) = (kani::any(), kani::any());
    assert!(handle(one) != 0);
    if one & 0x7FFF_FFFF != two & 0x7FFF_FFFF {
        assert!(handle(one) != handle(two));
    }
}
