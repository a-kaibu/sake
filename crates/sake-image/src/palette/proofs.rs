//! 色の距離の Kani の証明。

use super::square;

/// 差の二乗は、順を入れ替えても同じで、65025 を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn distances_are_squares() {
    let (a, b): (u8, u8) = kani::any();
    let apart = i32::from(a) - i32::from(b);
    assert!(square(a, b) == (apart * apart).cast_unsigned() && square(a, b) == square(b, a) && square(a, b) <= 65_025);
}
