//! 数の引数の読み書き (guest/d3dxfxset.golden)。失敗は D3DERR_INVALIDCALL で、何も読み書きしない。

mod arrays;
mod matrices;
mod scalars;
mod whole;

use core::ops::Range;

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

pub use arrays::{
    GetArray, GetVectorArray, SetArray, SetVectorArray, Elements, ReadArray, Reading};
pub use matrices::{
    GetMatrix, GetMatrixArray, GetMatrixPointerArray, SetMatrix, SetMatrixArray, SetMatrixPointerArray, Straight, Transposed,
};
pub use scalars::{Boolean, GetScalar, GetVector, Integer, Real, SetBool, SetFloat, SetInt, SetVector};
pub use whole::{GetValue, SetValue};
pub(super) use whole::texture;

use super::addressed::Addressed;
use super::queries::{Given, given};
use super::{Begun, EffectCase, Screen, refused};
use crate::effect::lookup::Item;
use crate::effect::values::{Kind, Shape, convert};
use crate::effect::written::Patch;
use crate::sprite::operation::INVALIDCALL;

/// 失敗の答え。
pub(super) const fn invalid() -> Begun {
    Begun::Answer(INVALIDCALL)
}

/// S_OK の答え。
pub(super) const fn done() -> Begun {
    Begun::Answer(0)
}

/// `handle` の引数の番号。NULL とどの名前でもない文字列は `None`。
pub(super) fn named(screen: &mut Screen<'_>, at: Addressed) -> Result<Option<u32>, Halt> {
    Ok(match given(screen, at)? {
        Given::Null => None,
        Given::Item(Item::Parameter(index)) => Some(index),
        Given::Item(Item::Technique(_) | Item::Pass(_)) => return Err(refused(EffectCase::UnmeasuredHandle)),
        Given::Text(text) => screen.effect(at.on())?.table.by_name(None, &text),
    })
}

/// 数の引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Target {
    /// 引数の持ち主。
    pub on: ComObject,
    /// 形。
    pub shape: Shape,
    /// 値の語の始まり。
    at: u32,
}

impl Target {
    /// 値の語の場所。
    pub fn words(&self) -> Range<usize> {
        let start = sake_num::host_len(self.at);
        start..start.saturating_add(sake_num::host_len(self.shape.words))
    }
}

/// `handle` の数の引数の形と値の場所。
pub(super) fn target(screen: &mut Screen<'_>, this: ComObject, handle: u32) -> Result<Option<Target>, Halt> {
    let at = screen.addressed(this, handle)?;
    let Some(index) = named(screen, at)? else { return Ok(None) };
    let table = &screen.effect(at.on())?.table;
    Ok(table.parameters.get(sake_num::host_len(index)).map(|found| Target { on: at.on(), shape: Shape::of(found), at: found.at }))
}

/// `target` の値の語。
pub(super) fn stored<'a>(screen: &'a mut Screen<'_>, target: &Target) -> Result<&'a [u32], Halt> {
    screen.effect(target.on)?.values.get(target.words()).ok_or(refused(EffectCase::BrokenEffect))
}

/// `target` の値の語のうち、(引数の中の場所, 語) のものを書く。引数の外の場所は書かない。
pub(super) fn storing(screen: &mut Screen<'_>, target: &Target, words: impl IntoIterator<Item = (u32, u32)>) -> Result<(), Halt> {
    let mut patches = Vec::new();
    for (index, word) in words {
        if index < target.shape.words {
            let at = target.at.checked_add(index).ok_or(refused(EffectCase::BrokenEffect))?;
            patches.push(Patch { word: at, bits: word, ..Patch::WHOLE });
        }
    }
    screen.effect(target.on)?.values.store(target.words(), patches).ok_or(refused(EffectCase::BrokenEffect))
}

/// 呼び出し側の語の場所。NULL は測っていない。
pub(super) fn pointed(at: Va) -> Result<Va, Halt> {
    if at.get() == 0 {
        return Err(refused(EffectCase::UnmeasuredArgument));
    }
    Ok(at)
}

/// `base` の `index` 語目。
pub(super) fn word_at(base: Va, index: u32) -> Result<Va, Halt> {
    let offset = index.checked_mul(4).and_then(|bytes| base.get().checked_add(bytes));
    offset.map(Va::new).ok_or(refused(EffectCase::UnmeasuredArgument))
}

/// `base` の `index` 語目を読む。
pub(super) fn read(screen: &mut Screen<'_>, base: Va, index: u32) -> Result<u32, Halt> {
    let mut bytes = [0; 4];
    screen.guest.read_into(word_at(base, index)?, &mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

/// `base` の `index` 語目に書く。
pub(super) fn write(screen: &mut Screen<'_>, base: Va, index: u32, word: u32) -> Result<(), Halt> {
    screen.guest.write(word_at(base, index)?, &word.to_le_bytes())?;
    Ok(())
}

/// 数の型の引数の語の型 (構造体は `None`)。
pub(super) fn kind(target: &Target) -> Option<(Target, Kind)> {
    target.shape.kind.filter(|_| target.shape.numeric()).map(|kind| (*target, kind))
}

/// 値の場所 `target` の語に、呼び出し側の (引数の中の場所, `from` の型の語) を引数の型にして置く。
pub(super) fn assign(screen: &mut Screen<'_>, (target, to): (&Target, Kind), given: Vec<(u32, u32)>, from: Kind) -> Result<Begun, Halt> {
    let words = given.into_iter().map(|(index, word)| (index, convert(word, from, to)));
    storing(screen, target, words)?;
    Ok(done())
}
