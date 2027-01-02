//! ハンドルと、それで呼ぶ効果 (guest/d3dxfxclone.golden)。
//!
//! 実機のハンドルは効果の中の引数を指すので、別の効果 (複製の元など) に渡した引数とパスのハンドルは、そのハンドルの
//! 持ち主を読み書きする。

use sake_winapi::args::ComObject;
use sake_winapi::step::Halt;

use super::{EffectCase, Screen, refused};
use crate::effect::lookup::Item;
use crate::effect::written::{Loan, Record};

/// 別の効果の引数を書いている間の借り。
#[derive(Debug, sake_save::Save)]
pub struct Borrowed {
    caller: u32,
    owner: u32,
    loan: Loan,
}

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
        let found = self.pointed_by(handle);
        let on = match found {
            Some((owner, Item::Parameter(_) | Item::Pass(_))) => owner,
            // 別の効果のテクニックのハンドルで何が選ばれるかは測っていない。
            Some((owner, Item::Technique(_))) if owner != this => return Err(refused(EffectCase::UnmeasuredHandle)),
            Some((_, Item::Technique(_))) | None => this,
        };
        if on != this {
            self.borrow(this, on)?;
        }
        Ok(Addressed { on, handle })
    }

    /// `caller` が `owner` の引数を書く間、記録するかを `caller` に合わせる。
    pub(super) fn borrow(&mut self, caller: ComObject, owner: ComObject) -> Result<(), Halt> {
        let recording = self.effect(caller)?.values.recording();
        let loan = self.effect(owner)?.values.lend(recording);
        self.effects.borrowed.push(Borrowed { caller: caller.0, owner: owner.0, loan });
        Ok(())
    }

    /// 最後の借りを返し、その間の記録を呼んだ効果に移す。
    pub(super) fn repay(&mut self) -> Result<(), Halt> {
        let Some(Borrowed { caller, owner, loan }) = self.effects.borrowed.pop() else { return Ok(()) };
        let records = self.effect(ComObject(owner))?.values.give_back(loan);
        let caller = self.effect(ComObject(caller))?;
        for record in records {
            // 記録中だった時だけ呼び出しが残る。
            let kept = caller.values.call(Record::Foreign { on: owner, record: Box::new(record) });
            debug_assert!(kept.is_none());
        }
        Ok(())
    }

    /// `handle` を持つ効果と、その指すもの。
    fn pointed_by(&self, handle: u32) -> Option<(ComObject, Item)> {
        for (&address, effect) in &self.effects.each {
            if effect.references == 0 || handle == 0 {
                continue;
            }
            let Some(number) = handle.checked_sub(effect.handles) else { continue };
            if let Some(item) = effect.table.item(number) {
                return Some((ComObject(address), item));
            }
        }
        None
    }

    /// `handle` が `this` でない効果のテクニックなら、その番号。
    pub(super) fn technique_elsewhere(&self, this: ComObject, handle: u32) -> Option<u32> {
        match self.pointed_by(handle) {
            Some((owner, Item::Technique(index))) if owner != this => Some(index),
            Some(_) | None => None,
        }
    }
}
