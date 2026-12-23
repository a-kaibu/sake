//! 大きさの変換が源の行を読む順と、使い回す行。
//!
//! Windows の大きさの変換は、源を一行ずつ読む。読んだ行を次の出力の行や次の写しに使い回すので、途中で変わった源の画素は前のまま見え、
//! 源のファイルの読み方も順で変わる。順はゲストの作った源への要求 (guest/wicorder.golden) で決めた。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use super::Interpolation;
use super::taps::{Side, areas, center, curves, first_row, lines, windows};

/// 源の一行の番目と、詰めた画素。
pub(super) type Line = (u32, Rc<[u8]>);

/// 前の写しから残る、源の行。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// 前に写した出力の、左端と幅。
    across: (u32, u32),
    /// 前に写した出力の、次の行。
    next: u32,
    /// 残る行。行を置く場所ごとで、空の場所は `None`。
    lines: Vec<Option<Line>>,
}

/// 一回の写しで読む行と、使う行の元。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Order {
    /// 読む行の順。同じ行を二度読むこともある。
    pub reads: Vec<u32>,
    /// 出力の行ごとの、計算に使う行。
    pub placed: Vec<Placed>,
    /// 終わりに残る行。
    left: Vec<Option<(u32, Origin)>>,
}

/// 出力の一行の計算に使う行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Placed {
    /// 初めの行の番目。
    pub first: u32,
    /// 置いた場所ごとの元。同じ行を二つの場所に置くと、前の写しから残る行と読み直した行が並ぶこともある。
    pub from: Vec<Origin>,
}

/// 行の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// 前の写しから残る行の場所。
    Held(usize),
    /// [`Order::reads`] の番目。
    Read(usize),
}

/// 写しの間の、場所ごとの行。
type Slots = Vec<Option<(u32, Origin)>>;

/// 場所 `at` から後の `reach` 個に残る、行 `row` の元。
///
/// # 契約
/// - 拒む: その間に行 `row` が無ければ `None` @kani(kept_rows_are_the_same_row)
/// - 後: その間に置いてある行 `row` の初めの元 @kani(kept_rows_are_the_same_row)
///
/// 篩型で絞らない: 場所はどの値でも (外は無い)
#[flux_rs::spec(fn(&[Option<(u32, Origin)>], usize, usize, u32) -> Option<Origin>)]
fn kept(slots: &[Option<(u32, Origin)>], at: usize, reach: usize, row: u32) -> Option<Origin> {
    for slot in slots.iter().skip(at).take(reach) {
        if let Some((held, from)) = *slot
            && held == row
        {
            return Some(from);
        }
    }
    None
}

impl Held {
    /// `mode` が `across` の幅の出力を `start` 行目から写すとき、使い回せる行。
    ///
    /// # 契約
    /// - 後: 線形・面積の平均・高品質の三次は同じ幅の出力だけ、最近傍と面積の平均は前の続きの行だけ。ほかは空 @test(rows_are_read_in_the_order_of_windows)
    ///
    /// 篩型で絞らない: 行はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, Interpolation, (u32, u32), u32) -> Vec<Option<(u32, Origin)>>)]
    fn slots(&self, mode: Interpolation, across: (u32, u32), start: u32) -> Slots {
        let (wide, goes_on) = (self.across == across, self.next == start);
        let useful = match mode {
            Interpolation::Nearest => goes_on,
            Interpolation::Linear | Interpolation::HighQualityCubic => wide,
            Interpolation::Cubic => true,
            Interpolation::Fant => wide && goes_on,
        };
        let mut slots = Vec::new();
        if useful {
            for (at, line) in self.lines.iter().enumerate() {
                slots.push(line.as_ref().map(|(row, _)| (*row, Origin::Held(at))));
            }
        }
        slots
    }

    /// 残る行の画素の、場所の順。空の場所は空の行。
    ///
    /// # 契約
    /// - 後: [`Origin::Held`] の番目の行 @test(kept_rows_show_the_old_pixels)
    ///
    /// 篩型で絞らない: 行はどれでも
    #[flux_rs::spec(fn(&Self) -> Vec<std::rc::Rc<_>>)]
    pub(super) fn rows(&self) -> Vec<Rc<[u8]>> {
        self.lines.iter().map(|line| line.as_ref().map_or_else(|| Rc::from([]), |(_, line)| Rc::clone(line))).collect()
    }

    /// 写しの順 `order` の後に残る行を覚える。`before` は [`Held::rows`]、`read` は [`Order::reads`] の順に読んだ画素。
    ///
    /// # 契約
    /// - 後: 次の写しは `across` の幅の `next` 行目が続き @test(kept_rows_show_the_old_pixels)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行の数はどれでも (足りない行は残らない)
    #[flux_rs::spec(fn(&mut Self, &Order, (u32, u32), u32, (&[std::rc::Rc<_>], &[std::rc::Rc<_>])))]
    pub(super) fn turned(&mut self, order: &Order, across: (u32, u32), next: u32, (before, read): (&[Rc<[u8]>], &[Rc<[u8]>])) {
        self.lines.clear();
        for slot in &order.left {
            self.lines.push(slot.and_then(|(row, from)| {
                let line = match from {
                    Origin::Held(at) => before.get(at),
                    Origin::Read(at) => read.get(at),
                };
                line.map(|line| (row, Rc::clone(line)))
            }));
        }
        self.across = across;
        self.next = next;
    }
}

/// 出力の行 `at` の計算に置く源の行。上から順。
///
/// # 契約
/// - 後: 最近傍は行の下の端の下にある一行、線形は二行、三次は四行 (絵の端で止める)、面積の平均は写る行 (偶数に足す)、高品質の三次は窓の全ての行 @test(rows_are_read_in_the_order_of_windows)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Interpolation, Side, u32) -> Vec<u32>)]
fn wanted(mode: Interpolation, down: Side, at: u32) -> Vec<u32> {
    match mode {
        Interpolation::Nearest => super::taps::nearest(Side { start: at, count: 1, ..down }),
        Interpolation::Linear => lines(down, center(down, at)).to_vec(),
        Interpolation::Cubic => curves(down, center(down, at)).to_vec(),
        Interpolation::Fant => {
            let (first, last) = areas(down, at);
            // 行の数は偶数にする。絵の下の端を越える行は無い。
            let odd = last.wrapping_sub(first) & 1 == 0;
            let last = if odd { last.saturating_add(1).min(down.from.saturating_sub(1)) } else { last };
            (first..=last).collect()
        }
        Interpolation::HighQualityCubic => windows(down, at).collect(),
    }
}

/// `down` の行を、`held` の後に写すときの順。
///
/// # 契約
/// - 後: 読む行と、使う行の元 @test(rows_are_read_in_the_order_of_windows)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Interpolation, (u32, u32), Side, &Held) -> Order)]
pub(super) fn order(mode: Interpolation, across: (u32, u32), down: Side, held: &Held) -> Order {
    let mut slots = held.slots(mode, across, down.start);
    let mut order = Order { reads: Vec::new(), placed: Vec::new(), left: Vec::new() };
    let end = down.start.saturating_add(down.count);
    if mode == Interpolation::Nearest && slots.is_empty() {
        // 初めは、行の上の端の下にある行から読む。
        let row = first_row(down, down.start);
        slots = vec![Some((row, Origin::Read(0)))];
        order.reads.push(row);
    }
    for at in down.start..end {
        let rows = wanted(mode, down, at);
        slots = moved(mode, &slots, &rows);
        let mut placed = Placed { first: rows.first().copied().unwrap_or(0), from: Vec::with_capacity(rows.len()) };
        for (slot, &row) in slots.iter_mut().zip(&rows) {
            let (_, from) = *slot.get_or_insert_with(|| {
                order.reads.push(row);
                (row, Origin::Read(order.reads.len().saturating_sub(1)))
            });
            placed.from.push(from);
        }
        order.placed.push(placed);
    }
    // 線形と三次は、写し終えるときに次の行の場所へ動かしておく。
    order.left = if matches!(mode, Interpolation::Linear | Interpolation::Cubic) { moved(mode, &slots, &wanted(mode, down, end)) } else { slots };
    order
}

/// 置いた行 `slots` を、次に置く行 `rows` の場所へ動かす。
///
/// # 契約
/// - 後: 場所ごとに、使い回す行の元。線形は同じ場所と次の場所、三次は同じ場所から後だけを見る。ほかは、窓が上へ戻るなら何も使い回さない @test(rows_are_read_in_the_order_of_windows)
///
/// 篩型で絞らない: 行はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Interpolation, &[Option<(u32, Origin)>], &[u32]) -> Vec<Option<(u32, Origin)>>)]
fn moved(mode: Interpolation, slots: &[Option<(u32, Origin)>], rows: &[u32]) -> Slots {
    let back = match (slots.first(), rows.first()) {
        (Some(Some((held, _))), Some(row)) => row < held,
        _ => false,
    };
    let mut made = Vec::with_capacity(rows.len());
    for (at, &row) in rows.iter().enumerate() {
        let from = match mode {
            Interpolation::Linear => kept(slots, at, 2, row),
            Interpolation::Cubic => kept(slots, at, slots.len(), row),
            Interpolation::Nearest | Interpolation::Fant | Interpolation::HighQualityCubic => {
                if back { None } else { kept(slots, 0, slots.len(), row) }
            }
        };
        made.push(from.map(|from| (row, from)));
    }
    made
}

/// 出力の画素のために読む、源の横の範囲 (初めと終わりの番目)。
///
/// # 契約
/// - 後: 最近傍と三次は全ての幅、線形は初めの画素の左から終わりの画素の右まで、面積の平均は重さのある画素、高品質の三次は窓の画素 @test(rows_are_read_in_the_order_of_windows)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Interpolation, Side) -> (u32, u32))]
pub(super) fn columns(mode: Interpolation, side: Side) -> (u32, u32) {
    let last = side.start.saturating_add(side.count).saturating_sub(1);
    match mode {
        Interpolation::Nearest | Interpolation::Cubic => (0, side.from.saturating_sub(1)),
        Interpolation::Linear => {
            let ([first, _], [_, end]) = (lines(side, center(side, side.start)), lines(side, center(side, last)));
            (first, end)
        }
        Interpolation::Fant => {
            let ((first, _), (under, end)) = (areas(side, side.start), areas(side, last));
            // 一つの画素の途中から始まる出力は、値の傾きのために右の画素も読む。
            let starts = u64::from(last).wrapping_mul(u64::from(side.from));
            let leans = under == end && !starts.is_multiple_of(u64::from(side.to));
            (first, if leans { end.saturating_add(1).min(side.from.saturating_sub(1)) } else { end })
        }
        Interpolation::HighQualityCubic => (*windows(side, side.start).start(), *windows(side, last).end()),
    }
}
