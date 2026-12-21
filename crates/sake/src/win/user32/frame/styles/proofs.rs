//! 見えるポップアップの様式の証明。

/// WS_VISIBLE で作るポップアップは、WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が題名の欄・システムメニュー・最小化の
/// ボタンちょうどで大きさ 0 のときだけ測った形。
#[kani::proof]
#[kani::unwind(1)]
fn user_visible_popup_measured() {
    let style: u32 = kani::any();
    let size: (u32, u32) = (kani::any(), kani::any());
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    let measured = crate::win::user32::frame::visible_popup_measured(style, size);
    assert_eq!(measured, body == 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 && size == (0, 0));
}
