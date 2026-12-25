//! 面の列ごとに読むテクセルの列の表。隣り合う列が隣り合うテクセルを読む所 (等倍で描く絵) は、テクセルの並びをそのまま混ぜられる
//! ように、続く長さも持つ。

use std::ops::Range;

/// 面の列の範囲の、読むテクセルの列。
#[derive(Debug)]
pub(super) struct Columns {
    /// 表の初めの面の列。
    first: usize,
    /// 面の列ごとの、一つだけ読むテクセルの列 (隣を混ぜる列は `None`) と、そこから 1 ずつ増えながら続く列の数。
    reads: Vec<(Option<usize>, usize)>,
}

impl Columns {
    /// 幅 `width` の面の列 `range` の表。`column` が、面の列の読むテクセルの列を答える。
    ///
    /// # 契約
    /// - 後: 面の中の `range` の列だけを持ち、続く長さは、テクセルの列が 1 ずつ増える列の数 (自分を含む) @test(runs_are_the_columns_that_step_by_one)
    ///
    /// 篩型で絞らない: 列はどの値でも (表の外は読まない)
    #[flux_rs::spec(fn<F>(std::ops::Range<usize>, u16, F) -> Self)]
    pub(super) fn of<F: Fn(u16) -> Option<usize>>(range: Range<usize>, width: u16, column: F) -> Self {
        let mut reads: Vec<(Option<usize>, usize)> = (0..width).skip(range.start).take(range.len()).map(|x| (column(x), 0)).collect();
        // 右の隣の (列, 続く長さ)。
        let mut next = (None, 0usize);
        for read in reads.iter_mut().rev() {
            let follows = read.0.is_some_and(|column| column.checked_add(1) == next.0);
            read.1 = if follows { next.1.saturating_add(1) } else { 1 };
            next = *read;
        }
        Columns { first: range.start, reads }
    }

    /// 面の列 `x` から先の、列ごとの (読むテクセルの列, 続く長さ)。
    ///
    /// # 契約
    /// - 後: 表の終わりまで。表の外なら空 @test(runs_are_the_columns_that_step_by_one)
    ///
    /// 篩型で絞らない: 列はどの値でも (表の外は空)
    #[flux_rs::spec(fn(&Self, usize) -> &[(Option<usize>, usize)])]
    pub(super) fn from(&self, x: usize) -> &[(Option<usize>, usize)] {
        x.checked_sub(self.first).and_then(|at| self.reads.get(at..)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Columns;

    proptest! {
        /// どの並びでも、続く長さは一つずつ数えたものと同じで、表の外の列は空。
        #[test]
        fn runs_are_the_columns_that_step_by_one(first in 0u16..50, picked in prop::collection::vec(prop::option::weighted(0.9, 0usize..4), 0..60), straight in any::<bool>()) {
            let texel = |at: usize| picked.get(at).copied().flatten().map(|value| if straight { at.saturating_add(value / 3) } else { value });
            let end = first.saturating_add(u16::try_from(picked.len()).unwrap());
            let columns = Columns::of(usize::from(first)..usize::from(end), end, |x| texel(usize::from(x.saturating_sub(first))));
            for at in 0..picked.len() {
                let run = (1..=61usize).find(|step| {
                    let (here, there) = (texel(at), texel(at.saturating_add(*step)));
                    here.is_none() || there != here.and_then(|here| here.checked_add(*step))
                }).unwrap();
                prop_assert_eq!(columns.from(usize::from(first).saturating_add(at)).first(), Some(&(texel(at), run)));
            }
            prop_assert!(columns.from(usize::from(end)).is_empty());
            prop_assert!(first == 0 || columns.from(usize::from(first).saturating_sub(1)).is_empty());
        }
    }
}
