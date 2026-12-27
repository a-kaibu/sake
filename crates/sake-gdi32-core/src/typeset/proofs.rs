//! 並べた文字列の純な関数の証明。

use super::{Spacing, spaced};

/// 任意の幅と間隔で、進みは和が正なら和、他は幅のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_spaced_advance() {
    let (width, extra): (i32, i32) = (kani::any(), kani::any());
    let (width, extra) = (i64::from(width), i64::from(extra));
    let step = spaced(Spacing { width, extra });
    assert!(step == if width + extra > 0 { width + extra } else { width });
}
