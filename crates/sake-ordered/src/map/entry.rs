//! 鍵の場所の、有るときと無いとき。

use super::*;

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
    pub(super) map: &'a mut BTreeMap<K, V>,
    pub(super) key: K,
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
