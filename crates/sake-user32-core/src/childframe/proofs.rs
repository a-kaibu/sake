//! 子の枠の幅の証明。

use super::insets;
use crate::cases::User32Case;
use crate::insets::Insets;
use crate::template::Styles;

/// 枠の幅は WS_BORDER と WS_EX_CLIENTEDGE だけで決まり、測った様式の外は拒む。任意の様式。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_insets() {
    let (style, ex_style): (u32, u32) = (kani::any(), kani::any());
    let measured = style & 0xE14C_0000 == 0x4000_0000 && (style & 0x0080_0000 == 0 || ex_style & 0x200 == 0) && (style & 0x1000_0000 == 0 || style & 0x0030_0000 == 0) && ex_style & 0xFFFC_FD5B == 0;
    let captioned = style & 0x40CC_0000 == 0x40CC_0000 && style & !0x56EC_FFFF == 0 && ex_style & !0x100 == 0;
    match insets(Styles { style, ex_style }) {
        Ok(Insets { border: 8, top: 31, edge: 0 }) if captioned => {}
        Ok(Insets { border, top, edge }) => {
            assert!(measured && !captioned);
            let framed = if style & 0x0080_0000 == 0 { 0 } else { 1 };
            assert_eq!((border, top), (framed, framed));
            assert_eq!(edge, if ex_style & 0x200 == 0 { 0 } else { 2 } + if ex_style & 0x2_0000 == 0 { 0 } else { 1 });
        }
        Err(case) => {
            assert!(!measured && !captioned);
            assert!(matches!(case, User32Case::ChildStyle));
        }
    }
}
