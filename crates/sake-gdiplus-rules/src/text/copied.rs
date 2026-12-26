//! SourceCopy の下で Windows が文字の覆いを書く画素。
//!
//! 白黒の字の覆いは 1 ビットずつで、一行は `n` バイト (幅を 8 で割って切り上げ)。Windows はこれを一行 `n + 3` バイトの間隔で
//! 並べ直した先を、一行 `n` バイトとして読む (4 バイトの境への切り上げで端数を落とし忘れた形)。

use sake_num::{Absent, OrAbsent as _};
use std::iter;
use std::ops::Range;

/// 一字の覆いの行の並び `rows` (どの行も同じ長さ) を、Windows が読む画素にしたもの。大きさは変わらない。
///
/// # 契約
/// - 後: 上の読み違えの画素 @test(sake::guests gdipmodet::the_default_host_matches_windows, sake::guests gdipmodeu::the_default_host_matches_windows) @test(a_narrow_letter_takes_every_fourth_row) @test(the_letter_keeps_its_box)
#[must_use]
pub fn misread(rows: &[Vec<bool>]) -> Vec<Vec<bool>> {
    let width = rows.first().map(Vec::len).absent(Absent::Empty, 0);
    let bytes = width.div_ceil(8);
    let mut read: Vec<Vec<bool>> = iter::repeat_with(|| vec![false; width]).take(rows.len()).collect();
    for (line, row) in rows.iter().enumerate() {
        for (column, set) in row.iter().enumerate() {
            let at = line.saturating_mul(bytes.saturating_add(3)).saturating_add(column / 8);
            let Some(down) = at.checked_div(bytes) else { continue };
            let Some(within) = at.checked_rem(bytes) else { continue };
            let across = within.saturating_mul(8).saturating_add(column % 8);
            if let Some(place) = read.get_mut(down).and_then(|row| row.get_mut(across)).filter(|_| *set) {
                *place = true;
            }
        }
    }
    read
}

/// 灰色の字の行の、字の箱。
#[derive(Clone, Debug)]
pub struct Cell {
    /// 字の並びの番号 (一行の中の一続きの字)。
    pub run: usize,
    /// 箱の [列, 行]。
    pub cell: [Range<i64>; 2],
}

/// 字の箱の、上の行の端と下の行。
#[derive(Clone, Copy, Debug)]
pub struct Edges {
    /// 左の列。
    pub left: i64,
    /// 列の数。
    pub width: usize,
    /// 上の行。
    pub top: i64,
    /// 下の行。
    pub bottom: i64,
}

impl Edges {
    /// 箱の [列, 行]。
    #[must_use]
    pub fn cell(self) -> [Range<i64>; 2] {
        let right = match i64::try_from(self.width) {
            Ok(width) => self.left.saturating_add(width),
            Err(std::num::TryFromIntError { .. }) => i64::MAX,
        };
        [self.left..right, self.top..self.bottom.saturating_add(1)]
    }
}

/// 描ける所。大きさ `size` の絵の、切り抜き `limits` の中。
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// 切り抜きの [列, 行] の [始め, 終わり)。無い向きは絞らない。
    pub limits: [Option<(i64, i64)>; 2],
    /// 絵の [幅, 高さ]。
    pub size: [u32; 2],
}

impl Seen {
    /// 箱 `cell` の全てが描ける所にあるか。
    #[must_use]
    pub fn holds(&self, cell: &[Range<i64>; 2]) -> bool {
        cell.iter().zip(self.limits).zip(self.size).all(|((cell, limit), side)| {
            let (from, to) = limit.absent(Absent::Omitted, (0, i64::from(side)));
            cell.start >= from.max(0) && cell.end <= to.min(i64::from(side))
        })
    }

    /// 描ける所からはみ出す箱を持つ並びの番号。
    #[must_use]
    pub fn cut(&self, cells: &[Option<Cell>]) -> Vec<usize> {
        let mut runs = Vec::new();
        for held in cells {
            if let Some(held) = held
                && !self.holds(&held.cell)
            {
                runs.push(held.run);
            }
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, Edges, Seen, misread};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn a_narrow_letter_takes_every_fourth_row(rows in (1usize..=8).prop_flat_map(|width| prop::collection::vec(prop::collection::vec(any::<bool>(), width), 1..40))) {
            let read = misread(&rows);
            for (line, row) in read.iter().enumerate() {
                let expected = if line % 4 == 0 { rows.get(line / 4).cloned() } else { Some(vec![false; row.len()]) };
                prop_assert_eq!(Some(row.clone()), expected);
            }
        }

        #[test]
        fn the_letter_keeps_its_box(rows in (0usize..40).prop_flat_map(|width| prop::collection::vec(prop::collection::vec(any::<bool>(), width), 0..40))) {
            let read = misread(&rows);
            let shape: Vec<usize> = read.iter().map(Vec::len).collect();
            let kept: Vec<usize> = rows.iter().map(Vec::len).collect();
            prop_assert_eq!(shape, kept);
        }
    }

    proptest! {
        #[test]
        fn a_run_is_cut_when_one_of_its_boxes_leaves_the_picture(left in -8i64..8, width in 1i64..8, side in 1u32..8) {
            let seen = Seen { limits: [None, None], size: [side, side] };
            let cell = Cell { run: 3, cell: [left..left.saturating_add(width), 0..1] };
            let inside = left >= 0 && left.saturating_add(width) <= i64::from(side);
            prop_assert_eq!(seen.holds(&cell.cell), inside);
            let expected = if inside { Vec::new() } else { vec![3] };
            prop_assert_eq!(seen.cut(&[None, Some(cell)]), expected);
        }
    }

    proptest! {
        #[test]
        fn the_box_of_a_letter_covers_its_rows_and_columns(left in -100i64..100, width in 0usize..100, top in -100i64..100, below in 0i64..100) {
            let bottom = top.saturating_add(below);
            let [across, down] = Edges { left, width, top, bottom }.cell();
            let start = across.start;
            prop_assert_eq!((start, across.count()), (left, width));
            prop_assert!(down.start == top && down.end == bottom.saturating_add(1));
        }
    }
}
