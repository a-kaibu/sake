//! ポップアップと重なるウィンドウの様式の証明。

use sake_geom::Size;
use sake_user32_core::template::Styles;
use crate::cases::User32Case;

/// WS_VISIBLE で作るポップアップは、WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が題名の欄・システムメニュー・最小化の
/// ボタンちょうどで大きさ 0 のもの (持ち主無し) と、WS_BORDER ちょうどで幅 0 か WS_DLGFRAME ちょうどのもの (持ち主あり) だけが測った形。
#[kani::proof]
#[kani::unwind(1)]
fn user_visible_popup() {
    let style: u32 = kani::any();
    let size = Size::<u32> { width: kani::any(), height: kani::any() };
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    let expected = if body == 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 && size == (Size { width: 0, height: 0 }) {
        Some(crate::frame::VisiblePopup::Unowned)
    } else if body == 0x0080_0000 && size.width == 0 || body == 0x0040_0000 {
        Some(crate::frame::VisiblePopup::Owned)
    } else {
        None
    };
    assert_eq!(crate::frame::visible_popup(style, size), expected);
}

/// ポップアップの様式は、枠の無いもの (拡張の様式は WS_EX_LAYERED の他が 0 か WS_EX_TOPMOST か WS_EX_TOOLWINDOW)、ダイアログの枠だけ (拡張の様式は 0 か WS_EX_WINDOWEDGE)、題名の欄だけ、それにシステムメニュー、
/// それに最小化のボタン (ここまでの三つは WS_EX_DLGMODALFRAME も、最後のものは WS_EX_APPWINDOW も)、それに最大化のボタンと大きさを変える枠を
/// 足したものだけを受ける。道具のウィンドウ (WS_EX_TOOLWINDOW) は題名の欄のあるものと、大きさを変える枠だけのものも受ける。大きさを変える枠のある道具のウィンドウは WS_EX_CONTROLPARENT も受ける。題名の欄があれば WS_EX_WINDOWEDGE を足し、大きさを変える枠があるときだけ WM_GETMINMAXINFO を送る。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_frame() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    let full = body & !(0x0001_0000 | 0x0004_0000) == 0x00CA_0000;
    let tool = ex_style & !0x100 == 0x80;
    let thick_tool = body == 0x0004_0000 && tool;
    let resizable = body & !0x0001_0000 == 0x00CC_0000;
    let known = body == 0 || body == 0x0040_0000 || body == 0x0080_0000 || body == 0x00C0_0000 || body == 0x00C8_0000 || full || resizable || thick_tool;
    let modal = body & 0x0005_0000 == 0;
    let grouped = resizable && ex_style & !0x100 == 0x1_0080;
    let accepted = if body == 0 { matches!(ex_style & !0x8_0000, 0 | 8 | 0x80) } else if body == 0x0080_0000 { ex_style == 0 } else if body == 0x0040_0000 { ex_style & !0x100 == 0 } else { ex_style & !0x100 == 0 || tool || grouped || modal && ex_style & !0x100 == 1 || body == 0x00CA_0000 && ex_style == 0x0004_0000 };
    match crate::frame::popup_frame(style, ex_style) {
        Ok((edges, min_max)) => {
            assert!(known && accepted);
            assert_eq!(edges, if body == 0 || body == 0x0080_0000 { ex_style } else { ex_style | 0x100 });
            assert_eq!(min_max, body & 0x0004_0000 != 0);
        }
        Err(case) => {
            assert!(!known || !accepted);
            assert_eq!(case == crate::cases::User32Case::ExtendedStyle, known);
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
    assert_eq!(crate::frame::modal_window(Styles { style, ex_style }), caption && (ex_style == 1 || ex_style == 0x101));
}

/// 重なるウィンドウの様式は、下の語を残す。上の語が 0 か WS_DLGFRAME だけなら題名の欄 (WS_CAPTION) を足し、題名の欄のある測った様式はそのまま、他は受けない。
#[kani::proof]
#[kani::unwind(1)]
fn user_overlapped_style() {
    let style: u32 = kani::any();
    let measured = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000 | 0x0001_0000 | 0x0004_0000 | 0x0400_0000 | 0x0200_0000 | 0xFFFF;
    let bare = style & !0xFFFF == 0 || style & !0xFFFF == 0x0040_0000;
    match crate::frame::overlapped_style(style) {
        Some(kept) if bare => assert_eq!(kept, 0x00C0_0000 | style & 0xFFFF),
        Some(kept) => {
            assert_eq!(kept, style);
            assert_eq!(style & !measured, 0);
            assert_eq!(style & 0x00C0_0000, 0x00C0_0000);
        }
        None => assert!(!bare && (style & !measured != 0 || style & 0x00C0_0000 != 0x00C0_0000)),
    }
}
