//! 論理的な色空間の証明。

use super::{ICM_NOT_ENABLED, checked, selected_error};
use crate::win::error::WinError;

/// LOGCOLORSPACE の見出し: 任意の 17 語で、受けるのは測った署名・版・大きさ・種類・意図のときだけで、残りの語は変わらない。
#[kani::proof]
#[kani::unwind(18)]
fn gdi_color_space_head() {
    let head: [u32; 17] = kani::any();
    let length: u32 = kani::any();
    let space = checked(head, length);
    let kind = head[3] == 0 || head[3] == 0x7352_4742 || head[3] == 0x5769_6E20;
    let intent = head[4] == 1 || head[4] == 2 || head[4] == 4 || head[4] == 8;
    assert_eq!(space.is_some(), head[0] == 0x5053_4F43 && head[1] == 0x400 && head[2] == length && kind && intent);
    if let Some(space) = space {
        assert_eq!((space.kind, space.intent), (head[3], head[4]));
        assert_eq!(space.profiled(), head[3] != 0);
        let at: usize = kani::any();
        kani::assume(at < 12);
        assert_eq!(space.shape[at], head[5 + at]);
    }
}

/// SetColorSpace の最後のエラー: 同じ色空間なら変えず、色の管理が OFF で標準でない色空間のときだけ ERROR_ICM_NOT_ENABLED。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_color_space_selected() {
    let (same, managed, standard): (bool, bool, bool) = kani::any();
    let error = selected_error(same, managed, standard);
    assert_eq!(error.is_none(), same);
    assert_eq!(error == Some(ICM_NOT_ENABLED), !same && !managed && !standard);
    assert_eq!(error == Some(WinError::SUCCESS), !same && (managed || standard));
}
