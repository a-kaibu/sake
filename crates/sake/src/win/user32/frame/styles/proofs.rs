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

/// ポップアップの様式は、枠の無いもの (拡張の様式は 0 か WS_EX_TOPMOST か WS_EX_TOOLWINDOW)、題名の欄だけ、それにシステムメニュー、
/// それに最小化のボタン (ここまでの三つは WS_EX_DLGMODALFRAME も、最後のものは WS_EX_APPWINDOW も)、それに最大化のボタンと大きさを変える枠を
/// 足したものだけを受け、題名の欄があれば WS_EX_WINDOWEDGE を足し、大きさを変える枠があるときだけ WM_GETMINMAXINFO を送る。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_frame() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    let full = body & !(0x0001_0000 | 0x0004_0000) == 0x00CA_0000;
    let known = body == 0 || body == 0x00C0_0000 || body == 0x00C8_0000 || full;
    let modal = body & 0x0005_0000 == 0;
    let accepted = if body == 0 { ex_style & !8 == 0 || ex_style == 0x80 } else { ex_style & !0x100 == 0 || modal && ex_style & !0x100 == 1 || body == 0x00CA_0000 && ex_style == 0x0004_0000 };
    match crate::win::user32::frame::popup_frame(style, ex_style) {
        Ok((edges, min_max)) => {
            assert!(known && accepted);
            assert_eq!(edges, if body == 0 { ex_style } else { ex_style | 0x100 });
            assert_eq!(min_max, body & 0x0004_0000 != 0);
        }
        Err(case) => {
            assert!(!known || !accepted);
            assert_eq!(case == crate::win::cases::User32Case::ExtendedStyle, known);
        }
    }
}

/// ダイアログの枠のウィンドウは、題名の欄があって最大化のボタンも大きさを変える枠も無く、拡張の様式が WS_EX_DLGMODALFRAME と
/// WS_EX_WINDOWEDGE だけのもの。
#[kani::proof]
#[kani::unwind(1)]
fn user_modal_window() {
    let style: u32 = kani::any();
    let ex_style: u32 = kani::any();
    let caption = style & 0x00C0_0000 == 0x00C0_0000 && style & 0x0005_0000 == 0;
    assert_eq!(crate::win::user32::frame::modal_window(style, ex_style), caption && (ex_style == 1 || ex_style == 0x101));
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
