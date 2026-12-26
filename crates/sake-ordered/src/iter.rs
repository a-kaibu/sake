//! 行を鍵の順に巡る反復子 [`Rows`]。先頭の区切り・間の区切り・末尾の区切りの三つに分けて持ち、両側から進める。
//! 行を借りるもの・値を変えられるもの・使い切るものは、巡る配列の借り方だけが違う。

use alloc::vec::{self, Vec};
use core::slice;

/// 行の鍵の借りと、値の変えられる借り。
///
/// # 契約
/// - 後: 行の鍵と値 @test(iterators_go_both_ways)
/// - 変える: row
pub(crate) const fn parts<K, V>(row: &mut (K, V)) -> (&K, &mut V) {
    (&row.0, &mut row.1)
}

/// 配列の中の行 (鍵と値の組、またはその借り) を、鍵と値に分ける。
pub trait Row {
    /// 鍵と値の組。鍵は変えられない。
    type Split;

    /// # 契約
    /// - 後: 行の鍵と値 @test(iterators_go_both_ways)
    fn split(self) -> Self::Split;
}

impl<'a, K, V> Row for &'a (K, V) {
    type Split = (&'a K, &'a V);

    /// # 契約
    /// - 後: 鍵と値の借り @test(iterators_go_both_ways)
    fn split(self) -> Self::Split {
        (&self.0, &self.1)
    }
}

impl<'a, K, V> Row for &'a mut (K, V) {
    type Split = (&'a K, &'a mut V);

    /// # 契約
    /// - 後: 鍵の借りと、値の変えられる借り @test(iterators_go_both_ways)
    #[flux_rs::trusted_impl]
    fn split(self) -> Self::Split {
        let (key, value) = self;
        (key, value)
    }
}

impl<K, V> Row for (K, V) {
    type Split = Self;

    /// # 契約
    /// - 後: そのまま @test(iterators_go_both_ways)
    fn split(self) -> Self {
        self
    }
}

/// 行を順に巡る。`Part` は一つの区切りの行の反復子、`Chunks` は区切りの反復子。
#[must_use = "反復子は進めるまで何もしない"]
#[derive(Clone, Debug)]
pub struct Rows<Part, Chunks> {
    pub(crate) front: Part,
    pub(crate) middle: Chunks,
    pub(crate) back: Part,
}

/// 行を借りて巡る ([`crate::BTreeMap::iter`]・[`crate::BTreeMap::range`])。
pub type Iter<'a, K, V> = Rows<slice::Iter<'a, (K, V)>, slice::Iter<'a, Vec<(K, V)>>>;
/// 値を変えられる形で巡る ([`crate::BTreeMap::iter_mut`]・[`crate::BTreeMap::range_mut`])。
pub type IterMut<'a, K, V> = Rows<slice::IterMut<'a, (K, V)>, slice::IterMut<'a, Vec<(K, V)>>>;
/// 表を使い切って行を渡す。
pub type IntoIter<K, V> = Rows<vec::IntoIter<(K, V)>, vec::IntoIter<Vec<(K, V)>>>;

impl<Part, Chunks> Iterator for Rows<Part, Chunks>
where
    Part: ExactSizeIterator<Item: Row>,
    Chunks: ExactSizeIterator<Item: IntoIterator<Item = Part::Item, IntoIter = Part>>,
{
    type Item = <Part::Item as Row>::Split;

    /// # 契約
    /// - 後: 残りの初めの行。無ければ `None` @test(iterators_go_both_ways)
    /// - 変える: self
    #[flux_rs::trusted_impl]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(row) = self.front.next() {
                return Some(row.split());
            }
            let Some(rows) = self.middle.next() else {
                return self.back.next().map(Row::split);
            };
            self.front = rows.into_iter();
        }
    }

    /// # 契約
    /// - 後: 間の区切りは空でないので、下限は両端の行と間の区切りの数の和。間の区切りが無ければ上限も同じ @test(iterators_go_both_ways)
    ///
    /// 篩型で絞らない: 行の数はどの値でも (足してあふれる数の行はメモリに置けない)
    #[flux_rs::spec(fn(&Self) -> (usize, Option<usize>))]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let ends = self.front.len().saturating_add(self.back.len());
        let chunks = self.middle.len();
        (ends.saturating_add(chunks), if chunks == 0 { Some(ends) } else { None })
    }
}

impl<Part, Chunks> DoubleEndedIterator for Rows<Part, Chunks>
where
    Part: ExactSizeIterator<Item: Row> + DoubleEndedIterator,
    Chunks: ExactSizeIterator<Item: IntoIterator<Item = Part::Item, IntoIter = Part>> + DoubleEndedIterator,
{
    /// # 契約
    /// - 後: 残りの終わりの行。無ければ `None` @test(iterators_go_both_ways)
    /// - 変える: self
    fn next_back(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(row) = self.back.next_back() {
                return Some(row.split());
            }
            let Some(rows) = self.middle.next_back() else {
                return self.front.next_back().map(Row::split);
            };
            self.back = rows.into_iter();
        }
    }
}
