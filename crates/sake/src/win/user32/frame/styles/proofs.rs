//! ポップアップと重なるウィンドウの様式の証明。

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

/// ポップアップの様式は、枠の無いものと、題名の欄・システムメニュー・最小化のボタンに最大化のボタンと大きさを変える枠を
/// 足したものだけを受け、題名の欄があれば WS_EX_WINDOWEDGE、大きさを変える枠があるときだけ WM_GETMINMAXINFO を送る。渡せる拡張の
/// 様式は 0 と、題名の欄・システムメニュー・最小化のボタンだけのポップアップの WS_EX_APPWINDOW で、渡したまま残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_frame() {
    let style: u32 = kani::any();
    let body = style & !(0x8000_0000 | 0x0200_0000 | 0x0400_0000);
    match crate::win::user32::frame::popup_frame(style) {
        Some((0, false)) => assert_eq!(body, 0),
        Some((0x100, thick)) => {
            assert_eq!(body & !(0x0001_0000 | 0x0004_0000), 0x00C0_0000 | 0x0008_0000 | 0x0002_0000);
            assert_eq!(thick, body & 0x0004_0000 != 0);
        }
        Some(_) => panic!("測っていない拡張の様式"),
        None => assert!(body != 0 && body & !(0x0001_0000 | 0x0004_0000) != 0x00C0_0000 | 0x0008_0000 | 0x0002_0000),
    }
    let ex_style: u32 = kani::any();
    let measured = ex_style == 0 || (ex_style == 0x0004_0000 && body == 0x00C0_0000 | 0x0008_0000 | 0x0002_0000);
    assert_eq!(crate::win::user32::frame::popup_ex(style, ex_style), measured.then_some(ex_style));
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
