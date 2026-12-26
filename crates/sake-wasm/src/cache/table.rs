//! 番地で引く表と、直前に引いた番地の覚え。統括はブロックを呼ぶたびに同じ番地を何度も引くので、覚えた番地は
//! 順の表を二分探索せずに引く。

use std::ops::Bound;

use sake_ordered::BTreeMap;

use crate::abi::Linked;

/// 覚える番地の数 (番地の [`Linked::slot`] の欄の数)。
const RECENT: usize = 4096;
const _: () = assert!(crate::abi::LINK_SLOTS == 4096, "覚えの長さは番地の欄の数");

/// 覚え一つ。
#[derive(Clone, Copy, Debug)]
struct Recent<A> {
    /// 番地。
    key: A,
    /// その値を置いた欄。
    place: usize,
}

/// 番地 `A` で引く値 `V` の表。値は欄に置いたまま動かさず、順の表は番地から欄を引く。
#[derive(Debug)]
pub(super) struct Table<A, V> {
    /// 番地の順の、値を置いた欄。
    places: BTreeMap<A, usize>,
    /// 値の欄。外した欄は `None`。
    values: Vec<Option<V>>,
    /// 空いた欄。
    free: Vec<usize>,
    /// 番地の欄ごとの、直前に引いた番地 (初めて覚えるときに [`RECENT`] 個を確保する)。表にある番地だけを覚える。
    recent: Vec<Option<Recent<A>>>,
}

impl<A: Linked, V> Table<A, V> {
    /// # 契約
    /// - 後: 空の表 @test(a_table_answers_like_an_ordered_map)
    pub(super) const fn new() -> Table<A, V> {
        Table { places: BTreeMap::new(), values: Vec::new(), free: Vec::new(), recent: Vec::new() }
    }

    /// # 契約
    /// - 後: 置いている値の数 @test(a_table_answers_like_an_ordered_map)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub(super) fn len(&self) -> usize {
        self.places.len()
    }

    /// 番地 `key` の覚えの欄。
    ///
    /// # 契約
    /// - 後: [`RECENT`] より小さい番号 @test(a_table_answers_like_an_ordered_map)
    fn index(key: A) -> usize {
        let slot: usize = sake_num::Clamped::clamped(key.slot());
        slot & (RECENT - 1)
    }

    /// 覚えにある番地 `key` の値の欄。
    ///
    /// # 契約
    /// - 拒む: `key` を覚えていなければ `None`
    /// - 後: `key` の値を置いた欄 @test(a_table_answers_like_an_ordered_map)
    fn recalled(&self, key: A) -> Option<usize> {
        let recent = (*self.recent.get(Self::index(key))?)?;
        (recent.key == key).then_some(recent.place)
    }

    /// # 契約
    /// - 拒む: `key` が無ければ `None`
    /// - 後: `key` の値 @test(a_table_answers_like_an_ordered_map)
    pub(super) fn get(&self, key: A) -> Option<&V> {
        let place = match self.recalled(key) {
            Some(place) => place,
            None => *self.places.get(&key)?,
        };
        self.values.get(place)?.as_ref()
    }

    /// # 契約
    /// - 拒む: `key` が無ければ `None`
    /// - 後: `key` の値 (変えられる)。引いた番地を覚える @test(a_table_answers_like_an_ordered_map)
    /// - 変える: self.recent
    pub(super) fn get_mut(&mut self, key: A) -> Option<&mut V> {
        let place = match self.recalled(key) {
            Some(place) => place,
            None => {
                let place = *self.places.get(&key)?;
                if self.recent.is_empty() {
                    self.recent = vec![None; RECENT];
                }
                if let Some(recent) = self.recent.get_mut(Self::index(key)) {
                    *recent = Some(Recent { key, place });
                }
                place
            }
        };
        self.values.get_mut(place)?.as_mut()
    }

    /// # 契約
    /// - 前: `key` は置いていない @caller
    /// - 後: `key` に `value` を置く @test(a_table_answers_like_an_ordered_map)
    /// - 変える: self
    pub(super) fn insert(&mut self, key: A, value: V) {
        let place = self.free.pop();
        let place = match place.and_then(|place| self.values.get_mut(place).map(|cell| (place, cell))) {
            Some((place, cell)) => {
                *cell = Some(value);
                place
            }
            None => {
                self.values.push(Some(value));
                self.values.len().saturating_sub(1)
            }
        };
        self.places.insert(key, place);
    }

    /// # 契約
    /// - 拒む: `key` が無ければ `None`
    /// - 後: `key` を外してその値。覚えも忘れる @test(a_table_answers_like_an_ordered_map)
    /// - 変える: self
    pub(super) fn remove(&mut self, key: A) -> Option<V> {
        let place = self.places.remove(&key)?;
        if self.recalled(key).is_some()
            && let Some(recent) = self.recent.get_mut(Self::index(key))
        {
            *recent = None;
        }
        self.free.push(place);
        self.values.get_mut(place)?.take()
    }

    /// # 契約
    /// - 後: 表を空にして、置いていた値を番地の順に返す @test(a_table_answers_like_an_ordered_map)
    /// - 変える: self
    pub(super) fn drain(&mut self) -> impl Iterator<Item = V> {
        let mut values = core::mem::take(&mut self.values);
        self.free.clear();
        self.recent.clear();
        core::mem::take(&mut self.places).into_values().filter_map(move |place| values.get_mut(place)?.take())
    }

    /// # 契約
    /// - 後: 番地の順の、番地と値 @test(a_table_answers_like_an_ordered_map)
    pub(super) fn iter(&self) -> impl Iterator<Item = (&A, &V)> {
        self.places.iter().filter_map(|(key, place)| Some((key, self.values.get(*place)?.as_ref()?)))
    }

    /// # 契約
    /// - 後: 置いている全ての値に `act` を一度ずつ @test(a_table_answers_like_an_ordered_map)
    /// - 変える: self.values
    pub(super) fn for_each<F: FnMut(A, &mut V)>(&mut self, mut act: F) {
        for (key, place) in &self.places {
            if let Some(value) = self.values.get_mut(*place).and_then(Option::as_mut) {
                act(*key, value);
            }
        }
    }

    /// `after` より後の最初の番地。無ければ最初の番地。
    ///
    /// # 契約
    /// - 拒む: 表が空なら `None`
    /// - 後: `after` を下限とする最初の番地、無ければ表の最初の番地 @test(a_table_answers_like_an_ordered_map)
    pub(super) fn following(&self, after: Bound<A>) -> Option<A> {
        self.places.range((after, Bound::Unbounded)).next().or_else(|| self.places.iter().next()).map(|(key, _)| *key)
    }
}

#[cfg(test)]
mod tests;
