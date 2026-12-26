//! 命令の決めた送り幅の字を、測った幅に合わせて詰めるか広げる置き方。
//!
//! 命令の決めた送り幅は整数の画素なので、字の並びの幅は、測った幅より広いことも狭いこともある。GDI+ は違いを先に空白で吸い、残りを字の間の
//! 1 画素ずつで吸う。並びの始めと終わりの空白は、数えも変えもしない。決め方は、字を足すだけの行 ([`fit_summed`]、画素で数える) と、
//! 行に割り付けた行 ([`fit_laid`]、em の 1/2048 で数える) で違う。測った出力は guest/gdippace.golden。

use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;

use super::measure::{GRID, whole};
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
///
/// 篩型で絞らない: 範囲はどれでも (外は読まない)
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
#[must_use]
pub fn nearest(value: i64, by: i64) -> i64 {
    floor_div(value.saturating_mul(2).saturating_add(by), by.saturating_mul(2))
}

/// 全体 `total` を `count` 個に均した、`at` 番目の分。
///
/// # 契約
/// - 後: 全ての分の和は `total`。どの分も、割った数を挟む二つの整数のどちらか @kani(gdiplus_text_even_shares)
///
/// 篩型で絞らない: 数はどの値でも (溢れは止める)
#[must_use]
pub fn share(total: i64, count: i64, at: i64) -> i64 {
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

/// 字を足すだけの行で、並びの中の字を配る値。
#[derive(Clone, Copy, Debug)]
struct Sums {
    /// 並びの中の字の数。
    letters: i64,
    /// 空白の数。
    blanks: i64,
    /// 空白の連なりの数。
    runs: i64,
    /// 空白の測った幅の和 (設計の単位)。
    blank_nominal: i64,
    /// 空白の送り幅の画素の 1/16 の和。
    blank_stepped: i64,
    /// 全ての字の測った幅の和 (設計の単位)。
    nominal: i64,
    /// 全ての字の送り幅の画素の 1/16 の和。
    stepped: i64,
}

/// 字 `cells` の範囲 `inside` の和。
///
/// # 契約
/// - 後: 範囲の字の和 @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 範囲はどれでも (外は読まない)
fn sums(cells: &[Cell], inside: Range<usize>) -> Sums {
    let mut sum = Sums { letters: 0, blanks: 0, runs: 0, blank_nominal: 0, blank_stepped: 0, nominal: 0, stepped: 0 };
    let mut after_blank = false;
    for cell in cells.iter().take(inside.end).skip(inside.start) {
        let stepped = i64::from(cell.step).saturating_mul(SIXTEENTH);
        sum.letters = sum.letters.saturating_add(1);
        sum.nominal = sum.nominal.saturating_add(cell.nominal);
        sum.stepped = sum.stepped.saturating_add(stepped);
        if cell.blank {
            sum.blanks = sum.blanks.saturating_add(1);
            sum.blank_nominal = sum.blank_nominal.saturating_add(cell.nominal);
            sum.blank_stepped = sum.blank_stepped.saturating_add(stepped);
            sum.runs = sum.runs.saturating_add(i64::from(!after_blank));
        }
        after_blank = cell.blank;
    }
    sum
}

/// 空白でない字の間と、空白への配り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Share {
    /// 空白を均した幅 (画素の 1/256) にし、他は送り幅のまま。
    Even {
        /// 空白一つの幅。
        blank: i64,
    },
    /// 空白を決めた画素の幅にし、残りを字の後ろに配る。
    Spread {
        /// 空白一つの幅の画素の数。
        blank: i64,
        /// 字の後ろに足す画素の数。
        each: i64,
        /// この数より後の字には `extra` も足す。
        after: i64,
        /// 余りの 1 画素 (-1・0・1)。
        extra: i64,
    },
}

impl Fit {
    /// 配る余り `rest` 画素を、和 `sum` の並びに配る。
    ///
    /// # 契約
    /// - 後: 空白の測った幅より少ない余りで、空白の幅が下限を下回らなければ空白を均す。他は空白を決めた幅にして、残りを空白の直前でない、
    ///   終わりの字でない字の後ろに配る @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdiptail::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 余りはどの値でも (溢れは止める)
    fn share(self, sum: &Sums, rest: i64) -> Share {
        let spaces = sum.blank_nominal.saturating_mul(self.scale).saturating_add(ONE_PIXEL / 2) / ONE_PIXEL;
        let sixth = self.upm.saturating_mul(self.scale).saturating_add(5 * ONE_PIXEL) / (6 * ONE_PIXEL);
        let floor = sixth.saturating_mul(sum.blanks).max(spaces / 2).saturating_sub(spaces);
        if rest <= spaces && rest >= floor && sum.blanks > 0 {
            let all = rest.saturating_mul(SIXTEENTH).saturating_add(sum.blank_stepped).saturating_mul(SIXTEENTH);
            return Share::Even { blank: all.checked_div(sum.blanks).absent(Absent::Empty, 0) };
        }
        let (blank, mut rest) = if sum.blanks == 0 {
            (0, rest)
        } else {
            let blank = if rest < 0 { sixth } else { spaces.saturating_mul(2).checked_div(sum.blanks).absent(Absent::Empty, 0) };
            (blank, rest.saturating_add(sum.blank_stepped / SIXTEENTH).saturating_sub(blank.saturating_mul(sum.blanks)))
        };
        let gaps = sum.letters.saturating_sub(sum.blanks).saturating_sub(sum.runs).saturating_sub(1);
        if gaps <= 0 {
            let blank = if sum.blanks > 0 { blank.saturating_add(rest.checked_div(sum.blanks).absent(Absent::Empty, 0)) } else { blank };
            return Share::Spread { blank, each: 0, after: 0, extra: 0 };
        }
        let each = rest.checked_div(gaps).absent(Absent::Empty, 0);
        rest = rest.checked_rem(gaps).absent(Absent::Empty, 0);
        let (after, extra) = match rest.signum() {
            -1 => (rest.saturating_add(gaps), -1),
            1 => (gaps.saturating_sub(rest), 1),
            _ => (gaps, 0),
        };
        Share::Spread { blank, each, after, extra }
    }
}

/// 字を足すだけの行の、一字ごとの幅の画素の数。
///
/// gdiplus.dll の FastTextImager の整数の計算 (docs/measured/gdiplus.md)。
///
/// # 契約
/// - 後: 測った幅の和と送り幅の和の差の画素の数のうち `limit` まで詰める分と 1 em まで広げる分を `absorbed` にし、残りを配る
///   @test(sake::guests gdippace::the_default_host_matches_windows) @test(sake::guests gdiptail::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
#[must_use]
pub fn fit_summed(cells: &[Cell], fit: Fit) -> Fitted {
    let mut widths: Vec<i64> = cells.iter().map(|cell| i64::from(cell.step)).collect();
    let inside = inner(cells);
    let sum = sums(cells, inside.clone());
    let measured = sum.nominal.saturating_mul(fit.scale) / TO_SIXTEENTHS;
    let delta = measured.saturating_sub(sum.stepped).saturating_add(SIXTEENTH / 2) / SIXTEENTH;
    let cap = fit.upm.saturating_mul(fit.scale) / ONE_PIXEL;
    let absorbed = match delta.signum() {
        -1 => delta.max(fit.limit.saturating_neg()),
        1 => delta.min(cap),
        _ => 0,
    };
    let (absorbed, rest) = match fit.room {
        Some(most) => {
            let used = widths.iter().take(inside.end).skip(inside.start).fold(0_i64, |sum, step| sum.saturating_add(*step));
            (0, if most < used { most.saturating_sub(used) } else { delta.saturating_sub(cap).max(0) })
        }
        None => (absorbed, delta.saturating_sub(absorbed)),
    };
    if rest == 0 || sum.letters <= 1 {
        return Fitted { widths, absorbed };
    }
    let share = fit.share(&sum, rest);
    let (mut along, mut placed, mut joined) = (0_i64, 0_i64, 0_i64);
    let followers = cells.iter().take(inside.end).skip(1).map(|cell| cell.blank).chain(std::iter::once(true));
    let mut followers = followers.skip(inside.start);
    for (cell, width) in cells.iter().zip(widths.iter_mut()).take(inside.end).skip(inside.start) {
        let next_blank = followers.next() != Some(false);
        match share {
            Share::Even { blank } => {
                along = along.saturating_add(if cell.blank { blank } else { i64::from(cell.step).saturating_mul(FINEST) });
                let at = floor_div(along.saturating_add(FINEST / 2), FINEST);
                *width = at.saturating_sub(placed);
                placed = at;
            }
            Share::Spread { blank, each, after, extra } => {
                if cell.blank {
                    *width = blank;
                } else if !next_blank {
                    *width = width.saturating_add(each).saturating_add(if joined >= after { extra } else { 0 });
                    joined = joined.saturating_add(1);
                }
            }
        }
    }
    Fitted { widths, absorbed }
}

/// 行に割り付ける細かさと画素の換算。
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    /// em の画素の数。
    pub em: Real,
}

impl Scale {
    /// `pixels` 画素の、行に割り付ける細かさの長さ。
    ///
    /// # 契約
    /// - 後: 一番近い整数 @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[must_use]
    pub fn units(self, pixels: Real) -> i64 {
        i64::from(whole(pixels * GRID / self.em))
    }

    /// 行に割り付ける細かさの長さ `units` の、1 画素を `parts` に分けた数。32 ビットに入らない長さは `None`。
    ///
    /// # 契約
    /// - 拒む: `units` が 32 ビットに入らなければ `None`
    /// - 後: 一番近い整数 @test(sake::guests gdippace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[must_use]
    pub fn parts(self, units: i64, parts: i32) -> Option<i64> {
        i32::try_from(units).ok().map(|units| i64::from(whole(Real::from_int(units) * self.em / GRID * Real::from_int(parts))))
    }

    /// 字 `cells` の並びの、足りない幅 (em の 1/2048)。始めと終わりの空白は数えない。
    ///
    /// # 契約
    /// - 後: 測った幅の和から、命令の決めた幅の和を引いた長さ @test(sake::guests gdippace::the_default_host_matches_windows)
    #[must_use]
    pub fn missing(self, cells: &[Cell]) -> i64 {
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
    #[must_use]
    pub fn fit_laid(self, cells: &[Cell], change: i64) -> Vec<i64> {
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
pub struct Slack {
    /// 終わりの字の、塗る所の右の余り。
    pub tail: i64,
    /// 行の余白。活字の並べ方なら 0。
    pub margin: i64,
    /// 始めの空白の幅。
    pub lead: i64,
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

/// 足りない幅 `missing` の並びの、幅を変える長さと、右へずらす長さ。`align` は行の向きの位置、`first` と `last` は行の初めと終わりの並びか。
///
/// # 契約
/// - 後: 間の並びは、足りない幅だけ変えてずらさない。始めに寄せる行の終わりの並びと、終わりに寄せる行の初めの並びは、em 一つまで広げず、余りまで詰めない。
///   余りは、始めに寄せる行では終わりの字の右の余りと余白、終わりに寄せる行では余白で、終わりに寄せる行の並びは変えない分だけずれる。
///   真ん中の行の終わりの並びは、詰める幅に終わりの字の右の余りを足し、一つだけの並びなら変える代わりに半分だけずれる @test(sake::guests gdippace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (溢れは止める)
#[must_use]
pub fn settled(missing: i64, slack: Slack, (align, first, last): (u32, bool, bool)) -> (i64, i64) {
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
