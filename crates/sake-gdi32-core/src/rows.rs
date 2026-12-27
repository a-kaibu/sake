//! 転送先の画素を見ない転送 (SRCCOPY) の、行ごとの画素。
//!
//! 画素ごとに ROP と伸縮の写像を計算せず、転送元の行をそのまま面の行へ写す。動画のように画面の大きさの絵を毎回出すゲームでは、
//! 転送がほとんどの時間を占める (docs/measurements.md)。

use crate::stretch::Stretch;
use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::region::Area;
use std::borrow::Cow;
use std::ops::Range;

/// 転送先の矩形の行ごとの、転送先の形式の画素。
pub struct Rows<'a> {
    pixels: Cow<'a, [u32]>,
    /// 上の行から、行の画素の `pixels` の中の範囲 (同じ転送元の行を何度使ってもよい)。
    rows: Vec<Range<usize>>,
}

impl<'a> Rows<'a> {
    /// 幅 `width` の行が隙間なく並ぶ `pixels`。上から `width` 画素ずつの行で、端数の画素は使わない。`width` が 0 なら行は無い。
    #[must_use]
    pub fn packed(pixels: &'a [u32], width: usize) -> Rows<'a> {
        let count = pixels.len().checked_div(width).absent(Absent::DividedByZero, 0);
        let rows = (0..count).map(|at| at.saturating_mul(width)..at.saturating_add(1).saturating_mul(width)).collect();
        Rows { pixels: Cow::Borrowed(pixels), rows }
    }

    /// 伸縮 `stretch` の、転送先の部分 `part` に写す画素。軸ごとの写像は一度だけ求め、等倍なら転送元の行をそのまま使い、
    /// 他は転送元の行ごとに一度だけ組み立てる。画素は [`Stretch::pixel`] と同じ値になる。
    ///
    /// 転送元が `stretch.source` の並びでないか、転送先の画素のどれかが転送元の一画素に決まらなければ (畳む縮小) `None`。
    #[must_use]
    pub fn scaled(pixels: &'a [u32], stretch: &Stretch, part: Area) -> Option<Rows<'a>> {
        let (width, height) = (usize::try_from(stretch.source.width).ok()?, usize::try_from(stretch.source.height).ok()?);
        if pixels.len() != width.checked_mul(height)? {
            return None;
        }
        let columns = (part.left..part.right).map(|x| stretch.column(x)).collect::<Option<Vec<_>>>()?;
        let lines = (part.top..part.bottom).map(|y| stretch.line(y)).collect::<Option<Vec<_>>>()?;
        let first = columns.first().copied().absent(Absent::Empty, 0);
        if columns.iter().zip(first..).all(|(column, at)| *column == at) {
            let rows = lines.iter().map(|line| {
                let start = line.checked_mul(width)?.checked_add(first)?;
                Some(start..start.checked_add(columns.len())?)
            });
            return Some(Rows { pixels: Cow::Borrowed(pixels), rows: rows.collect::<Option<_>>()? });
        }
        let mut built = Vec::new();
        let mut rows: Vec<Range<usize>> = Vec::with_capacity(lines.len());
        let mut previous = None;
        for line in lines {
            if previous != Some(line) {
                let start = line.checked_mul(width)?;
                let source = pixels.get(start..start.checked_add(width)?)?;
                for column in &columns {
                    built.push(*source.get(*column)?);
                }
                previous = Some(line);
            }
            rows.push(built.len().saturating_sub(columns.len())..built.len());
        }
        Some(Rows { pixels: Cow::Owned(built), rows })
    }

    /// 上から `at` 番目の行。行が無ければ `None`。
    #[must_use]
    pub fn row(&self, at: usize) -> Option<&[u32]> {
        self.pixels.get(self.rows.get(at)?.clone())
    }

    /// 組み立てた画素の数 (転送元をそのまま使うなら 0)。
    #[must_use]
    pub const fn built(&self) -> usize {
        match &self.pixels {
            Cow::Borrowed(_) => 0,
            Cow::Owned(pixels) => pixels.len(),
        }
    }
}

/// 面の列 `from` から置く一行の画素。
#[derive(Clone, Copy, Debug)]
pub struct Strip<'a> {
    /// 左端の画素が入る面の列。
    pub from: usize,
    /// 左からの画素。
    pub row: &'a [u32],
}

/// 面の一行の列 `left` からの 32 ビットの画素 `line` のうち、`strip` と重なる所を `strip` の画素にする。
#[flux_rs::spec(fn(&mut [[u8; 4]], usize, Strip) -> ())]
pub fn overlay(line: &mut [[u8; 4]], left: usize, strip: Strip<'_>) {
    let shown = strip.row.get(left.saturating_sub(strip.from)..).absent_default(Absent::PastEnd);
    for (quad, raw) in line.iter_mut().skip(strip.from.saturating_sub(left)).zip(shown) {
        *quad = raw.to_le_bytes();
    }
}

#[cfg(test)]
mod tests;
