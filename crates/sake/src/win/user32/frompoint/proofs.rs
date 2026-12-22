//! WindowFromPoint が手続きに尋ねる点と、枠の既定の当たりの、任意の点についての性質。

use super::{asks, frame_hit, measured_frame};

/// 尋ねない点は題名の欄の内側だけで、クライアントの行と一番上の行では必ず尋ねる。枠の当たりは外側だけに決まる。任意の様式・大きさ・点。
#[kani::proof]
#[kani::unwind(1)]
fn user_from_point_frame() {
    let style: u32 = kani::any();
    assert_eq!(measured_frame(style), style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC004_0000 == 0);
    let (width, height, x, y): (i32, i32, i32, i32) = (kani::any(), kani::any(), kani::any(), kani::any());
    match asks(width, x, y) {
        Some(true) => assert!(y == 0 || y >= 31),
        Some(false) => assert!((8..31).contains(&y) && x >= 8 && x < width.saturating_sub(8)),
        None => assert!(y != 0 && y < 31),
    }
    match frame_hit((width, height), x, y) {
        Some(2) => assert_eq!(y, 0),
        Some(hit) => assert!(hit == 18 && y >= 31),
        None => assert!(y != 0),
    }
}
