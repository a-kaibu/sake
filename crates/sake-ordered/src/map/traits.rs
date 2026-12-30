//! 表の、比べ方・作り方・渡り歩き方の決まり。

use super::*;

impl<K, V> Default for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 空の表 @test(random_operations_match_the_standard_map)
    fn default() -> Self {
        Self::new()
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 標準の対応表と同じ書き方 @test(equality_order_and_text_match_the_standard_map)
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

// 区切りの切れ目は同じ行でも操作の順で違うので、比べるのも印を作るのも行の並びで行う。
impl<K: PartialEq, V: PartialEq> PartialEq for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行の並びが同じなら真 @test(equality_order_and_text_match_the_standard_map)
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl<K: Eq, V: Eq> Eq for BTreeMap<K, V> {}

impl<K: PartialOrd, V: PartialOrd> PartialOrd for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行の並びの辞書順 @test(equality_order_and_text_match_the_standard_map)
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        self.iter().partial_cmp(other.iter())
    }
}

impl<K: Ord, V: Ord> Ord for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行の並びの辞書順 @test(equality_order_and_text_match_the_standard_map)
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.iter().cmp(other.iter())
    }
}

impl<K: Hash, V: Hash> Hash for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行の数と行の並びだけで決まる (等しい表は同じ) @test(equality_order_and_text_match_the_standard_map)
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.len().hash(state);
        self.iter().for_each(|row| row.hash(state));
    }
}

impl<K: Ord, V> Extend<(K, V)> for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行を順に [`BTreeMap::insert`] で入れる @test(random_operations_match_the_standard_map)
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, rows: I) {
        for (key, value) in rows {
            self.insert(key, value);
        }
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行を順に入れた表 (同じ鍵は後の値) @test(random_operations_match_the_standard_map)
    fn from_iter<I: IntoIterator<Item = (K, V)>>(rows: I) -> Self {
        let mut map = Self::new();
        map.extend(rows);
        map
    }
}

impl<K: Ord, V, const N: usize> From<[(K, V); N]> for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行を順に入れた表 (同じ鍵は後の値) @test(equality_order_and_text_match_the_standard_map)
    #[flux_rs::spec(fn([(K, V); N]) -> Self)]
    fn from(rows: [(K, V); N]) -> Self {
        rows.into_iter().collect()
    }
}

impl<K, V> IntoIterator for BTreeMap<K, V> {
    type Item = (K, V);
    type IntoIter = IntoIter<K, V>;

    /// # 契約
    /// - 後: 行を鍵の順に渡す @test(iterators_go_both_ways)
    fn into_iter(self) -> IntoIter<K, V> {
        Rows { front: self.head.into_iter(), middle: self.more.into_iter(), back: Vec::new().into_iter() }
    }
}

impl<'a, K, V> IntoIterator for &'a BTreeMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;

    /// # 契約
    /// - 後: [`BTreeMap::iter`] @test(iterators_go_both_ways)
    fn into_iter(self) -> Iter<'a, K, V> {
        self.iter()
    }
}

impl<'a, K, V> IntoIterator for &'a mut BTreeMap<K, V> {
    type Item = (&'a K, &'a mut V);
    type IntoIter = IterMut<'a, K, V>;

    /// # 契約
    /// - 後: [`BTreeMap::iter_mut`] @test(iterators_go_both_ways)
    fn into_iter(self) -> IterMut<'a, K, V> {
        self.iter_mut()
    }
}
