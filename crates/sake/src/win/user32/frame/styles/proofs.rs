//! ポップアップと重なるウィンドウの様式の証明。

use crate::win::cases::User32Case;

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

/// ポップアップの様式は、枠の無いもの (拡張の様式は 0 か WS_EX_TOOLWINDOW) と、題名の欄・システムメニュー・最小化のボタンに
/// 最大化のボタンと大きさを変える枠を足したもの (拡張の様式は 0) だけを受け、題名の欄があれば WS_EX_WINDOWEDGE、大きさを
/// 変える枠があるときだけ WM_GETMINMAXINFO を送る。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_frame() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    let captioned = body & !(0x0001_0000 | 0x0004_0000) == 0x00C0_0000 | 0x0008_0000 | 0x0002_0000;
    match crate::win::user32::frame::popup_frame(style, ex_style) {
        Ok((0x100, thick)) => {
            assert!(captioned && ex_style == 0);
            assert_eq!(thick, body & 0x0004_0000 != 0);
        }
        Ok((kept, min_max)) => {
            assert!(body == 0 && !min_max && kept == ex_style);
            assert!(kept == 0 || kept == 0x80);
        }
        Err(User32Case::ExtendedStyle) => assert!(ex_style != 0 && (body != 0 || ex_style != 0x80)),
        Err(case) => assert!(case == User32Case::OtherThanHiddenPopup && ex_style == 0 && body != 0 && !captioned),
    }
}

/// 重なるウィンドウの様式は、様式 0 か WS_DLGFRAME だけなら題名の欄 (WS_CAPTION) を足し、題名の欄のある測った様式はそのまま、他は受けない。
#[kani::proof]
#[kani::unwind(1)]
fn user_overlapped_style() {
    let style: u32 = kani::any();
    let measured = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0001_0000 | 0x0004_0000 | 0x0400_0000 | 0x0200_0000;
    match crate::win::user32::frame::overlapped_style(style) {
        Some(0x00C0_0000) if style == 0 || style == 0x0040_0000 => {}
        Some(kept) => {
            assert_eq!(kept, style);
            assert_eq!(style & !measured, 0);
            assert_eq!(style & 0x00C0_0000, 0x00C0_0000);
        }
        None => assert!(style != 0 && style != 0x0040_0000 && (style & !measured != 0 || style & 0x00C0_0000 != 0x00C0_0000)),
    }
}
