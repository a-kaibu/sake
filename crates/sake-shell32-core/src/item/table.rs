//! 項目のオブジェクトの表と参照の数。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::Item;

/// 項目の IUnknown のポインタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alias {
    /// 項目のオブジェクト。
    pub object: u32,
    /// IUnknown のポインタ。
    pub pointer: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Held {
    references: u32,
    item: Item,
    /// 隠しのフォルダーの項目から親をたどって作った (親も隠しの属性を答える)。
    hidden_below: bool,
    /// IUnknown として渡すポインタ (問われるまで作らない)。
    unknown: Option<u32>,
}

/// 項目のオブジェクト。
#[derive(Debug, Default, Save)]
pub struct Items {
    objects: BTreeMap<u32, Held>,
    /// IUnknown のポインタから項目へ。
    unknowns: BTreeMap<u32, u32>,
}

impl Items {
    /// 番地 `object` の新しい項目 (参照 1)。
    pub fn open(&mut self, object: u32, item: Item) {
        self.objects.insert(object, Held { references: 1, item, hidden_below: false, unknown: None });
    }

    /// ポインタ `pointer` (IShellItem か IUnknown) の項目のオブジェクト。作っていなければ `None`。
    #[must_use]
    pub fn object_of(&self, pointer: u32) -> Option<u32> {
        let object = self.unknowns.get(&pointer).copied().absent(Absent::NotFound, pointer);
        self.objects.contains_key(&object).then_some(object)
    }

    /// オブジェクト `object` の項目。
    #[must_use]
    pub fn item(&self, object: u32) -> Option<&Item> {
        self.objects.get(&object).map(|held| &held.item)
    }

    /// オブジェクト `object` が、隠しのフォルダーの親として作った項目か。
    #[must_use]
    pub fn hidden_below(&self, object: u32) -> bool {
        self.objects.get(&object).is_some_and(|held| held.hidden_below)
    }

    /// オブジェクト `object` を、隠しのフォルダーの親として作った項目にする。
    pub fn inherit_hidden(&mut self, object: u32) -> Option<()> {
        self.objects.get_mut(&object)?.hidden_below = true;
        Some(())
    }

    /// 項目の IUnknown のポインタ (作っていなければ `None`)。
    #[must_use]
    pub fn unknown_of(&self, object: u32) -> Option<u32> {
        self.objects.get(&object)?.unknown
    }

    /// 項目の IUnknown のポインタを覚える。
    pub fn name_unknown(&mut self, Alias { object, pointer }: Alias) -> Option<()> {
        self.objects.get_mut(&object)?.unknown = Some(pointer);
        self.unknowns.insert(pointer, object);
        Some(())
    }

    /// 参照を一つ増やし、増やした後の数。作っていないか数があふれれば `None`。
    pub fn add_reference(&mut self, object: u32) -> Option<u32> {
        let held = self.objects.get_mut(&object)?;
        held.references = held.references.checked_add(1)?;
        Some(held.references)
    }

    /// 参照を一つ減らし、残りの数と、0 になって空けるポインタ。作っていなければ `None`。
    pub fn release(&mut self, object: u32) -> Option<(u32, Vec<u32>)> {
        let held = self.objects.get_mut(&object)?;
        held.references = held.references.checked_sub(1)?;
        let (left, unknown) = (held.references, held.unknown);
        if left != 0 {
            return Some((left, Vec::new()));
        }
        self.objects.remove(&object);
        if let Some(unknown) = unknown {
            self.unknowns.remove(&unknown);
        }
        Some((0, std::iter::once(object).chain(unknown).collect()))
    }
}
