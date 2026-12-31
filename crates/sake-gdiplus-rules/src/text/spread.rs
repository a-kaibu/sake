//! 命令の決めた送り幅の字を、測った幅に合わせて詰めるか広げる置き方。
//!
//! 命令の決めた送り幅は整数の画素なので、字の並びの幅は、測った幅より広いことも狭いこともある。GDI+ は違いを先に空白で吸い、残りを字の間の
//! 1 画素ずつで吸う。並びの始めと終わりの空白は、数えも変えもしない。決め方は、字を足すだけの行 ([`fit_summed`]、画素で数える) と、
//! 行に割り付けた行 ([`fit_laid`]、em の 1/2048 で数える) で違う。測った出力は guest/gdippace.golden。

use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;

use super::measure::{GRID, whole};
use super::scripts::{Kind, Script, script_of};
use sake_raster::division::floor_div;
use sake_vector::real::Real;

/// 行に割り付ける細かさの、em の大きさ ([`GRID`]) の整数。
const EM_UNITS: i64 = 2048;
/// 詰めた空白の一番狭い幅 (em の 1/6)。
pub const LEAST: i64 = 341;

/// 行の向きの、始めに寄せる位置 (StringAlignmentNear)。
const NEAR: u32 = 0;
/// 行の向きの、終わりに寄せる位置 (StringAlignmentFar)。
const FAR: u32 = 2;

/// 並べる一字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Cell {
    /// 測った幅。単位は測り方の細かさ。
    pub nominal: i64,
    /// 字の間を広げない測った幅。単位は同じ。
    pub untracked: i64,
    /// 命令の決めた送り幅の画素の数。
    pub step: i32,
    /// 空白のグリフか。
    pub blank: bool,
}

/// 並びの、始めと終わりの空白を除いた字の場所。
///
/// # 契約
/// - 後: 空白だけの並びなら空の範囲。他は、空白でない初めの字から終わりの字まで @kani(gdiplus_text_inner_cells)
#[must_use]
pub fn inner(cells: &[Cell]) -> Range<usize> {
    let leading = cells.iter().take_while(|cell| cell.blank).count();
    let trailing = cells.iter().skip(leading).rev().take_while(|cell| cell.blank).count();
    leading..cells.len().saturating_sub(trailing)
}

/// 範囲 `inside` の空白の場所。
///
/// # 契約
/// - 後: 前から順 @test(sake::guests gdippace::the_default_host_matches_windows)
fn blanks(cells: &[Cell], inside: Range<usize>) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, cell) in cells.iter().enumerate().take(inside.end).skip(inside.start) {
        if cell.blank {
            found.push(at);
        }
    }
    found
}

/// 範囲 `inside` の、次も空白でない字の場所。
///
/// # 契約
/// - 後: 前から順。範囲の終わりの字は無い @test(sake::guests gdippace::the_default_host_matches_windows)
fn joints(cells: &[Cell], inside: Range<usize>) -> Vec<usize> {
    let followers = cells.iter().take(inside.end).skip(1);
    let mut found = Vec::new();
    for (at, (cell, next)) in cells.iter().zip(followers).enumerate().skip(inside.start) {
        if !cell.blank && !next.blank {
            found.push(at);
        }
    }
    found
}

/// `value` を `by` で割って、一番近い整数に丸めた数。ちょうど半分は大きい方。
///
/// # 契約
/// - 拒む: `by` が 0 なら 0
/// - 後: 商との違いは半分以下 @kani(gdiplus_text_nearest)
#[must_use]
pub(crate) fn nearest(value: i64, by: i64) -> i64 {
    floor_div(value.saturating_mul(2).saturating_add(by), by.saturating_mul(2))
}

/// 場所 `places` の数。
///
/// # 契約
/// - 後: 列の長さ @test(sake::guests gdippace::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[usize]) -> i64{v: 0 <= v})]
fn counted(places: &[usize]) -> i64 {
    let mut count = 0_i64;
    for _ in places {
        count = count.saturating_add(1);
    }
    count
}

/// 幅 `widths` の場所 `places` に、合わせて `count` 回 `change` を足す。
///
/// # 契約
/// - 後: どの場所にも同じ回数だけ足し、割り切れない回数は後ろの場所から一度ずつ足す。場所が無ければ変えない @test(sake::guests gdippace::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut [i64], &[usize], i64, i64))]
fn nudge_last(widths: &mut [i64], places: &[usize], count: i64, change: i64) {
    let all = counted(places);
    let rounds = floor_div(count, all);
    let rest = count.saturating_sub(rounds.saturating_mul(all));
    for (at, place) in (0..).zip(places.iter().rev()) {
        if let Some(width) = widths.get_mut(*place) {
            let times = if at < rest { rounds.saturating_add(1) } else { rounds };
            *width = width.saturating_add(change.saturating_mul(times));
        }
    }
}

/// 並びの空白と、変える前の幅。
#[derive(Clone, Debug)]
struct Gaps {
    /// 始めと終わりの空白を除いた字の場所。
    inside: Range<usize>,
    /// その中の空白の場所。
    places: Vec<usize>,
    /// 空白の数。
    count: i64,
    /// 初めの空白。空白が無ければ幅の無い字。
    first: Cell,
}

/// 字 `cells` の空白。
///
/// # 契約
/// - 後: 始めと終わりの空白の他 @test(sake::guests gdippace::the_default_host_matches_windows)
fn gaps(cells: &[Cell]) -> Gaps {
    let inside = inner(cells);
    let places = blanks(cells, inside.clone());
    let first = places.first().and_then(|at| cells.get(*at)).copied().absent(Absent::Empty, Cell { nominal: 0, untracked: 0, step: 0, blank: true });
    Gaps { inside, count: counted(&places), places, first }
}

/// 画素の 1/16 の幅の細かさ。
const SIXTEENTH: i64 = 16;
/// 画素の 1/256 の幅の細かさ。
const FINEST: i64 = 256;
/// 設計の単位から画素の 1/16 への倍率 (16.16 の画素の数) の割る数。
const TO_SIXTEENTHS: i64 = 4096;
/// 設計の単位から画素への倍率の小数の一。
const ONE_PIXEL: i64 = 0x1_0000;

/// 字を足すだけの行の、詰め方と広げ方を決める値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// 設計の単位一つの画素の数 (16.16)。
    pub scale: i64,
    /// 書体の em の細かさ。
    pub upm: i64,
    /// 余りのうち、寄せる位置をずらすだけで吸える、詰める画素の数。
    pub limit: i64,
    /// 端の字の墨が余白の外へ出る行の、詰めずに入れてよい送り幅の和の画素の数。他は `None`。
    pub room: Option<i64>,
}

/// 字を足すだけの行の配り方の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fitted {
    /// 一字ごとの幅の画素の数。
    pub widths: Vec<i64>,
    /// 寄せる位置をずらして吸った画素の数 (詰めるときは負)。
    pub absorbed: i64,
}

/// 行の終わりの並びの、変えずに残せる余り (em の 1/2048)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Slack {
    /// 終わりの字の、塗る所の右の余り。
    pub tail: i64,
    /// 行の余白。活字の並べ方なら 0。
    pub margin: i64,
    /// 始めの空白の幅。
    pub lead: i64,
}

/// 終わりの字の右の余り ([`Slack::tail`]) を吸うのに使う並びか。`opening` は活字の並べ方の行の初めの並びか、`units` は並びの字。
///
/// # 契約
/// - 後: 活字の並べ方の行の初めの並びで、仮名か漢字があるときだけ使わない (guest/gdipkanat.golden、guest/gdippace.golden)
#[must_use]
pub fn tail_counts(opening: bool, units: impl IntoIterator<Item = u16>) -> bool {
    let wide = |unit| matches!(script_of(unit), Some(Script::Of(Kind::Hiragana | Kind::Katakana | Kind::Ideograph)));
    !(opening && units.into_iter().any(wide))
}

/// 並び `cells` の始めの空白の、字の間を広げない測った幅。
///
/// # 契約
/// - 後: 空白だけの並びなら全ての幅 @test(sake::guests gdippace::the_default_host_matches_windows)
#[must_use]
pub fn leading(cells: &[Cell]) -> i64 {
    let mut width = 0_i64;
    for cell in cells {
        if !cell.blank {
            break;
        }
        width = width.saturating_add(cell.untracked);
    }
    width
}

/// 行の中の並びの置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// 行の向きの位置 (StringAlignment)。
    pub align: u32,
    /// 行の初めの並びか。
    pub first: bool,
    /// 行の終わりの並びか。
    pub last: bool,
}

/// 足りない幅 `missing` の並びの、幅を変える長さと、右へずらす長さ。
///
/// # 契約
/// - 後: 間の並びは、足りない幅だけ変えてずらさない。始めに寄せる行の終わりの並びと、終わりに寄せる行の初めの並びは、em 一つまで広げず、余りまで詰めない。
///   余りは、始めに寄せる行では終わりの字の右の余りと余白、終わりに寄せる行では余白で、終わりに寄せる行の並びは変えない分だけずれる。
///   真ん中の行の終わりの並びは、詰める幅に終わりの字の右の余りを足し、一つだけの並びなら変える代わりに半分だけずれる @test(sake::guests gdippace::the_default_host_matches_windows)
#[must_use]
pub fn settled(missing: i64, slack: Slack, Placed { align, first, last }: Placed) -> (i64, i64) {
    let kept = |least: i64| missing.min(EM_UNITS).max(least.max(0).saturating_neg());
    match align {
        NEAR if last => (missing.saturating_sub(kept(slack.tail.saturating_add(slack.margin))), 0),
        FAR if first => {
            let kept = kept(slack.margin.saturating_add(slack.lead));
            (missing.saturating_sub(kept), kept)
        }
        NEAR | FAR => (missing, 0),
        _ => {
            let roomy = missing.saturating_add(slack.tail);
            let margins = slack.margin.saturating_mul(2);
            match (first, last) {
                (true, true) if roomy.saturating_add(margins) < 0 => (roomy.saturating_sub(margins), slack.margin),
                (true, true) => (0, floor_div(if missing < 0 { roomy } else { missing }, 2)),
                (false, true) if missing < 0 => (roomy, 0),
                _ => (missing, 0),
            }
        }
    }
}

/// 長さ `units` の大きさの、1 画素の長さ `grain` での数。
///
/// # 契約
/// - 後: 半画素からは切り上げる @test(sake::guests gdippace::the_default_host_matches_windows)
fn grains(units: i64, grain: i64) -> i64 {
    floor_div(units.saturating_abs().saturating_add(floor_div(grain, 2)), grain)
}

/// 幅を `change` だけ変える並びの、間の空白 `gaps` の一つの幅。`width` は命令の決めた幅。
///
/// # 契約
/// - 後: 均した違いを測った幅に足して [`LEAST`] に届かなければ、広げるときは測った幅の 2 倍、詰めるときは [`LEAST`]。詰める幅が空白の測った幅の半分以上でも
///   [`LEAST`]。他は均した違いを足した幅で、測った幅の 2 倍まで @test(sake::guests gdippace::the_default_host_matches_windows)
fn blank_width(gaps: &Gaps, change: i64, width: i64) -> i64 {
    let nominal = gaps.count.saturating_mul(gaps.first.nominal);
    let short = nominal.saturating_add(change) < gaps.count.saturating_mul(LEAST);
    let even = nearest(gaps.count.saturating_mul(width).saturating_add(change), gaps.count);
    let widest = gaps.first.nominal.saturating_mul(2);
    if change > 0 {
        return if short { widest } else { even.min(widest) };
    }
    let halved = change.saturating_mul(-2) >= nominal;
    if short || halved { LEAST } else { even }
}

#[cfg(test)]
mod tests;

mod scale;
mod summed;

pub use scale::Scale;
pub use summed::fit_summed;
