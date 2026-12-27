//! 点の動かし方の証明。

use sake_geom::Point;

use super::moved_points;

/// 一つの点の x と y は差だけ (折り返して) 動く。
#[kani::proof]
#[kani::unwind(3)]
fn user_family_points_moved() {
    let x: i32 = kani::any();
    let y: i32 = kani::any();
    let dx: i32 = kani::any();
    let dy: i32 = kani::any();
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&x.to_le_bytes());
    bytes[4..].copy_from_slice(&y.to_le_bytes());
    let moved = moved_points(&bytes, Point { x: dx, y: dy });
    assert_eq!(moved.len(), 8);
    let got_x = i32::from_le_bytes([moved[0], moved[1], moved[2], moved[3]]);
    let got_y = i32::from_le_bytes([moved[4], moved[5], moved[6], moved[7]]);
    assert_eq!(got_x, x.wrapping_add(dx));
    assert_eq!(got_y, y.wrapping_add(dy));
}
