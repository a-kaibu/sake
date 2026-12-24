//! 高分解能の時計 (QueryPerformanceFrequency・QueryPerformanceCounter) の整数の性質。ゲストのメモリへの
//! 書き込みと Windows 実機との照合は guest/perfcounter.c の縦断試験。
//!
//! 値は c(n) = sat(n + 1 ms) / 100。正の数での整数除算と飽和する足し算は単調なので c は単調で、
//! n = 0 でも 1 ms / 100 ns = 10000 以上 (0 にならない)。周波数 × 1 刻みのナノ秒 = 1 秒なので、c の増え方を
//! 周波数で割った秒は kome の時刻の秒と 100 ns の切り捨ての差しか違わない。

use super::{PERFORMANCE_FREQUENCY, PERFORMANCE_TICK_NANOS, file_time, order_of, performance_count, to_local, to_utc};
use kome::Instant;

/// 範囲: 任意の順序のある二つの u64 ナノ秒。高分解能の時計の値の単調性と 0 にならないこと (10000 以上)。
#[kani::proof]
#[kani::unwind(1)]
fn performance_count_is_monotonic_and_never_zero() {
    let earlier: u64 = kani::any();
    let later: u64 = kani::any();
    kani::assume(earlier <= later);
    let before = performance_count(Instant::from_nanos(earlier));
    let after = performance_count(Instant::from_nanos(later));
    assert!(before <= after);
    assert!(before >= 10_000);
}

/// 範囲: 飽和しない全ての u64 ナノ秒。値 × 100 ns が時刻 + 1 ms を 100 ns に切り捨てた値であること。
#[kani::proof]
#[kani::unwind(1)]
fn performance_count_tracks_the_clock() {
    let nanos: u64 = kani::any();
    kani::assume(nanos <= u64::MAX - 1_000_000);
    let count = performance_count(Instant::from_nanos(nanos));
    // count * 100 は n + 1 ms を 100 ns に切り捨てた値。
    let scaled = u128::from(count) * u128::from(PERFORMANCE_TICK_NANOS);
    let shifted = u128::from(nanos) + 1_000_000;
    assert!(scaled <= shifted);
    assert!(shifted - scaled < u128::from(PERFORMANCE_TICK_NANOS));
}

/// 範囲: 定数。周波数 × 1 刻みのナノ秒が 1 秒で、書くバイト列が 10000000 であること。
#[kani::proof]
#[kani::unwind(1)]
fn performance_frequency_is_one_second_of_ticks() {
    assert_eq!(PERFORMANCE_FREQUENCY * PERFORMANCE_TICK_NANOS, 1_000_000_000);
    assert_eq!(u64::from_le_bytes(PERFORMANCE_FREQUENCY.to_le_bytes()), 10_000_000);
}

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
    let order = order_of(first, second).cast_signed();
    let swapped = order_of(second, first).cast_signed();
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
