//! 何もしない平らなスクロールバーの関数の答え。manifest の読み方は試験 manifests_name_the_common_controls と guest/flatsb.c の縦断試験。

use super::Idle;

/// 版 6 でだけ答え、InitializeFlatSB は TRUE、FlatSB_SetScrollProp は 0。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn comctl_flat_idle() {
    let version6: bool = kani::any();
    assert_eq!(Idle::Initialize.answer(version6), if version6 { Some(1) } else { None });
    assert_eq!(Idle::SetProp.answer(version6), if version6 { Some(0) } else { None });
}
