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
///
/// 篩型で絞らない: 番号の上限は `rows` の長さ (標準の二分探索の答えで、読む側は `get` で確かめる)
#[flux_rs::spec(fn(&[(K, V)], &Q) -> Result<usize, usize>)]
fn find<K: Borrow<Q>, V, Q: Ord + ?Sized>(rows: &[(K, V)], key: &Q) -> Result<usize, usize> {
    rows.binary_search_by(|(known, _)| known.borrow().cmp(key))
}

impl<K, V> BTreeMap<K, V> {
    /// # 契約
    /// - 後: 空の表 (確保しない) @test(random_operations_match_the_standard_map)
    #[must_use]
    pub const fn new() -> Self {
        Self { head: Vec::new(), more: Vec::new() }
    }

    /// # 契約
    /// - 後: 行の数 @test(random_operations_match_the_standard_map)
    ///
    /// 篩型で絞らない: 行の数はどの値でも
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
    /// - 変える: self
    pub fn clear(&mut self) {
        self.head.clear();
        self.more.clear();
    }

    /// 番号 `chunk` の区切り。
    ///
    /// # 契約
    /// - 後: `chunk` が 0 か区切りの外なら `head`、他は `more` のその区切り @test(random_operations_match_the_standard_map)
    ///
    /// 篩型で絞らない: 区切りの外の番号も受ける (`head` を答える)
    #[flux_rs::spec(fn(&Self, usize) -> &Vec<(K, V)>)]
    fn chunk(&self, chunk: usize) -> &Vec<(K, V)> {
        match chunk.checked_sub(1).and_then(|at| self.more.get(at)) {
            Some(rows) => rows,
            None => &self.head,
        }
    }

    /// 番号 `chunk` の区切り。
    ///
    /// # 契約
    /// - 後: `chunk` が 0 か区切りの外なら `head`、他は `more` のその区切り @test(random_operations_match_the_standard_map)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 区切りの外の番号も受ける (`head` を答える)
    #[flux_rs::spec(fn(&mut Self, usize) -> &mut Vec<(K, V)>)]
    fn chunk_mut(&mut self, chunk: usize) -> &mut Vec<(K, V)> {
        match chunk.checked_sub(1).and_then(|at| self.more.get_mut(at)) {
            Some(rows) => rows,
            None => &mut self.head,
        }
    }

    /// 位置 `place` の行を外し、空になった区切りを捨てる。
    ///
    /// # 契約
    /// - 拒む: 位置に行が無ければ `None`
    /// - 後: 外した行 @test(random_operations_match_the_standard_map)
    /// - 変える: self
    fn take(&mut self, place: Place) -> Option<(K, V)> {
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
    /// - 変える: self
    fn drop_empty(&mut self) {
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
    /// - 変える: self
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
    /// - 変える: self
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
    /// - 変える: self
    pub fn pop_first(&mut self) -> Option<(K, V)> {
        self.take(Place { chunk: 0, row: 0 })
    }

    /// # 契約
    /// - 後: `keep` が真を返す行だけを残す (鍵の順に一度ずつ問う) @test(random_operations_match_the_standard_map)
    /// - 変える: self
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
    ///
    /// 篩型で絞らない: 番号の上限は `more` の長さ (読む側は外の番号でも `head` を読む)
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
    /// - 変える: self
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
    /// - 変える: self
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
    /// - 変える: self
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
    /// - 変える: self
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        let (place, found) = self.seek(key);
        if found { self.take(place).map(|(_, value)| value) } else { None }
    }

    /// # 契約
    /// - 後: 鍵 `key` の行を入れるか変えるための口 @test(entries_match_the_standard_map)
    /// - 変える: self
    pub const fn entry(&mut self, key: K) -> Entry<'_, K, V> {
        Entry { map: self, key }
    }

    /// # 契約
    /// - 後: `other` の行を全て移し (同じ鍵は `other` の値)、`other` を空にする @test(random_operations_match_the_standard_map)
    /// - 変える: self, other
    pub fn append(&mut self, other: &mut Self) {
        self.extend(mem::take(other));
    }

    /// # 契約
    /// - 後: 鍵が `key` 以上の行を外して別の表にし、それを返す @test(random_operations_match_the_standard_map)
    /// - 変える: self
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
    /// - 変える: self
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

/// 鍵一つの行を入れるか変えるための口 ([`BTreeMap::entry`])。
///
/// 有る値も区切りから外して入れ直す (panic も `unsafe` も無しに借りを返すため) ので、引くたびに値を二度写す。
/// 大きい値はコンパイルを拒む:
///
/// ```compile_fail
/// let mut map = sake_ordered::BTreeMap::<u32, [u8; 4096]>::new();
/// map.entry(1).or_insert([0; 4096]);
/// ```
///
/// ```
/// let mut map = sake_ordered::BTreeMap::<u32, Box<[u8; 4096]>>::new();
/// map.entry(1).or_insert_with(|| Box::new([0; 4096]));
/// ```
#[derive(Debug)]
pub struct Entry<'a, K, V> {
    map: &'a mut BTreeMap<K, V>,
    key: K,
}

impl<'a, K: Ord, V> Entry<'a, K, V> {
    /// # 契約
    /// - 後: 鍵の値。無ければ `value` を入れてその値 @test(entries_match_the_standard_map)
    pub fn or_insert(self, value: V) -> &'a mut V {
        self.or_insert_with(|| value)
    }

    /// # 契約
    /// - 後: 鍵の値。無ければ `make` の答えを入れてその値 (有れば `make` を呼ばない) @test(entries_match_the_standard_map)
    pub fn or_insert_with(self, make: impl FnOnce() -> V) -> &'a mut V {
        match self.or_try_insert_with(|| Ok::<V, core::convert::Infallible>(make())) {
            Ok(value) => value,
            Err(never) => match never {},
        }
    }

    /// # 契約
    /// - 拒む: 鍵が無く `make` が断れば、その答え (表は変えない)
    /// - 後: 鍵の値。無ければ `make` の値を入れてその値 (有れば `make` を呼ばない) @test(entries_match_the_standard_map)
    pub fn or_try_insert_with<E>(self, make: impl FnOnce() -> Result<V, E>) -> Result<&'a mut V, E> {
        const { assert!(core::mem::size_of::<V>() <= ENTRY_VALUE_BYTES, "entry は有る値も動かすので、大きい値は Box に入れる") };
        let Self { map, key } = self;
        let (place, found) = map.seek(&key);
        let (Place { chunk, row }, pair) = if found {
            (place, map.chunk_mut(place.chunk).remove(place.row))
        } else {
            let value = make()?;
            (map.room(place), (key, value))
        };
        let (_, value) = map.chunk_mut(chunk).insert_mut(row, pair);
        Ok(value)
    }

    /// # 契約
    /// - 後: 鍵の値。無ければ既定の値を入れてその値 @test(entries_match_the_standard_map)
    pub fn or_default(self) -> &'a mut V
    where
        V: Default,
    {
        self.or_insert_with(V::default)
    }
}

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
    /// - 変える: f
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
    /// - 変える: state
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.len().hash(state);
        self.iter().for_each(|row| row.hash(state));
    }
}

impl<K: Ord, V> Extend<(K, V)> for BTreeMap<K, V> {
    /// # 契約
    /// - 後: 行を順に [`BTreeMap::insert`] で入れる @test(random_operations_match_the_standard_map)
    /// - 変える: self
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

#[cfg(test)]
mod tests;
