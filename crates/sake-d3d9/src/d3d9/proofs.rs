//! Direct3D 9 の規則の証明: 装置の設定の語、版の番号。Windows 実機との照合は
//! guest/d3d9init.c・d3d9caps.c・d3d9pure.c の縦断試験。

use super::device::dialog_answer;

/// 場面の中だけ断る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_dialog_answers() {
    let scene: bool = kani::any();
    assert_eq!(dialog_answer(scene), if scene { 0x8876_086C } else { 0 });
}
