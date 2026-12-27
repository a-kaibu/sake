//! 幅の割り振り (ScriptJustify): 並び全体の幅の増減を、グリフの進みへ分ける。
//!
//! 分け方は Windows 実機 (guest/uspmath.golden) で測った。

use sake_num::{Absent, OrAbsent as _};

/// 幅の割り振りでのグリフの扱い (SCRIPT_VISATTR の uJustification)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// SCRIPT_JUSTIFY_CHARACTER: 字の後ろ。
    Character,
    /// SCRIPT_JUSTIFY_BLANK: 空白。
    Blank,
    /// 幅の無い印 (fZeroWidth) の付いた空白。空白として幅を受けるが、平均の進みには数えない。
    Hidden,
}

/// SCRIPT_VISATTR の fZeroWidth。
const ZERO_WIDTH: u16 = 0x40;

/// SCRIPT_VISATTR の語 `visible` のグリフの扱い。
///
/// # 契約
/// - 拒む: 字の後ろ (2) と空白 (4) の他の uJustification と、幅の無い印の付いた字は、測っていないので `None`
/// - 後: 下の四ビットと fZeroWidth で決まる扱い @test(sake::guests uspmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ビットを見るだけ)
#[must_use]
#[flux_rs::spec(fn(u16) -> Option<Weight>)]
pub const fn weight_of(visible: u16) -> Option<Weight> {
    match (visible & 0xF, visible & ZERO_WIDTH) {
        (2, 0) => Some(Weight::Character),
        (4, 0) => Some(Weight::Blank),
        (4, _) => Some(Weight::Hidden),
        _ => None,
    }
}

/// 分け残した幅と、まだ受けていない数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    /// 残りの幅。
    pub rest: i32,
    /// まだ受けていない数。
    pub left: i32,
}

/// `share` の残りの幅を、まだ受けていない数で分けるときの、次の一つの分。
///
/// # 契約
/// - 後: 0 へ切り捨てた商。`left` が 0 なら 0 @kani(usp10_portions_add_up)
///
/// 篩型で絞らない: 幅はどの値でも (割るだけ)
#[must_use]
#[flux_rs::spec(fn(Share) -> i32)]
pub fn portion(share: Share) -> i32 {
    share.rest.checked_div(share.left).absent(Absent::DividedByZero, 0)
}

/// `taking` の選ぶグリフの進みへ、前から順に `extra` を等分して足す。
///
/// # 契約
/// - 後: 選んだグリフが前から順に [`portion`] を受け、割り切れない分は後ろのグリフが受ける @test(the_whole_change_is_spread) @test(sake::guests uspmath::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 幅はどの値でも (折り返して足す)
#[flux_rs::spec(fn(&mut [i32], i32, F))]
fn spread<F: Fn(usize) -> bool>(steps: &mut [i32], extra: i32, taking: F) {
    let mut left = 0i32;
    for at in 0..steps.len() {
        if taking(at) {
            left = left.saturating_add(1);
        }
    }
    let mut rest = extra;
    for (at, step) in steps.iter_mut().enumerate() {
        if taking(at) {
            let part = portion(Share { rest, left });
            *step = step.wrapping_add(part);
            rest = rest.wrapping_sub(part);
            left = left.saturating_sub(1);
        }
    }
}

/// 割り切れない分を字だけで受ける、字一つあたりの幅の上限 (`average` は平均の進み)。
///
/// # 契約
/// - 後: 平均の進みの四分の一を、半分は上へ丸めた値 @test(sake::guests uspmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (割るだけ)
#[flux_rs::spec(fn(i32) -> i32)]
fn quarter(average: i32) -> i32 {
    portion(Share { rest: average.saturating_add(2), left: 4 })
}

/// 選ぶ条件に合うグリフの数。
///
/// # 契約
/// - 後: 頭から `front` 個のうち、扱いが `blank` (空白か) に合う数 @test(the_whole_change_is_spread)
///
/// 篩型で絞らない: 数はどの値でも (数えるだけ)
#[flux_rs::spec(fn(&[Weight], usize, bool) -> i32)]
fn counted(weights: &[Weight], front: usize, blank: bool) -> i32 {
    let mut count = 0i32;
    for weight in weights.iter().take(front) {
        if (*weight != Weight::Character) == blank {
            count = count.saturating_add(1);
        }
    }
    count
}

/// 最後を除くグリフの平均の進み。幅の無い印のグリフは数えない。
///
/// # 契約
/// - 後: 頭から `front` 個の進みの和を、数で 0 へ切り捨てて割った値。数えるグリフが無ければ 0 @test(sake::guests uspmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (足して割るだけ)
#[flux_rs::spec(fn(&[Weight], &[i32], usize) -> i32)]
fn average(weights: &[Weight], steps: &[i32], front: usize) -> i32 {
    let (mut total, mut count) = (0i32, 0i32);
    for (weight, step) in weights.iter().zip(steps).take(front) {
        if *weight != Weight::Hidden {
            total = total.wrapping_add(*step);
            count = count.saturating_add(1);
        }
    }
    portion(Share { rest: total, left: count })
}

/// 進み `steps` の並びの幅を `extra` だけ変えた進み。
///
/// 縮めるときは全てのグリフから、広げるときは最後を除くグリフへ分ける。空白があれば、空白一つあたり [`average`] の三倍までは
/// 空白だけが受ける。越えた分は全てで分けるが、字一つあたりの分が [`quarter`] より小さければ、字の数で割り切れない端数を先に字へ配る。
///
/// # 契約
/// - 後: 一つだけのグリフはそのまま。他は進みの和が `extra` だけ変わる @test(the_whole_change_is_spread) @test(sake::guests uspmath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (足して割るだけ)
#[must_use]
#[flux_rs::spec(fn(&[Weight], &[i32], i32) -> Vec<i32>)]
pub fn justified(weights: &[Weight], steps: &[i32], extra: i32) -> Vec<i32> {
    let mut wide = steps.to_vec();
    let Some(front) = steps.len().checked_sub(1).filter(|front| *front != 0) else { return wide };
    if extra <= 0 {
        spread(&mut wide, extra, |_| true);
        return wide;
    }
    let blank = |at: usize| at < front && weights.get(at).is_some_and(|weight| *weight != Weight::Character);
    let letter = |at: usize| at < front && weights.get(at) == Some(&Weight::Character);
    let (blanks, letters) = (counted(weights, front, true), counted(weights, front, false));
    let each = average(weights, steps, front);
    let first = extra.min(each.saturating_mul(3).saturating_mul(blanks));
    spread(&mut wide, first, blank);
    let mut rest = if blanks == 0 { extra } else { extra.saturating_sub(first) };
    if blanks != 0 && letters != 0 && portion(Share { rest, left: letters }) < quarter(each) {
        let odd = rest.checked_rem(letters).absent(Absent::DividedByZero, 0);
        spread(&mut wide, odd, letter);
        rest = rest.saturating_sub(odd);
    }
    spread(&mut wide, rest, |at| at < front);
    wide
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
