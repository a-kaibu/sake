//! FILETIME の計算の証明。

use super::{Times, file_time, order_of, to_local, to_utc};

/// 地方時から UTC へ変えて戻せば元の値 (どのずれでも、64 ビットで回っても)。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(kissat)]
fn local_and_utc_round_trip() {
    let local: u64 = kani::any();
    let bias: i32 = kani::any();
    assert_eq!(to_local(to_utc(local, bias), bias), local);
    assert_eq!(to_utc(to_local(local, bias), bias), local);
}

/// CompareFileTime の答えは符号なしの比較と一致し、入れ替えると符号が反転する。
#[kani::proof]
#[kani::unwind(1)]
fn file_time_order_is_unsigned_and_antisymmetric() {
    let first: u64 = kani::any();
    let second: u64 = kani::any();
    let order = order_of(Times { first, second }).cast_signed();
    let swapped = order_of(Times { first: second, second: first }).cast_signed();
    assert_eq!(order, match first.cmp(&second) { core::cmp::Ordering::Less => -1, core::cmp::Ordering::Equal => 0, core::cmp::Ordering::Greater => 1 });
    assert_eq!(order, -swapped);
}

/// 書く FILETIME は、下の 32 ビットが先、上の 32 ビットが後。
#[kani::proof]
#[kani::unwind(1)]
fn file_time_is_low_then_high() {
    let ticks: u64 = kani::any();
    let [a, b, c, d, e, f, g, h] = file_time(ticks);
    assert!(u64::from(u32::from_le_bytes([a, b, c, d])) == ticks & 0xFFFF_FFFF);
    assert!(u64::from(u32::from_le_bytes([e, f, g, h])) == ticks >> 32);
}
