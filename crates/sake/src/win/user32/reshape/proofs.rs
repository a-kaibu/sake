//! 見えるウィンドウを動かせると測った形の、任意の様式と印についての性質。

use super::{around_case, style_case};
use crate::win::cases::User32Case;

/// 前面で活性の、題名の欄がありポップアップでも子でもなくスクロールバーもメニューも無い様式だけを受ける。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_reshape_style_case() {
    let (foreground, style, menu): (bool, u32, bool) = (kani::any(), kani::any(), kani::any());
    let captioned = style & 0x00C0_0000 == 0x00C0_0000;
    let plain = style & 0xC030_0000 == 0;
    match style_case(foreground, style, menu) {
        Ok(()) => assert!(foreground && captioned && plain && !menu),
        Err(User32Case::ReshapeInactive) => assert!(!foreground),
        Err(case) => assert!(case == User32Case::ReshapeOtherStyle && foreground && !(captioned && plain && !menu)),
    }
}

/// 子が無く、アイコンを尋ね終え、他の見えるウィンドウに重ならないものだけを受ける。全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn user_reshape_around_case() {
    let (children, asked, covers): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    assert_eq!(around_case(children, asked, covers).is_ok(), !children && asked && !covers);
}
