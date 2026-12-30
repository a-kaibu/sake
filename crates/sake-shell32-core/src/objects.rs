//! shell32 の COM のオブジェクトの表: 参照の数と、IUnknown として渡す別のポインタ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

/// オブジェクトの IUnknown のポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alias {
    /// オブジェクト。
    pub object: u32,
    /// IUnknown のポインタ。
    pub pointer: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Held<T> {
    references: u32,
    value: T,
    /// IUnknown として渡すポインタ (問われるまで作らない)。
    unknown: Option<u32>,
}

/// 番地ごとのオブジェクト。
#[derive(Debug, Save)]
pub struct Objects<T> {
    held: BTreeMap<u32, Held<T>>,
    /// IUnknown のポインタからオブジェクトへ。
    unknowns: BTreeMap<u32, u32>,
}

impl<T> Default for Objects<T> {
    fn default() -> Self {
        Self { held: BTreeMap::default(), unknowns: BTreeMap::default() }
    }
}

impl<T> Objects<T> {
    /// 番地 `object` の新しいオブジェクト (参照 1)。
    pub fn open(&mut self, object: u32, value: T) {
        self.held.insert(object, Held { references: 1, value, unknown: None });
    }

    /// ポインタ `pointer` (本来のインターフェイスか IUnknown) のオブジェクト。作っていなければ `None`。
    #[must_use]
    pub fn object_of(&self, pointer: u32) -> Option<u32> {
        let object = self.unknowns.get(&pointer).copied().absent(Absent::NotFound, pointer);
        self.held.contains_key(&object).then_some(object)
    }

    /// オブジェクト `object` の中身。
    #[must_use]
    pub fn get(&self, object: u32) -> Option<&T> {
        self.held.get(&object).map(|held| &held.value)
    }

    /// オブジェクト `object` の書き換えられる中身。
    pub fn get_mut(&mut self, object: u32) -> Option<&mut T> {
        self.held.get_mut(&object).map(|held| &mut held.value)
    }

    /// オブジェクトの IUnknown のポインタ (作っていなければ `None`)。
    #[must_use]
    pub fn unknown_of(&self, object: u32) -> Option<u32> {
        self.held.get(&object)?.unknown
    }

    /// IUnknown のポインタを覚える。
    pub fn name_unknown(&mut self, Alias { object, pointer }: Alias) -> Option<()> {
        self.held.get_mut(&object)?.unknown = Some(pointer);
        self.unknowns.insert(pointer, object);
        Some(())
    }

    /// 参照を一つ増やし、増やした後の数。作っていないか数があふれれば `None`。
    pub fn add_reference(&mut self, object: u32) -> Option<u32> {
        let held = self.held.get_mut(&object)?;
        held.references = held.references.checked_add(1)?;
        Some(held.references)
    }

    /// 参照を一つ減らし、残りの数と、0 になって空けるポインタ。作っていなければ `None`。
    pub fn release(&mut self, object: u32) -> Option<(u32, Vec<u32>)> {
        let held = self.held.get_mut(&object)?;
        held.references = held.references.checked_sub(1)?;
        let (left, unknown) = (held.references, held.unknown);
        if left != 0 {
            return Some((left, Vec::new()));
        }
        self.held.remove(&object);
        if let Some(unknown) = unknown {
            self.unknowns.remove(&unknown);
        }
        Some((0, std::iter::once(object).chain(unknown).collect()))
    }
}

#[cfg(test)]
mod tests;
