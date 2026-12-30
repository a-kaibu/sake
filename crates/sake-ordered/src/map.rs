//! 対応表 [`BTreeMap`]。

use alloc::vec::Vec;
use core::borrow::Borrow;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter;
use core::mem;
use core::ops::{Bound, RangeBounds};

use sake_num::{Absent, OrAbsent as _};
use crate::{ENTRY_VALUE_BYTES, FIRST_ROWS, capacity};
use crate::iter::{IntoIter, Iter, IterMut, Rows, parts};
mod entry;
pub use entry::Entry;
mod whole;
mod traits;

/// 鍵の順に並ぶ対応表。
///
/// 行は `head` と `more` の区切りを順につないだ並びで、鍵は狭義に増える。`more` の区切りはどれも空でなく、`head` が空なのは
/// 表が空のときだけ。どの区切りも [`capacity`] 行を超えない。
#[derive(Clone)]
pub struct BTreeMap<K, V> {
    head: Vec<(K, V)>,
    more: Vec<Vec<(K, V)>>,
}

/// 行の位置: 区切りの番号 (0 が `head`、n が `more` の n - 1 番目) と、その中の行の番号。
#[derive(Clone, Copy, Debug)]
struct Place {
    chunk: usize,
    row: usize,
}

/// 並んだ行 `rows` の中で鍵 `key` の行を探す。
///
/// # 契約
/// - 拒む: 無ければ、入れるべき行の番号の `Err`
/// - 後: 鍵が `key` の行の番号 @test(random_operations_match_the_standard_map)
#[flux_rs::spec(fn(&[(K, V)], &Q) -> Result<usize, usize>)]
fn find<K: Borrow<Q>, V, Q: Ord + ?Sized>(rows: &[(K, V)], key: &Q) -> Result<usize, usize> {
    rows.binary_search_by(|(known, _)| known.borrow().cmp(key))
}

impl<K: Ord, V> BTreeMap<K, V> {
    /// 鍵が `below` を満たす行の後ろの位置。`below` は並びの前の方で真、後ろの方で偽。
    ///
    /// # 契約
    /// - 後: `below` が偽になる初めの行の位置。無ければ最後の区切りの終わり @test(random_operations_match_the_standard_map) @test(ranges_match_the_standard_map)
    fn after(&self, below: impl Fn(&K) -> bool) -> Place {
        // 初めの鍵が `below` を満たす最後の区切りに、境がある。
        let chunk = self.more.partition_point(|rows| rows.first().is_some_and(|(key, _)| below(key)));
        let row = self.chunk(chunk).partition_point(|(key, _)| below(key));
        Place { chunk, row }
    }

    /// 鍵 `key` の行が有るならそれを持ち、無いなら入れるべき区切りの番号。
    ///
    /// # 契約
    /// - 後: 初めの鍵が `key` 以下の最後の区切り。無ければ `head` @test(random_operations_match_the_standard_map)
    #[flux_rs::spec(fn(&Self, &Q) -> usize)]
    fn chunk_of<Q: Ord + ?Sized>(&self, key: &Q) -> usize
    where
        K: Borrow<Q>,
    {
        // 小さい表はほとんど区切りが一つだけなので、探す前に答える。
        if self.more.is_empty() {
            return 0;
        }
        self.more.partition_point(|rows| rows.first().is_some_and(|(first, _)| first.borrow() <= key))
    }

    /// 鍵 `key` の行の位置と、有るか。無ければ、入れるべき位置。
    ///
    /// # 契約
    /// - 後: 鍵が `key` 以上の初めの行の位置と、その鍵が `key` か。前の区切りの終わりに入れられるときはそこを指す @test(random_operations_match_the_standard_map)
    fn seek<Q: Ord + ?Sized>(&self, key: &Q) -> (Place, bool)
    where
        K: Borrow<Q>,
    {
        let chunk = self.chunk_of(key);
        let (row, found) = match find(self.chunk(chunk), key) {
            Ok(row) => (row, true),
            Err(row) => (row, false),
        };
        (Place { chunk, row }, found)
    }

    /// 位置 `place` に行を一つ入れられるように空ける。区切りが一杯なら割る。
    ///
    /// # 契約
    /// - 前: `place` は [`BTreeMap::seek`] が答えた、行を入れるべき位置。答えた位置へすぐに行を入れる (入れるまで空の区切りが残りうる) @caller
    /// - 後: 行を入れるべき位置。その区切りは上限に届いていない @test(random_operations_match_the_standard_map) @test(a_chunk_never_holds_more_than_its_capacity)
    fn room(&mut self, place: Place) -> Place {
        let rows = self.chunk_mut(place.chunk);
        // 始めの確保は一度にまとめる (4・8 と伸ばすと、行が少ない表でも確保が重なる。標準の B 木の葉は 11 行分を一度に確保する)。
        if rows.capacity() == 0 {
            rows.reserve_exact(FIRST_ROWS.min(capacity::<(K, V)>()));
        }
        let full = rows.len();
        if full < capacity::<(K, V)>() {
            return place;
        }
        // 終わりに足す (ハンドルのように増えていく鍵) なら前の区切りを一杯のまま残し、他は半分に割る。
        let split = if place.row >= full { full } else { full / 2 };
        let tail = rows.split_off(split);
        self.more.insert(place.chunk, tail);
        if place.row > split || split == full {
            Place { chunk: place.chunk.saturating_add(1), row: place.row.saturating_sub(split) }
        } else {
            place
        }
    }

    /// # 契約
    /// - 拒む: 鍵が無ければ `None`
    /// - 後: 鍵 `key` の値 @test(random_operations_match_the_standard_map)
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.get_key_value(key).map(|(_, value)| value)
    }

    /// # 契約
    /// - 拒む: 鍵が無ければ `None`
    /// - 後: 鍵 `key` の行 @test(random_operations_match_the_standard_map)
    pub fn get_key_value<Q: Ord + ?Sized>(&self, key: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q>,
    {
        let rows = self.chunk(self.chunk_of(key));
        let (key, value) = rows.get(find(rows, key).ok()?)?;
        Some((key, value))
    }

    /// # 契約
    /// - 拒む: 鍵が無ければ `None`
    /// - 後: 鍵 `key` の値 (変えられる) @test(random_operations_match_the_standard_map)
    pub fn get_mut<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        let chunk = self.chunk_of(key);
        let rows = self.chunk_mut(chunk);
        let row = find(rows, key).ok()?;
        let row = rows.get_mut(row)?;
        Some(&mut row.1)
    }

    /// # 契約
    /// - 後: 鍵 `key` の行が有れば真 @test(random_operations_match_the_standard_map)
    pub fn contains_key<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.seek(key).1
    }

    /// # 契約
    /// - 拒む: しない (`None` は前の値が無いことを表す)
    /// - 後: 鍵 `key` の値を `value` にし、前の値。無かったら `None` (有れば鍵は前のまま) @test(random_operations_match_the_standard_map)
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let (place, found) = self.seek(&key);
        if found {
            let row = self.chunk_mut(place.chunk).get_mut(place.row)?;
            return Some(mem::replace(&mut row.1, value));
        }
        let Place { chunk, row } = self.room(place);
        self.chunk_mut(chunk).insert(row, (key, value));
        None
    }

    /// # 契約
    /// - 拒む: 鍵が無ければ `None`
    /// - 後: 鍵 `key` の行を外し、その値 @test(random_operations_match_the_standard_map)
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let (place, found) = self.seek(key);
        if found { self.take(place).map(|(_, value)| value) } else { None }
    }

    /// # 契約
    /// - 後: 鍵 `key` の行を入れるか変えるための口 @test(entries_match_the_standard_map)
    pub const fn entry(&mut self, key: K) -> Entry<'_, K, V> {
        Entry { map: self, key }
    }

    /// # 契約
    /// - 後: `other` の行を全て移し (同じ鍵は `other` の値)、`other` を空にする @test(random_operations_match_the_standard_map)
    pub fn append(&mut self, other: &mut Self) {
        self.extend(mem::take(other));
    }

    /// # 契約
    /// - 後: 鍵が `key` 以上の行を外して別の表にし、それを返す @test(random_operations_match_the_standard_map)
    #[must_use]
    pub fn split_off<Q: Ord + ?Sized>(&mut self, key: &Q) -> Self
    where
        K: Borrow<Q>,
    {
        let (place, _) = self.seek(key);
        let more = self.more.split_off(place.chunk);
        let mut rest = Self { head: self.chunk_mut(place.chunk).split_off(place.row), more };
        rest.drop_empty();
        self.drop_empty();
        rest
    }

    /// 鍵の範囲の両端の位置。
    ///
    /// # 契約
    /// - 後: 範囲の初めの行の位置と、最後の行の次の位置 (逆の範囲なら同じ位置) @test(ranges_match_the_standard_map)
    fn span<Q: Ord + ?Sized>(&self, range: &impl RangeBounds<Q>) -> (Place, Place)
    where
        K: Borrow<Q>,
    {
        let from = match range.start_bound() {
            Bound::Unbounded => Place { chunk: 0, row: 0 },
            Bound::Included(key) => self.after(|known| known.borrow() < key),
            Bound::Excluded(key) => self.after(|known| known.borrow() <= key),
        };
        let to = match range.end_bound() {
            Bound::Unbounded => Place { chunk: self.more.len(), row: self.chunk(self.more.len()).len() },
            Bound::Included(key) => self.after(|known| known.borrow() <= key),
            Bound::Excluded(key) => self.after(|known| known.borrow() < key),
        };
        if (to.chunk, to.row) < (from.chunk, from.row) { (from, from) } else { (from, to) }
    }

    /// # 契約
    /// - 後: 鍵が範囲に入る行を順に巡る (逆の範囲なら何も巡らない) @test(ranges_match_the_standard_map)
    pub fn range<Q: Ord + ?Sized>(&self, range: impl RangeBounds<Q>) -> Iter<'_, K, V>
    where
        K: Borrow<Q>,
    {
        let (from, to) = self.span(&range);
        if from.chunk == to.chunk {
            let rows = self.chunk(from.chunk).get(from.row..to.row).absent_default(Absent::PastEnd);
            return Rows { front: rows.iter(), middle: [].iter(), back: [].iter() };
        }
        Rows {
            front: self.chunk(from.chunk).get(from.row..).absent_default(Absent::PastEnd).iter(),
            middle: self.more.get(from.chunk..to.chunk.saturating_sub(1)).absent_default(Absent::PastEnd).iter(),
            back: self.chunk(to.chunk).get(..to.row).absent_default(Absent::PastEnd).iter(),
        }
    }

    /// # 契約
    /// - 後: 鍵が範囲に入る行を順に巡り、値を変えられる (逆の範囲なら何も巡らない) @test(ranges_match_the_standard_map)
    pub fn range_mut<Q: Ord + ?Sized>(&mut self, range: impl RangeBounds<Q>) -> IterMut<'_, K, V>
    where
        K: Borrow<Q>,
    {
        let (from, to) = self.span(&range);
        if from.chunk == to.chunk {
            let rows = self.chunk_mut(from.chunk).get_mut(from.row..to.row).absent_default(Absent::PastEnd);
            return Rows { front: rows.iter_mut(), middle: [].iter_mut(), back: [].iter_mut() };
        }
        // 後ろの区切りから順に切り離して、三つの部分を重ならずに借りる。
        let last = to.chunk.saturating_sub(1);
        let (before, after) = self.more.split_at_mut_checked(last).absent_default(Absent::PastEnd);
        let back = after.first_mut().and_then(|rows| rows.get_mut(..to.row)).absent_default(Absent::PastEnd).iter_mut();
        let Some(first) = from.chunk.checked_sub(1) else {
            return Rows { front: self.head.get_mut(from.row..).absent_default(Absent::PastEnd).iter_mut(), middle: before.iter_mut(), back };
        };
        let (start, middle) = before.get_mut(first..).and_then(<[Vec<(K, V)>]>::split_first_mut).map(|(start, middle)| (Some(start), middle)).absent(Absent::PastEnd, (None, Default::default()));
        Rows { front: start.and_then(|rows| rows.get_mut(from.row..)).absent_default(Absent::PastEnd).iter_mut(), middle: middle.iter_mut(), back }
    }
}

#[cfg(test)]
mod tests;
