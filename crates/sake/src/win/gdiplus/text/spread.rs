//! 命令の決めた送り幅の字を、測った幅に合わせて詰めるか広げる置き方。
//!
//! 命令の決めた送り幅は整数の画素なので、字の並びの幅は、測った幅より広いことも狭いこともある。GDI+ は違いを先に空白で吸い、残りを字の間の
//! 1 画素ずつで吸う。並びの始めと終わりの空白は、数えも変えもしない。決め方は、字を足すだけの行 ([`fit_summed`]、画素で数える) と、
//! 行に割り付けた行 ([`fit_laid`]、em の 1/2048 で数える) で違う。測った出力は guest/gdippace.golden。

use std::ops::Range;

use super::measure::{GRID, whole};
use crate::win::division::floor_div;
use crate::win::real::Real;

/// 行に割り付ける細かさの、em の大きさ ([`GRID`]) の整数。
const EM_UNITS: i64 = 2048;
/// 詰めた空白の一番狭い幅 (em の 1/6)。
pub(super) const LEAST: i64 = 341;

/// 行の向きの、始めに寄せる位置 (StringAlignmentNear)。
const NEAR: u32 = 0;
/// 行の向きの、終わりに寄せる位置 (StringAlignmentFar)。
const FAR: u32 = 2;

/// 並べる一字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Cell {
    /// 測った幅。単位は測り方の細かさ。
    pub(super) nominal: i64,
    /// 字の間を広げない測った幅。単位は同じ。
    pub(super) untracked: i64,
    /// 命令の決めた送り幅の画素の数。
    pub(super) step: i32,
    /// 空白のグリフか。
    pub(super) blank: bool,
}

/// 並びの、始めと終わりの空白を除いた字の場所。
///
/// # 契約
/// - 後: 空白だけの並びなら空の範囲。他は、空白でない初めの字から終わりの字まで @kani(gdiplus_text_inner_cells)
#[flux_rs::spec(fn(&[Cell]) -> Range<usize>)]
pub(super) fn inner(cells: &[Cell]) -> Range<usize> {
    let leading = cells.iter().take_while(|cell| cell.blank).count();
    let trailing = cells.iter().skip(leading).rev().take_while(|cell| cell.blank).count();
    leading..cells.len().saturating_sub(trailing)
}

/// 範囲 `inside` の空白の場所。
///
/// # 契約
/// - 後: 前から順 @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 範囲はどれでも (外は読まない)
#[flux_rs::spec(fn(&[Cell], Range<usize>) -> Vec<usize>)]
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
///
/// 篩型で絞らない: 範囲はどれでも (外は読まない)
#[flux_rs::spec(fn(&[Cell], Range<usize>) -> Vec<usize>)]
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
/// - 後: 商との違いは半分以下 @kani(gdiplus_text_even_shares)
///
/// 篩型で絞らない: 数はどの値でも (溢れは止める)
#[flux_rs::spec(fn(i64, i64) -> i64)]
pub(super) fn nearest(value: i64, by: i64) -> i64 {
    floor_div(value.saturating_mul(2).saturating_add(by), by.saturating_mul(2))
}

/// 全体 `total` を `count` 個に均した、`at` 番目の分。
///
/// # 契約
/// - 後: 全ての分の和は `total`。どの分も、割った数を挟む二つの整数のどちらか @kani(gdiplus_text_even_shares)
///
/// 篩型で絞らない: 数はどの値でも (溢れは止める)
#[flux_rs::spec(fn(i64, i64, i64) -> i64)]
pub(super) fn share(total: i64, count: i64, at: i64) -> i64 {
    let until = |at: i64| nearest(total.saturating_mul(at), count);
    until(at.saturating_add(1)).saturating_sub(until(at))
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
/// - 変える: widths
///
/// 篩型で絞らない: 場所と数はどの値でも (外は変えない)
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
#[flux_rs::spec(fn(&[Cell]) -> Gaps)]
fn gaps(cells: &[Cell]) -> Gaps {
    let inside = inner(cells);
    let places = blanks(cells, inside.clone());
    let first = places.first().and_then(|at| cells.get(*at)).copied().unwrap_or(Cell { nominal: 0, untracked: 0, step: 0, blank: true });
    Gaps { inside, count: counted(&places), places, first }
}

/// 字を足すだけの行の、画素の幅の決まり。
#[derive(Clone, Copy, Debug)]
pub(super) struct Limits {
    /// これより広ければ詰める幅。
    pub(super) most: i64,
    /// これより狭ければ広げる幅。
    pub(super) least: i64,
    /// 間の空白の測った幅の和。
    pub(super) blanks: i64,
    /// 詰めた空白の一番狭い幅。
    pub(super) narrowest: i64,
}

impl Limits {
    /// 空白 `gaps` のある幅 `used` の並びに足す画素の数と、空白を均して変えないときの、空白の一つに足す画素の数。
    ///
    /// # 契約
    /// - 後: 詰める画素の数が、空白の幅の半分と、一番狭い幅までの余りのどちらかを超えれば、空白を一番狭い幅にする。広げる画素の数が空白の測った幅を超えるか、
    ///   測った幅に足しても一番狭い幅に届かなければ、空白を測った幅の 2 倍にする @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (溢れは止める)
    #[flux_rs::spec(fn(&Self, i64, &Gaps) -> (i64, Option<i64>))]
    fn change(&self, used: i64, gaps: &Gaps) -> (i64, Option<i64>) {
        let all = gaps.count.saturating_mul(i64::from(gaps.first.step));
        let over = used.saturating_sub(self.most);
        if over > 0 {
            let give = i64::from(gaps.first.step).saturating_sub(self.narrowest);
            let fits = over <= nearest(all, 2) && over <= gaps.count.saturating_mul(give);
            return (over.saturating_neg(), (!fits).then_some(give.saturating_neg()));
        }
        let spare = self.least.saturating_sub(used).max(0);
        let fits = spare <= self.blanks && spare.saturating_add(self.blanks) >= gaps.count.saturating_mul(self.narrowest);
        (spare, (spare > 0 && !fits).then_some(floor_div(self.blanks.saturating_mul(2), gaps.count).saturating_sub(i64::from(gaps.first.step))))
    }
}

/// 字を足すだけの行の、一字ごとの幅の画素の数。
///
/// # 契約
/// - 後: 空白で足りれば均して詰めるか広げ、足りなければ残りを後ろの字の間から 1 画素ずつ吸う @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Cell], &Limits) -> Vec<i64>)]
pub(super) fn fit_summed(cells: &[Cell], limits: &Limits) -> Vec<i64> {
    let mut widths: Vec<i64> = cells.iter().map(|cell| i64::from(cell.step)).collect();
    let gaps = gaps(cells);
    let used = widths.iter().take(gaps.inside.end).skip(gaps.inside.start).fold(0_i64, |sum, step| sum.saturating_add(*step));
    let (change, each) = limits.change(used, &gaps);
    for (at, place) in (0..).zip(&gaps.places) {
        if let Some(width) = widths.get_mut(*place) {
            *width = width.saturating_add(each.unwrap_or_else(|| share(change, gaps.count, at)));
        }
    }
    let rest = match each {
        _ if gaps.count == 0 => change,
        Some(each) => change.saturating_sub(each.saturating_mul(gaps.count)),
        None => 0,
    };
    nudge_last(&mut widths, &joints(cells, gaps.inside), rest.saturating_abs(), rest.signum());
    widths
}

/// 行に割り付ける細かさと画素の換算。
#[derive(Clone, Copy, Debug)]
pub(super) struct Scale {
    /// em の画素の数。
    pub(super) em: Real,
}

impl Scale {
    /// `pixels` 画素の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 一番近い整数 @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(Scale, Real) -> i64)]
    pub(super) fn units(self, pixels: Real) -> i64 {
        i64::from(whole(pixels * GRID / self.em))
    }

    /// 行に割り付ける細かさの長さ `units` の、1 画素を `parts` に分けた数。32 ビットに入らない長さは `None`。
    ///
    /// # 契約
    /// - 拒む: `units` が 32 ビットに入らなければ `None`
    /// - 後: 一番近い整数 @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(Scale, i64, i32) -> Option<i64>)]
    pub(super) fn parts(self, units: i64, parts: i32) -> Option<i64> {
        i32::try_from(units).ok().map(|units| i64::from(whole(Real::from_int(units) * self.em / GRID * Real::from_int(parts))))
    }

    /// 字 `cells` の並びの、足りない幅 (em の 1/2048)。始めと終わりの空白は数えない。
    ///
    /// # 契約
    /// - 後: 測った幅の和から、命令の決めた幅の和を引いた長さ @test(sake::guests gdippace::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Scale, &[Cell]) -> i64)]
    pub(super) fn missing(self, cells: &[Cell]) -> i64 {
        let inside = inner(cells);
        let within = cells.iter().take(inside.end).skip(inside.start);
        within.fold(0_i64, |sum, cell| sum.saturating_add(cell.nominal).saturating_sub(self.hinted(cell)))
    }

    /// 字 `cell` の、命令の決めた送り幅 (em の 1/2048)。
    ///
    /// # 契約
    /// - 後: [`Scale::units`] の長さ @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 送り幅は書体の値でどの値でも
    #[flux_rs::spec(fn(Scale, &Cell) -> i64)]
    fn hinted(self, cell: &Cell) -> i64 {
        self.units(Real::from_int(cell.step))
    }

    /// 字 `cells` の並びの幅を `change` だけ変える、一字ごとの幅 (em の 1/2048)。
    ///
    /// # 契約
    /// - 後: 始めの空白は、字の間を広げない測った幅。間の空白は [`blank_width`] の幅。残りは字の間の 1 画素ずつで吸う。
    ///   変えなければ、間の字はどれも命令の決めた幅 @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 幅はどの値でも (溢れは止める)
    #[flux_rs::spec(fn(Scale, &[Cell], i64) -> Vec<i64>)]
    pub(super) fn fit_laid(self, cells: &[Cell], change: i64) -> Vec<i64> {
        let mut widths: Vec<i64> = cells.iter().map(|cell| self.hinted(cell)).collect();
        let gaps = gaps(cells);
        for (width, cell) in widths.iter_mut().zip(cells).take(gaps.inside.start) {
            *width = cell.untracked;
        }
        if change == 0 {
            return widths;
        }
        let mut change = change;
        let grain = self.units(Real::ONE);
        if gaps.count > 0 {
            let width = self.hinted(&gaps.first);
            let set = blank_width(&gaps, change, width);
            for place in &gaps.places {
                if let Some(width) = widths.get_mut(*place) {
                    *width = set;
                }
            }
            change = change.saturating_sub(set.saturating_sub(width).saturating_mul(gaps.count));
        }
        let joints = joints(cells, gaps.inside);
        let count = counted(&joints);
        if change < 0 {
            nudge_last(&mut widths, &joints, grains(change, grain), grain.saturating_neg());
        } else {
            // 全ての間が吸う画素と、前の間だけが吸う 1 画素。
            let each = floor_div(change, count.saturating_mul(grain));
            let more = grains(change.saturating_sub(each.saturating_mul(count).saturating_mul(grain)), grain).saturating_sub(1);
            for (at, place) in (0..).zip(&joints) {
                if let Some(width) = widths.get_mut(*place) {
                    *width = width.saturating_add(each.saturating_add(i64::from(at < more)).saturating_mul(grain));
                }
            }
        }
        widths
    }
}

/// 行の終わりの並びの、変えずに残せる余り (em の 1/2048)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) struct Slack {
    /// 終わりの字の、塗る所の右の余り。
    pub(super) tail: i64,
    /// 行の余白。活字の並べ方なら 0。
    pub(super) margin: i64,
    /// 始めの空白の幅。
    pub(super) lead: i64,
}

/// 並び `cells` の始めの空白の、字の間を広げない測った幅。
///
/// # 契約
/// - 後: 空白だけの並びなら全ての幅 @test(sake::guests gdippace::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Cell]) -> i64)]
pub(super) fn leading(cells: &[Cell]) -> i64 {
    let mut width = 0_i64;
    for cell in cells {
        if !cell.blank {
            break;
        }
        width = width.saturating_add(cell.untracked);
    }
    width
}

/// 足りない幅 `missing` の並びの、幅を変える長さと、右へずらす長さ。`align` は行の向きの位置、`first` と `last` は行の初めと終わりの並びか。
///
/// # 契約
/// - 後: 間の並びは、足りない幅だけ変えてずらさない。始めに寄せる行の終わりの並びと、終わりに寄せる行の初めの並びは、em 一つまで広げず、余りまで詰めない。
///   余りは、始めに寄せる行では終わりの字の右の余りと余白、終わりに寄せる行では余白で、終わりに寄せる行の並びは変えない分だけずれる。
///   真ん中の行の終わりの並びは、詰める幅に終わりの字の右の余りを足し、一つだけの並びなら変える代わりに半分だけずれる @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (溢れは止める)
#[flux_rs::spec(fn(i64, Slack, (u32, bool, bool)) -> (i64, i64))]
pub(super) fn settled(missing: i64, slack: Slack, (align, first, last): (u32, bool, bool)) -> (i64, i64) {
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
///
/// 篩型で絞らない: 長さはどの値でも (溢れは止める)
#[flux_rs::spec(fn(i64, i64) -> i64)]
fn grains(units: i64, grain: i64) -> i64 {
    floor_div(units.saturating_abs().saturating_add(floor_div(grain, 2)), grain)
}

/// 幅を `change` だけ変える並びの、間の空白 `gaps` の一つの幅。`width` は命令の決めた幅。
///
/// # 契約
/// - 後: 均した違いを測った幅に足して [`LEAST`] に届かなければ、広げるときは測った幅の 2 倍、詰めるときは [`LEAST`]。詰める幅が空白の測った幅の半分以上でも
///   [`LEAST`]。他は均した違いを足した幅で、測った幅の 2 倍まで @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (溢れは止める)
#[flux_rs::spec(fn(&Gaps, i64, i64) -> i64)]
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
