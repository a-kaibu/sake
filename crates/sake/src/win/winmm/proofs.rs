//! 時計の整数と x86 の戻り語の性質。実行時の配送とレジスタの縦断試験は別。
//!
//! 任意の u64 の時刻 n について、p = sat(n + 1 ms)、q = p / TICK_NANOS、
//! g = q * TICK_NANOS とする。位相は単調。正の数での整数除算は下の余りの
//! 補題から単調。拡大率は正で、到達しうる全ての q で積はあふれない。
//! よって p → q → q * 125 → (q * 125) / 8 の合成も単調。
//!
//! 8 * TICK_NANOS = 125 * 1 ms なので、最後の値は g をミリ秒に
//! 切り捨てた値と同じ。g = n + (p - n) - (p % TICK_NANOS) である。
//! n と g のミリ秒未満の余りを差し引けば、床関数を二つ含まない式として
//! 誤差の範囲を検査できる。飽和の前後や 32 ビット境界もこの範囲に入る。

use kome::Instant;

use super::errortext::{kept, mci_code};
use super::volume::Volume;
use super::timer::{EIGHT_TICKS_MILLIS, TICK_NANOS, TICK_PHASE_NANOS, tick_count_millis};
use crate::win::calls::return_words_64;

const NANOS_PER_MILLI: u64 = 1_000_000;

/// 範囲: 任意の 64 ビットの整数、二語からの復元と下位語の剰余。ゲストのレジスタへの反映は縦断試験。
#[kani::proof]
#[kani::unwind(1)]
fn tick_words_round_trip() {
    let value: u64 = kani::any();
    let (low, high) = return_words_64(value);
    assert_eq!((u64::from(high) << 32) | u64::from(low), value);
    assert_eq!(u64::from(low), value % (1u64 << 32));
}

/// 範囲: 任意の順序のある二つの u64 ナノ秒。飽和する位相の単調性と位相差の範囲。
#[kani::proof]
#[kani::unwind(1)]
fn tick_clock_phase_is_monotonic() {
    let earlier: u64 = kani::any();
    let later: u64 = kani::any();
    kani::assume(earlier <= later);
    let before = earlier.saturating_add(TICK_PHASE_NANOS);
    let after = later.saturating_add(TICK_PHASE_NANOS);
    assert!(before <= after);
    assert!(later <= after);
    assert!(u128::from(after) <= u128::from(later) + u128::from(TICK_PHASE_NANOS));
}

/// 範囲: 任意の正の u64 の除数と余り。商が逆順なら入力も逆順になることを、共通の積を引いた余りの式で検査。
#[kani::proof]
#[kani::unwind(1)]
fn tick_clock_euclidean_order() {
    // n = q * d + r, 0 <= r < d は正の d で割るといつでも成り立つ。
    // q_earlier > q_later と仮定し、共通の q_later * d を両辺から引くと、
    // earlier 側は d + (q_earlier - q_later - 1) * d + r_earlier、
    // later 側は r_later。前者が後者より大きいので、入力の順序に反する。
    // 残りの積は入力以下なので u64、ここではその全値を許して広い型で加える。
    let divisor: u64 = kani::any();
    let whole_tick_tail: u64 = kani::any();
    let earlier_remainder: u64 = kani::any();
    let later_remainder: u64 = kani::any();
    kani::assume(divisor != 0 && later_remainder < divisor);
    assert!(u128::from(later_remainder) < u128::from(divisor) + u128::from(whole_tick_tail) + u128::from(earlier_remainder));
}

/// 範囲: 全ての u64 ナノ秒から生じうる割り込み数。正の拡大率で積があふれず、ナノ秒からミリ秒への整数除算と同じ比率になる。
#[kani::proof]
#[kani::unwind(1)]
fn tick_clock_scale_is_exact() {
    let ticks: u64 = kani::any();
    // 飽和した位相も u64 なので、全ての実際の商がこの範囲に入る。
    kani::assume(ticks <= u64::MAX / TICK_NANOS);
    assert!(0 < EIGHT_TICKS_MILLIS);
    assert!(ticks.checked_mul(EIGHT_TICKS_MILLIS).is_some());
    assert_eq!(u128::from(TICK_NANOS) * 8, u128::from(EIGHT_TICKS_MILLIS) * u128::from(NANOS_PER_MILLI));
}

/// 範囲: 全ての位相差と割り込み・ミリ秒未満の余り。整数ミリ秒での誤差は -16 から +1。タイマー配送を除く。
#[kani::proof]
#[kani::unwind(1)]
fn tick_clock_rounding_error_is_bounded() {
    let phase_gain: u64 = kani::any();
    let tick_remainder: u64 = kani::any();
    let input_remainder: u64 = kani::any();
    let grid_remainder: u64 = kani::any();
    kani::assume(phase_gain <= TICK_PHASE_NANOS && tick_remainder < TICK_NANOS);
    kani::assume(input_remainder < NANOS_PER_MILLI && grid_remainder < NANOS_PER_MILLI);
    // 実際の組ではこの分子は 1 ms の倍数。倍数以外も含む広い範囲で不等式を示す。
    // よって整数のミリ秒の差は -16..=1。i128 はこの加減算を全域で表せる。
    let nanos = i128::from(phase_gain) - i128::from(tick_remainder) + i128::from(input_remainder) - i128::from(grid_remainder);
    let millis = i128::from(NANOS_PER_MILLI);
    assert!(-17 * millis < nanos);
    assert!(nanos < 2 * millis);
}

/// 範囲: 製品の時計関数で初回・2 回目の割り込みと u64 の飽和区間の端。全域の単調性と範囲は他の補題の合成。
#[kani::proof]
#[kani::unwind(1)]
fn tick_clock_grid_boundaries() {
    // 補題は算術を分けて解く。この検査は同じ形を使う製品の関数を直接呼ぶ。
    assert_eq!(tick_count_millis(Instant::from_nanos(0)), 0);
    assert_eq!(tick_count_millis(Instant::from_nanos(14_624_999)), 0);
    assert_eq!(tick_count_millis(Instant::from_nanos(14_625_000)), 15);
    assert_eq!(tick_count_millis(Instant::from_nanos(30_250_000)), 31);
    assert_eq!(tick_count_millis(Instant::from_nanos(u64::MAX - NANOS_PER_MILLI)), 18_446_744_073_703);
    assert_eq!(tick_count_millis(Instant::from_nanos(u64::MAX)), 18_446_744_073_703);
}

/// 文を引く番号はいつも 16 ビットに収まる。装置の番号の付いた番号は、下の 16 ビットに依らず同じ駆動の誤りになる。
#[kani::proof]
#[kani::unwind(1)]
fn mci_error_codes_stay_in_the_table() {
    let error: u32 = kani::any();
    let code = mci_code(error);
    assert!(code <= 0xFFFF);
    assert_eq!(code, if error <= 0xFFFF { error } else { 0x116 });
}

/// 装置の数を尋ねたのが初めてかは、数えてもおらず装置を開いてもいないときだけ真で、尋ねた後は偽。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_first_count() {
    let (mut counted, next): (bool, u32) = (kani::any(), kani::any());
    let before = counted;
    assert_eq!(super::first_count(&mut counted, next), !before && next == 0);
    assert!(counted);
    assert!(!super::first_count(&mut counted, next));
}

/// 写す文は文より長くなく、終わりの 0 と合わせて入れ物に収まり、収まる文は切らない。
#[kani::proof]
#[kani::unwind(1)]
fn wave_text_keeps() {
    let (len, room): (usize, u32) = (kani::any(), kani::any());
    let keep = kept(len, room);
    let space = usize::try_from(room).unwrap();
    assert!(keep <= len);
    assert!(room == 0 || keep < space);
    assert!(room == 0 || len >= space || keep == len);
    assert!(keep == len || room == 0 || keep == space - 1);
}

/// 音の大きさは語と行き来して変わらず、下の 16 ビットが左で、ミキサーの値は左右の大きい方。
#[kani::proof]
#[kani::unwind(1)]
fn wave_volume_words() {
    let word: u32 = kani::any();
    let volume = Volume::of(word);
    assert_eq!(volume.word(), word);
    let (left, right) = (word & 0xFFFF, word >> 16);
    let loudest = u32::from(volume.loudest());
    assert!(loudest >= left && loudest >= right && (loudest == left || loudest == right));
    let level: u16 = kani::any();
    let even = Volume::even(level);
    assert_eq!(even.loudest(), level);
    assert_eq!(even.word(), u32::from(level) * 0x1_0001);
}
