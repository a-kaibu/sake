//! GetSysColor の番号の性質。

use super::{SYSTEM_COLORS, known};

/// 任意の番号: 表の長さより小さい番号だけがそのまま通る。
#[kani::proof]
#[kani::unwind(1)]
fn user_system_color_index() {
    let index: u32 = kani::any();
    assert_eq!(known(index).map(u32::from), if index < SYSTEM_COLORS.len() as u32 { Some(index) } else { None });
}
