//! ハンドルと、それで呼ぶ効果 (guest/d3dxfxclone.golden)。
//!
//! 実機のハンドルは効果の中の引数を指すので、別の効果 (複製の元など) に渡した引数とパスのハンドルは、そのハンドルの
//! 持ち主を読み書きする。

use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use super::{EffectCase, Screen, refused};
use crate::effect::lookup::Item;

/// 持ち主を決めたハンドル。
#[derive(Clone, Copy, Debug)]
pub(super) struct Addressed {
    on: ComObject,
    handle: u32,
}

impl Addressed {
    /// 呼び出しが読み書きする効果。
    pub const fn on(self) -> ComObject {
        self.on
    }

    /// ハンドル (NULL か、名前の文字列の番地のこともある)。
    pub const fn handle(self) -> u32 {
        self.handle
    }
}

impl Screen<'_> {
    /// `this` に渡した `handle` の持ち主。どの効果のハンドルでもなければ `this`。
    pub(super) fn addressed(&mut self, this: ComObject, handle: u32) -> Result<Addressed, Halt> {
        self.effect(this)?;
        let found = self.effects.each.iter().filter(|(_, effect)| effect.references != 0).find_map(|(&address, effect)| {
            let item = effect.table.item(handle.checked_sub(effect.handles)?)?;
            (handle != 0).then_some((ComObject(address), item))
        });
        let on = match found {
            Some((owner, Item::Parameter(_) | Item::Pass(_))) => owner,
            // 別の効果のテクニックのハンドルで何が選ばれるかは測っていない。
            Some((owner, Item::Technique(_))) if owner != this => return Err(refused(EffectCase::UnmeasuredHandle)),
            Some((_, Item::Technique(_))) | None => this,
        };
        Ok(Addressed { on, handle })
    }
}
