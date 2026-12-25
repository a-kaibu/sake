//! 入力欄の縁の色の Kani の検証。

use super::{Rgb, color};

#[kani::proof]
#[kani::unwind(1)]
fn user_field_edge_color() {
    let (red, green, blue): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    let word = u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue);
    assert_eq!(color(word), Rgb { red, green, blue });
}
