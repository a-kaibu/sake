//! 組を前へ出す旗の Kani の検証。

use super::group_flags;

/// 前へ出すもの自身は 3、組の他のものは 0x13。
#[kani::proof]
#[kani::unwind(1)]
fn user_group_flags() {
    let target: bool = kani::any();
    assert_eq!(group_flags(target), if target { 0x0003 } else { 0x0013 });
}
