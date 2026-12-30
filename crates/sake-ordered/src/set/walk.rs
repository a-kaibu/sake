//! 集合を順に渡り歩く道具。

use super::*;

/// 鍵と値の組の鍵を取る。
pub trait Pair {
    /// 鍵。
    type Key;

    /// # 契約
    /// - 後: 組の鍵 @test(random_operations_match_the_standard_set)
    fn key(self) -> Self::Key;
}

impl<K, V> Pair for (K, V) {
    type Key = K;

    /// # 契約
    /// - 後: 組の鍵 @test(random_operations_match_the_standard_set)
    fn key(self) -> K {
        self.0
    }
}

/// 要素を順に巡る。`Rows` は中の表の反復子。
#[derive(Clone, Debug)]
pub struct Keys<Rows> {
    pub(super) rows: Rows,
}

impl<Rows: Iterator<Item: Pair>> Iterator for Keys<Rows> {
    type Item = <Rows::Item as Pair>::Key;

    /// # 契約
    /// - 後: 残りの初めの要素。無ければ `None` @test(random_operations_match_the_standard_set)
    #[flux_rs::trusted_impl]
    fn next(&mut self) -> Option<Self::Item> {
        self.rows.next().map(Pair::key)
    }

    /// # 契約
    /// - 後: 中の表の反復子の見積もり @test(iterators_go_both_ways)
    #[flux_rs::spec(fn(&Self) -> (usize, Option<usize>))]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.rows.size_hint()
    }
}

/// 集合の要素のうち、もう一つの集合にもあるもの (`shared`) か、無いものを順に巡る。
#[must_use = "反復子は進めるまで何もしない"]
#[derive(Clone, Debug)]
pub struct Against<'a, T> {
    pub(super) own: Keys<Iter<'a, T, ()>>,
    pub(super) other: &'a BTreeSet<T>,
    pub(super) shared: bool,
}

impl<'a, T: Ord> Iterator for Against<'a, T> {
    type Item = &'a T;

    /// # 契約
    /// - 後: 残りのうち、当てはまる初めの要素。無ければ `None` @test(set_operations_match_the_standard_set)
    #[flux_rs::trusted_impl]
    fn next(&mut self) -> Option<&'a T> {
        loop {
            let key = self.own.next()?;
            if self.other.contains(key) == self.shared {
                return Some(key);
            }
        }
    }
}

impl<Rows: DoubleEndedIterator<Item: Pair>> DoubleEndedIterator for Keys<Rows> {
    /// # 契約
    /// - 後: 残りの終わりの要素。無ければ `None` @test(random_operations_match_the_standard_set)
    fn next_back(&mut self) -> Option<Self::Item> {
        self.rows.next_back().map(Pair::key)
    }
}
