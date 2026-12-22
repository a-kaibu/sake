//! クラスのブラシの意味 (`class_brush`) の性質。塗った色と Windows 実機との照合は guest/othershow.c の縦断試験。

use super::{SYSTEM_COLORS, class_brush, known};
use crate::win::gdi32::ClassBrush;

/// 1 から色の表の長さまでは一つ前の番号の色、他は値そのままのハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_brush() {
    let background: u32 = kani::any();
    let last = SYSTEM_COLORS.len() as u32;
    match class_brush(background) {
        ClassBrush::Color(color) => {
            assert!((1..=last).contains(&background));
            assert_eq!(color.colorref(), SYSTEM_COLORS[background as usize - 1]);
        }
        ClassBrush::Handle(handle) => {
            assert_eq!(handle, background);
            assert!(!(1..=last).contains(&background));
        }
    }
}

/// 任意の番号: 表の長さより小さい番号だけがそのまま通る。
#[kani::proof]
#[kani::unwind(1)]
fn user_system_color_index() {
    let index: u32 = kani::any();
    assert_eq!(known(index).map(u32::from), if index < SYSTEM_COLORS.len() as u32 { Some(index) } else { None });
}
