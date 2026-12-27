//! GetWindowInfo の枠の幅と、クラスの名前の写し方の証明。Windows 実機との照合は guest/wininfo.c と guest/infostyle.c の縦断試験。

use sake_user32_core::template::Styles;
use super::{borders, fitted};
use crate::frame::{FrameEra, insets};

/// 枠の幅は 8 を超えず、縁 (WS_EX_CLIENTEDGE) を含まない。最上位のウィンドウの持つ様式 (枠のある様式だけに WS_EX_WINDOWEDGE が付く) では、
/// AdjustWindowRectEx の、縁を除いた枠の幅と等しく、縁は WS_EX_CLIENTEDGE のときだけ 2。任意の様式と拡張の様式と、二つの枠の太さ。
#[kani::proof]
#[kani::unwind(1)]
fn user_info_borders() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let era = if kani::any() { FrameEra::Thin } else { FrameEra::Padded };
    let border = borders(era, style, ex_style);
    assert!(border <= 8);
    assert_eq!(border, borders(era, style, ex_style ^ 0x200));
    let raised = style & 0x00C0_0000 >= 0x0040_0000 && style & 0x00C0_0000 != 0x0080_0000 || style & 0x0004_0000 != 0;
    let ex_style = if raised { 0x100 } else { 0 } | (ex_style & 0x200);
    if let Ok(insets) = insets("GetWindowInfo", era, Styles { style, ex_style }, false) {
        let edge = if ex_style & 0x200 == 0 { 0 } else { 2 };
        assert_eq!(insets.border.cast_unsigned(), borders(era, style, ex_style));
        assert_eq!(insets.edge, edge);
    }
}

/// 写す名前は、終わりの 0 と合わせて入れ物に収まる一番長い前の部分。任意の大きさと三文字までの名前。
#[kani::proof]
#[kani::unwind(5)]
fn user_real_class_fits() {
    let name: [u8; 3] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= name.len());
    let size: u32 = kani::any();
    match fitted(&name[..length], size) {
        None => assert!(size < 2),
        Some(fit) => {
            assert!(size >= 2);
            assert_eq!(fit.len(), length.min(size as usize - 1));
            assert_eq!(fit, &name[..fit.len()]);
        }
    }
}
