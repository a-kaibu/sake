//! `GdipMeasureCharacterRanges` の、字の範囲が行ごとに占める長方形。
//!
//! 行の中の字の番号ごとに、字の左の境がある。行の終わりの番号の境は、数える最後の字の右の端。範囲は、行と重なる所の両端の境の間を占める。
//! 行の終わりの空白は右の端の後ろにあるので、行の終わりまでの範囲は、右の端から始めの字の境まで戻る。

use sake_vector::real::Real;
use std::ops::Range;

/// 置いた一行の、字の境。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 行の初めの字の番号。
    pub start: usize,
    /// 番号 `start` からの字の左の境。最後の一つは、行の終わりの番号の境。
    pub edges: Vec<Real>,
    /// 上の端。
    pub top: Real,
    /// 下の端。
    pub bottom: Real,
}

impl Row {
    /// 字 `at` の左の境。行の始めより前の番号は始めの字とする。
    pub fn edge_mut(&mut self, at: usize) -> Option<&mut Real> {
        self.edges.get_mut(at.saturating_sub(self.start))
    }
}

/// 範囲が一つの行で占める長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// 左・上・右・下の端。
    pub ends: [Real; 4],
    /// 範囲が行の初めの字から始まるか。
    pub leads: bool,
}

/// 頼まれた範囲 (CharacterRange)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 始め。
    pub first: i32,
    /// 数。
    pub count: i32,
}

/// 長さ `length` の文章の、頼まれた範囲の字の番号。
///
/// # 契約
/// - 後: 数が負なら、始めの手前の字。文章の外に出る範囲は `None`
#[must_use]
pub fn span(Asked { first, count }: Asked, length: usize) -> Option<Range<usize>> {
    let other = first.checked_add(count)?;
    let from = usize::try_from(first.min(other)).ok()?;
    let to = usize::try_from(first.max(other)).ok()?;
    (usize::try_from(first).is_ok_and(|first| first <= length) && to <= length).then_some(from..to)
}

/// 字の番号 `letters` の範囲が、行 `rows` で占める長方形。
///
/// # 契約
/// - 後: 重なる字の無い行と、幅の無い長方形は含まない
#[must_use]
pub fn pieces(rows: &[Row], letters: Range<usize>) -> Vec<Piece> {
    let mut found = Vec::new();
    for row in rows {
        let end = row.start.saturating_add(row.edges.len().saturating_sub(1));
        let (low, high) = (letters.start.max(row.start), letters.end.min(end));
        if low >= high {
            continue;
        }
        let edge = |at: usize| row.edges.get(at.saturating_sub(row.start)).copied();
        if let (Some(one), Some(other)) = (edge(low), edge(high)) {
            let (left, right) = (one.smaller(other), one.larger(other));
            if left.below(right) {
                found.push(Piece { ends: [left, row.top, right, row.bottom], leads: low == row.start });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
