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

/// ポップアップの様式は、枠の無いもの (拡張の様式は 0 か WS_EX_TOOLWINDOW) と、題名の欄だけのもの (システムメニューはあっても
/// なくても) と、題名の欄・システムメニュー・最小化のボタンに最大化のボタンと大きさを変える枠を足したもの (拡張の様式は 0、
/// 足さないものだけ WS_EX_APPWINDOW も) だけを受け、題名の欄があれば渡した拡張の様式に WS_EX_WINDOWEDGE を足し、大きさを変える枠が
/// あるときだけ WM_GETMINMAXINFO を送る。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_frame() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    let plain = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000;
    let captioned = body & !(0x0001_0000 | 0x0004_0000) == plain || body & !0x0008_0000 == 0x00C0_0000;
    let measured = ex_style == 0 || (body == 0 && ex_style == 0x80) || (body == plain && ex_style == 0x0004_0000);
    match crate::win::user32::frame::popup_frame(style, ex_style) {
        Ok((kept, min_max)) => {
            assert!(measured && (body == 0 || captioned));
            assert_eq!(kept, if captioned { ex_style | 0x100 } else { ex_style });
            assert_eq!(min_max, captioned && body & 0x0004_0000 != 0);
        }
        Err(User32Case::ExtendedStyle) => assert!(!measured),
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
