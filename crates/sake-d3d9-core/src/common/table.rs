//! Direct3D のオブジェクトの表。番地から、参照と留めの数・持ち主・私有のデータ・優先の度合い・種類を引く。
//!
//! 種類の型は DLL が決め、数え方に要ることを [`Counting`] で教える。数え方と消す順は [`super::lives`]。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::Va;

use super::Guid;
use super::lives::{Counts, Link, Objects, Refused, Remains};

/// 一つのオブジェクト。`P` は私有のデータの持ち方。
#[derive(Debug, Save)]
pub struct Object<K, P = Vec<u8>> {
    /// 見せる参照の数。
    pub refs: u32,
    /// 参照の数に現れない留めの数。
    pub pins: u32,
    /// 参照のある間、参照を一つ取っている物。
    pub owner: Option<u32>,
    /// 私有のデータ。
    pub private: BTreeMap<Guid, P>,
    /// 優先の度合い。
    pub priority: u32,
    /// 種類と状態。
    pub kind: K,
}

impl<K, P> Object<K, P> {
    /// 参照が `refs` で留めも私有のデータも無いオブジェクト。
    ///
    /// # 契約
    /// - 後: 渡した参照の数・持ち主・種類 @test(tests::a_new_object_holds_only_what_was_given)
    pub const fn new(refs: u32, owner: Option<u32>, kind: K) -> Self {
        Object { refs, pins: 0, owner, private: BTreeMap::new(), priority: 0, kind }
    }

    /// アプリが参照を持っているか。
    ///
    /// # 契約
    /// - 後: 見せる参照が 0 でなければ真 @test(tests::a_new_object_holds_only_what_was_given)
    pub const fn is_held(&self) -> bool {
        self.refs > 0
    }
}

/// 番地からオブジェクトへの表。
pub type Table<K, P = Vec<u8>> = BTreeMap<u32, Object<K, P>>;

/// 私有のデータが参照を一つ持つオブジェクト。
pub trait Held {
    /// 持つオブジェクトの番地。持たなければ `None`。
    fn referenced(&self) -> Option<u32>;
}

/// 写したバイトはオブジェクトを持たない。
impl Held for Vec<u8> {
    fn referenced(&self) -> Option<u32> {
        None
    }
}

/// 数え方に要る、種類の知ること。
pub trait Counting<P>: Sized {
    /// 数を持つ相手 (段の面のテクスチャ)。
    fn part_of(&self) -> Option<u32>;

    /// 表から外した番地 `this` のこの種類の残すもの。[`Remains::referenced`] は表が私有のデータから埋める。
    ///
    /// # Errors
    /// 消せなければ、その訳。
    fn remains(self, this: u32, table: &mut Table<Self, P>) -> Result<Remains<Va>, Refused>;
}

impl<K: Counting<P>, P: Held> Objects for Table<K, P> {
    type Memory = Va;

    fn life(&self, this: u32) -> Option<(Counts, Link)> {
        let object = self.get(&this)?;
        let link = match (object.kind.part_of(), object.owner) {
            (Some(whole), _) => Link::Part(whole),
            (None, Some(owner)) => Link::Owned(owner),
            (None, None) => Link::Alone,
        };
        Some((Counts { refs: object.refs, pins: object.pins }, link))
    }

    fn count(&mut self, this: u32, counts: Counts) {
        if let Some(object) = self.get_mut(&this) {
            Counts { refs: object.refs, pins: object.pins } = counts;
        }
    }

    fn take(&mut self, this: u32) -> Result<Remains<Va>, Refused> {
        let object = self.remove(&this).ok_or(Refused::Broken("消す Direct3D のオブジェクトが無い"))?;
        let referenced = object.private.values().filter_map(Held::referenced).collect();
        let mut remains = object.kind.remains(this, self)?;
        remains.referenced = referenced;
        Ok(remains)
    }
}

#[cfg(test)]
mod tests;
