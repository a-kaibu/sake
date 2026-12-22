//! Direct3D 12 の装置の Kani の証明。

use super::device::{increment, level_reached};

/// 装置を作れる水準は六つで、届かない水準は 12_2 だけ。
#[kani::proof]
#[kani::unwind(7)]
fn d3d12_levels_are_the_six() {
    let level: u32 = kani::any();
    let reached = [0x100, 0x1000, 0xB000, 0xB100, 0xC000, 0xC100].contains(&level);
    match level_reached(level) {
        Ok(()) => assert!(reached),
        Err(refused) => assert!(!reached && refused == if level == 0xC200 { 0x887A_0004 } else { 0x8007_0057 }),
    }
}

/// 記述子の間隔が 0 でないのは四つの種類だけで、間隔は 2 のべき。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_increments_are_the_four() {
    let kind: u32 = kani::any();
    let size = increment(kind);
    assert!((size == 0) == (kind > 3) && (size == 0 || size.is_power_of_two()));
}
