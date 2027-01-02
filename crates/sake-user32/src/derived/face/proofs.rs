//! 押しボタンの面の Kani の検証。

use super::{CORNER, color, measured, sides};

/// 辺と中の矩形は、外側の 1 画素にも四隅にも重ならず、測った大きさでは残りの全てをちょうど一度ずつ覆う。
#[kani::proof]
#[kani::unwind(6)]
fn user_themed_button_face() {
    let value: u32 = kani::any();
    let found = color(value);
    assert_eq!(u32::from(found.red) << 16 | u32::from(found.green) << 8 | u32::from(found.blue), value & 0xFF_FFFF);
    let (width, height): (u32, u32) = (kani::any(), kani::any());
    if measured(sake_geom::Size { width, height }) {
        let (width, height) = (i64::from(width), i64::from(height));
        let (x, y): (i64, i64) = (kani::any(), kani::any());
        kani::assume((0..width).contains(&x) && (0..height).contains(&y));
        let mut covered = 0u32;
        for area in sides((width, height)) {
            covered += u32::from((area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y));
        }
        let border = x == 0 || y == 0 || x == width - 1 || y == height - 1;
        let corner = (x <= CORNER || x >= width - 1 - CORNER) && (y <= CORNER || y >= height - 1 - CORNER);
        if border {
            assert_eq!(covered, 0);
        } else if !corner {
            assert_eq!(covered, 1);
        }
    }
}
