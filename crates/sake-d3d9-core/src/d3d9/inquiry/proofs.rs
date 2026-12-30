//! SetDialogBoxMode の答えの証明。

use super::dialog_answer;

/// 場面の中だけ断る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_dialog_answers() {
    let scene: bool = kani::any();
    assert_eq!(dialog_answer(scene), if scene { 0x8876_086C } else { 0 });
}
