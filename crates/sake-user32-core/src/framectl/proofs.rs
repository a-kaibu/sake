//! DrawFrameControl の状態の読み方の証明。Windows 実機との照合は guest/drawframe.c の縦断試験。

use super::{Asked, DFC_BUTTON, DFC_CAPTION, DFC_MENU, DFC_SCROLL, FLAT_STATE, Kind, MONO_STATE, read};

/// 扱うのは押しボタン・チェックボックス・ラジオボタン・矢印・つまみ・メニューの印・キャプションのボタンだけで、FLAT と MONO の両方は扱わず、ADJUSTRECT は状態の旗のとおり。任意の種類と状態。
#[kani::proof]
#[kani::unwind(13)]
fn user_frame_control_states() {
    let asked = Asked { kind: kani::any(), state: kani::any() };
    if let Some(control) = read(asked) {
        assert!(asked.kind == DFC_BUTTON || asked.kind == DFC_SCROLL || asked.kind == DFC_MENU || asked.kind == DFC_CAPTION);
        assert!(control.clears_error() == (asked.kind == DFC_SCROLL || asked.kind == DFC_MENU || asked.kind == DFC_CAPTION || matches!(control.kind, Kind::Check { .. } | Kind::Radio)));
        assert!(asked.state & (FLAT_STATE | MONO_STATE) != (FLAT_STATE | MONO_STATE));
        assert!(control.adjusts() == (asked.state & 0x2000 != 0));
    }
}
