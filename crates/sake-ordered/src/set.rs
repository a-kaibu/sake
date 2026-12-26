//! 集合 [`BTreeSet`]: 値の無い [`BTreeMap`]。

use core::borrow::Borrow;
use core::fmt;
use core::ops::RangeBounds;

use crate::iter::{IntoIter, Iter};
use crate::map::BTreeMap;

/// 順に並ぶ集合。
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BTreeSet<T> {
    rows: BTreeMap<T, ()>,
}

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
    rows: Rows,
}

impl<Rows: Iterator<Item: Pair>> Iterator for Keys<Rows> {
    type Item = <Rows::Item as Pair>::Key;

    /// # 契約
    /// - 後: 残りの初めの要素。無ければ `None` @test(random_operations_match_the_standard_set)
    /// - 変える: self
    #[flux_rs::trusted_impl]
    fn next(&mut self) -> Option<Self::Item> {
        self.rows.next().map(Pair::key)
    }

    /// # 契約
    /// - 後: 中の表の反復子の見積もり @test(iterators_go_both_ways)
    ///
    /// 篩型で絞らない: 行の数はどの値でも
    #[flux_rs::spec(fn(&Self) -> (usize, Option<usize>))]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.rows.size_hint()
    }
}

/// 集合の要素のうち、もう一つの集合にもあるもの (`shared`) か、無いものを順に巡る。
#[must_use = "反復子は進めるまで何もしない"]
#[derive(Clone, Debug)]
pub struct Against<'a, T> {
    own: Keys<Iter<'a, T, ()>>,
    other: &'a BTreeSet<T>,
    shared: bool,
}

impl<'a, T: Ord> Iterator for Against<'a, T> {
    type Item = &'a T;

    /// # 契約
    /// - 後: 残りのうち、当てはまる初めの要素。無ければ `None` @test(set_operations_match_the_standard_set)
    /// - 変える: self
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
    /// - 変える: self
    fn next_back(&mut self) -> Option<Self::Item> {
        self.rows.next_back().map(Pair::key)
    }
}

impl<T> BTreeSet<T> {
    /// # 契約
    /// - 後: 空の集合 (確保しない) @test(random_operations_match_the_standard_set)
    #[must_use]
    pub const fn new() -> Self {
        Self { rows: BTreeMap::new() }
    }

    /// # 契約
    /// - 後: 要素の数 @test(random_operations_match_the_standard_set)
    ///
    /// 篩型で絞らない: 要素の数はどの値でも
    #[flux_rs::spec(fn(&Self) -> usize)]
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// # 契約
    /// - 後: 要素が無ければ真 @test(random_operations_match_the_standard_set)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// # 契約
    /// - 後: 空の集合 @test(random_operations_match_the_standard_set)
    /// - 変える: self
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// # 契約
    /// - 後: 要素を順に巡る @test(random_operations_match_the_standard_set)
    #[must_use]
    pub fn iter(&self) -> Keys<Iter<'_, T, ()>> {
        Keys { rows: self.rows.iter() }
    }

    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 最も小さい要素 @test(random_operations_match_the_standard_set)
    #[must_use]
    pub fn first(&self) -> Option<&T> {
        self.rows.first_key_value().map(|(key, ())| key)
    }

    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 最も大きい要素 @test(random_operations_match_the_standard_set)
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.rows.last_key_value().map(|(key, ())| key)
    }

    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 最も小さい要素を外して返す @test(random_operations_match_the_standard_set)
    /// - 変える: self
    pub fn pop_first(&mut self) -> Option<T> {
        self.rows.pop_first().map(|(key, ())| key)
    }

    /// # 契約
    /// - 後: `keep` が真を返す要素だけを残す @test(random_operations_match_the_standard_set)
    /// - 変える: self
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        self.rows.retain(|key, ()| keep(key));
    }
}

impl<T: Ord> BTreeSet<T> {
    /// # 契約
    /// - 後: `key` が有れば真 @test(random_operations_match_the_standard_set)
    pub fn contains<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.rows.contains_key(key)
    }

    /// # 契約
    /// - 後: `key` を入れ、前に無かったら真 (有れば前の要素のまま) @test(random_operations_match_the_standard_set)
    /// - 変える: self
    pub fn insert(&mut self, key: T) -> bool {
        self.rows.insert(key, ()).is_none()
    }

    /// # 契約
    /// - 後: `key` を外し、有ったら真 @test(random_operations_match_the_standard_set)
    /// - 変える: self
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> bool
    where
        T: Borrow<Q>,
    {
        self.rows.remove(key).is_some()
    }

    /// # 契約
    /// - 後: self の全ての要素が `other` にあるか @test(random_operations_match_the_standard_set)
    #[must_use]
    pub fn is_subset(&self, other: &Self) -> bool {
        self.iter().all(|key| other.contains(key))
    }

    /// # 契約
    /// - 後: self にあって `other` に無い要素を小さい順に @test(set_operations_match_the_standard_set)
    #[must_use = "the result is lazy"]
    pub fn difference<'a>(&'a self, other: &'a Self) -> Against<'a, T> {
        Against { own: self.iter(), other, shared: false }
    }

    /// # 契約
    /// - 後: 両方にある要素を小さい順に @test(set_operations_match_the_standard_set)
    #[must_use = "the result is lazy"]
    pub fn intersection<'a>(&'a self, other: &'a Self) -> Against<'a, T> {
        Against { own: self.iter(), other, shared: true }
    }

    /// # 契約
    /// - 後: どちらかにある要素を小さい順に一度ずつ @test(set_operations_match_the_standard_set)
    #[must_use = "the result is lazy"]
    pub fn union<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a T> {
        let (mut left, mut right) = (self.iter().peekable(), other.iter().peekable());
        core::iter::from_fn(move || match (left.peek(), right.peek()) {
            (Some(a), Some(b)) => match a.cmp(b) {
                core::cmp::Ordering::Less => left.next(),
                core::cmp::Ordering::Greater => right.next(),
                core::cmp::Ordering::Equal => {
                    right.next();
                    left.next()
                }
            },
            (Some(_), None) => left.next(),
            _ => right.next(),
        })
    }

    /// # 契約
    /// - 後: 両方にある要素が無いか @test(set_operations_match_the_standard_set)
    #[must_use]
    pub fn is_disjoint(&self, other: &Self) -> bool {
        self.intersection(other).next().is_none()
    }

    /// # 契約
    /// - 後: `key` 以上の要素を外して別の集合にし、それを返す @test(random_operations_match_the_standard_set)
    /// - 変える: self
    #[must_use]
    pub fn split_off<Q: Ord + ?Sized>(&mut self, key: &Q) -> Self
    where
        T: Borrow<Q>,
    {
        Self { rows: self.rows.split_off(key) }
    }

    /// # 契約
    /// - 後: `other` の要素を全て移し、`other` を空にする @test(random_operations_match_the_standard_set)
    /// - 変える: self, other
    pub fn append(&mut self, other: &mut Self) {
        self.rows.append(&mut other.rows);
    }

    /// # 契約
    /// - 後: 範囲に入る要素を順に巡る @test(random_operations_match_the_standard_set)
    pub fn range<Q: Ord + ?Sized>(&self, range: impl RangeBounds<Q>) -> Keys<Iter<'_, T, ()>>
    where
        T: Borrow<Q>,
    {
        Keys { rows: self.rows.range(range) }
    }
}

impl<T> Default for BTreeSet<T> {
    /// # 契約
    /// - 後: 空の集合 @test(random_operations_match_the_standard_set)
    fn default() -> Self {
        Self::new()
    }
}

impl<T: fmt::Debug> fmt::Debug for BTreeSet<T> {
    /// # 契約
    /// - 後: 標準の集合と同じ書き方 @test(equality_order_and_text_match_the_standard_map)
    /// - 変える: f
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.rows.keys()).finish()
    }
}

impl<T: Ord> Extend<T> for BTreeSet<T> {
    /// # 契約
    /// - 後: 要素を順に入れる @test(random_operations_match_the_standard_set)
    /// - 変える: self
    fn extend<I: IntoIterator<Item = T>>(&mut self, keys: I) {
        self.rows.extend(keys.into_iter().map(|key| (key, ())));
    }
}

impl<'a, T: 'a + Ord + Copy> Extend<&'a T> for BTreeSet<T> {
    /// # 契約
    /// - 後: 写した値を足した集合 @test(set_operations_match_the_standard_set)
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, keys: I) {
        for key in keys {
            self.insert(*key);
        }
    }
}

impl<T: Ord> FromIterator<T> for BTreeSet<T> {
    /// # 契約
    /// - 後: 要素を全て入れた集合 @test(random_operations_match_the_standard_set)
    fn from_iter<I: IntoIterator<Item = T>>(keys: I) -> Self {
        let mut set = Self::new();
        set.extend(keys);
        set
    }
}

impl<T: Ord, const N: usize> From<[T; N]> for BTreeSet<T> {
    /// # 契約
    /// - 後: 要素を全て入れた集合 @test(equality_order_and_text_match_the_standard_map)
    #[flux_rs::spec(fn([T; N]) -> Self)]
    fn from(keys: [T; N]) -> Self {
        keys.into_iter().collect()
    }
}

impl<T> IntoIterator for BTreeSet<T> {
    type Item = T;
    type IntoIter = Keys<IntoIter<T, ()>>;

    /// # 契約
    /// - 後: 要素を順に渡す @test(random_operations_match_the_standard_set)
    fn into_iter(self) -> Self::IntoIter {
        Keys { rows: self.rows.into_iter() }
    }
}

impl<'a, T> IntoIterator for &'a BTreeSet<T> {
    type Item = &'a T;
    type IntoIter = Keys<Iter<'a, T, ()>>;

    /// # 契約
    /// - 後: [`BTreeSet::iter`] @test(random_operations_match_the_standard_set)
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
