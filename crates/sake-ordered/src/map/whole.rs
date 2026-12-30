//! 鍵を比べずにできる、表の全体の操作。

use super::*;

impl<K, V> BTreeMap<K, V> {
    /// # 契約
    /// - 後: 空の表 (確保しない) @test(random_operations_match_the_standard_map)
    #[must_use]
    pub const fn new() -> Self {
        Self { head: Vec::new(), more: Vec::new() }
    }

    /// # 契約
    /// - 後: 行の数 @test(random_operations_match_the_standard_map)
    #[flux_rs::spec(fn(&Self) -> usize)]
    #[must_use]
    pub fn len(&self) -> usize {
        self.more.iter().fold(self.head.len(), |sum, rows| sum.saturating_add(rows.len()))
    }

    /// # 契約
    /// - 後: 行が無ければ真 @test(random_operations_match_the_standard_map)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.head.is_empty()
    }

    /// # 契約
    /// - 後: 空の表 @test(random_operations_match_the_standard_map)
    pub fn clear(&mut self) {
        self.head.clear();
        self.more.clear();
    }

    /// 番号 `chunk` の区切り。
    ///
    /// # 契約
    /// - 後: `chunk` が 0 か区切りの外なら `head`、他は `more` のその区切り @test(random_operations_match_the_standard_map)
    #[flux_rs::spec(fn(&Self, usize) -> &Vec<(K, V)>)]
    pub(super) fn chunk(&self, chunk: usize) -> &Vec<(K, V)> {
        chunk.checked_sub(1).and_then(|at| self.more.get(at)).absent(Absent::PastEnd, &self.head)
    }

    /// 番号 `chunk` の区切り。
    ///
    /// # 契約
    /// - 後: `chunk` が 0 か区切りの外なら `head`、他は `more` のその区切り @test(random_operations_match_the_standard_map)
    #[flux_rs::spec(fn(&mut Self, usize) -> &mut Vec<(K, V)>)]
    pub(super) fn chunk_mut(&mut self, chunk: usize) -> &mut Vec<(K, V)> {
        chunk.checked_sub(1).and_then(|at| self.more.get_mut(at)).absent(Absent::PastEnd, &mut self.head)
    }

    /// 位置 `place` の行を外し、空になった区切りを捨てる。
    ///
    /// # 契約
    /// - 拒む: 位置に行が無ければ `None`
    /// - 後: 外した行 @test(random_operations_match_the_standard_map)
    pub(super) fn take(&mut self, place: Place) -> Option<(K, V)> {
        let rows = self.chunk_mut(place.chunk);
        if place.row >= rows.len() {
            return None;
        }
        let row = rows.remove(place.row);
        if rows.is_empty() {
            self.drop_empty();
        }
        Some(row)
    }

    /// 空の区切りを捨て、`head` が空なら次の区切りを `head` にする。
    ///
    /// # 契約
    /// - 後: `more` に空の区切りが無く、`head` が空なのは表が空のときだけ @test(random_operations_match_the_standard_map)
    pub(super) fn drop_empty(&mut self) {
        self.more.retain(|rows| !rows.is_empty());
        if self.head.is_empty() && !self.more.is_empty() {
            self.head = self.more.remove(0);
        }
    }

    /// # 契約
    /// - 後: 行を鍵の順に巡る @test(random_operations_match_the_standard_map) @test(iterators_go_both_ways)
    pub fn iter(&self) -> Iter<'_, K, V> {
        Rows { front: self.head.iter(), middle: self.more.iter(), back: [].iter() }
    }

    /// # 契約
    /// - 後: 行を鍵の順に巡り、値を変えられる @test(iterators_go_both_ways)
    pub fn iter_mut(&mut self) -> IterMut<'_, K, V> {
        Rows { front: self.head.iter_mut(), middle: self.more.iter_mut(), back: [].iter_mut() }
    }

    /// # 契約
    /// - 後: 鍵を順に巡る @test(random_operations_match_the_standard_map)
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + Clone {
        self.iter().map(|(key, _)| key)
    }

    /// # 契約
    /// - 後: 値を鍵の順に巡る @test(random_operations_match_the_standard_map)
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> + Clone {
        self.iter().map(|(_, value)| value)
    }

    /// # 契約
    /// - 後: 値を鍵の順に巡り、変えられる @test(iterators_go_both_ways)
    pub fn values_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut V> {
        self.iter_mut().map(|(_, value)| value)
    }

    /// # 契約
    /// - 後: 鍵を順に渡す @test(iterators_go_both_ways)
    pub fn into_keys(self) -> impl DoubleEndedIterator<Item = K> {
        self.into_iter().map(|(key, _)| key)
    }

    /// # 契約
    /// - 後: 値を鍵の順に渡す @test(iterators_go_both_ways)
    pub fn into_values(self) -> impl DoubleEndedIterator<Item = V> {
        self.into_iter().map(|(_, value)| value)
    }

    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 鍵の最も小さい行 @test(random_operations_match_the_standard_map)
    #[must_use]
    pub fn first_key_value(&self) -> Option<(&K, &V)> {
        self.iter().next()
    }

    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 鍵の最も大きい行 @test(random_operations_match_the_standard_map)
    #[must_use]
    pub fn last_key_value(&self) -> Option<(&K, &V)> {
        self.iter().next_back()
    }

    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 鍵の最も小さい行を外して返す @test(random_operations_match_the_standard_map)
    pub fn pop_first(&mut self) -> Option<(K, V)> {
        self.take(Place { chunk: 0, row: 0 })
    }

    /// # 契約
    /// - 後: `keep` が真を返す行だけを残す (鍵の順に一度ずつ問う) @test(random_operations_match_the_standard_map)
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        for rows in iter::once(&mut self.head).chain(&mut self.more) {
            let mut at: usize = 0;
            while let Some(row) = rows.get_mut(at) {
                let (key, value) = parts(row);
                if keep(key, value) {
                    at = at.saturating_add(1);
                } else {
                    rows.remove(at);
                }
            }
        }
        self.drop_empty();
    }
}
