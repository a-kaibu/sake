//! WM_UAHINITMENU の答え の性質。Windows 実機との照合は guest/menuedit.c・formbar.c の縦断試験。

/// WM_UAHINITMENU の既定の処理の答えは、題名の欄 (WS_CAPTION の両方のビット) があってメニューが生きていれば 1、他は 0。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_menu_init_answer() {
    use crate::menu::init::answer;
    let style: u32 = kani::any();
    let captioned = style & 0x0080_0000 != 0 && style & 0x0040_0000 != 0;
    let alive: bool = kani::any();
    assert_eq!(answer(style, alive), u32::from(captioned && alive));
}
