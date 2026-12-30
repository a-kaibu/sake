//! 区画の番地から引く、参照を数える d3dx9 の COM の物。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use super::refused;
use crate::cases::D3dx9Case;

/// 物の無いポインタで呼んだときの使い方を持つ物。
pub trait Counted: Copy {
    /// 表に無いポインタの使い方。
    const FOREIGN: D3dx9Case;
}

/// 区画の番地からの物と、その参照の数。
#[derive(Debug, Save)]
pub struct Table<T>(BTreeMap<u32, (u32, T)>);

impl<T> Default for Table<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T: Counted> Table<T> {
    /// 参照 1 の物 `value` を区画 `face` に置く。
    pub(super) fn insert(&mut self, face: u32, value: T) {
        self.0.insert(face, (1, value));
    }

    /// 区画 `this` の物。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ [`Counted::FOREIGN`]
    /// - 後: 置いた物 @test(super::constants::tests::a_table_lives_from_creation_to_release)
    pub(super) fn found(&self, this: ComObject) -> Result<T, Halt> {
        self.0.get(&this.0).map(|(_, value)| *value).ok_or_else(|| refused(T::FOREIGN))
    }

    /// 区画 `this` の物の書き換えられる形。
    pub(super) fn value_mut(&mut self, this: ComObject) -> Result<&mut T, Halt> {
        let (_, value) = self.0.get_mut(&this.0).ok_or_else(|| refused(T::FOREIGN))?;
        Ok(value)
    }

    /// 参照を一つ増やし、増やした後の数。
    pub(super) fn add(&mut self, this: ComObject) -> Result<u32, Halt> {
        let (refs, _) = self.0.get_mut(&this.0).ok_or_else(|| refused(T::FOREIGN))?;
        *refs = refs.checked_add(1).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        Ok(*refs)
    }

    /// 参照を一つ減らした残り。0 になったら表から外して、置いていた物も返す。
    pub(super) fn release(&mut self, this: ComObject) -> Result<(u32, Option<T>), Halt> {
        let (refs, value) = self.0.get_mut(&this.0).ok_or_else(|| refused(T::FOREIGN))?;
        *refs = refs.saturating_sub(1);
        if *refs != 0 {
            return Ok((*refs, None));
        }
        let value = *value;
        self.0.remove(&this.0);
        Ok((0, Some(value)))
    }
}
