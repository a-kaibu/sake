//! ValidateTechnique、FindNextValidTechnique、IsParameterUsed (guest/d3dxfxvalid.golden)。
//!
//! テクニックを確かめる時は、装置のシェーダーを外し、テクスチャ座標だけの頂点の宣言を置いてから、状態を保存する Begin、
//! パスごとの BeginPass と ValidateDevice、End を通す。装置が失敗を返したら残りのパスを飛ばして戻し、その値を答える。

mod device;

use sake_save::Save;
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::addressed::Addressed;
use super::queries::{Given, given};
use super::run::Run;
use super::values::{done, invalid};
use super::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::lookup::Item;

pub use device::{Check, Declared};
pub(super) use device::failed;

/// 確かめている途中のテクニック。
#[derive(Debug, Save)]
pub struct Validation {
    technique: u32,
    /// 装置の最初の失敗の値 (無ければ 0)。
    result: u32,
    /// FindNextValidTechnique が見つけたハンドルを書く番地。
    search: Option<u32>,
    /// 確かめる前に選んでいたテクニック。
    chosen: u32,
}

/// テクニックを指すハンドルか名前。どれでもなければ `None`。NULL は `null`。
fn technique(screen: &mut Screen<'_>, at: Addressed, null: Option<u32>) -> Result<Option<u32>, Halt> {
    let this = at.on();
    Ok(match given(screen, at)? {
        Given::Item(Item::Technique(index)) => Some(index),
        Given::Text(text) => screen.effect(this)?.table.technique_by_name(&text),
        Given::Null => null,
        Given::Item(Item::Parameter(_) | Item::Pass(_)) => return Err(refused(EffectCase::UnmeasuredHandle)),
    })
}

fn inside(screen: &mut Screen<'_>, this: ComObject) -> Result<bool, Halt> {
    Ok(screen.effect(this)?.run.begun())
}

/// ID3DXEffect::ValidateTechnique。
#[derive(Debug)]
pub struct ValidateTechnique;

impl Function for ValidateTechnique {
    type Args = (ComObject, Handle);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle)): Self::Args) -> Result<Begun, Halt> {
        if inside(screen, this)? {
            return Ok(invalid());
        }
        let current = screen.effect(this)?.technique;
        let at = screen.addressed(this, handle)?;
        let Some(found) = technique(screen, at, Some(current))? else { return Ok(invalid()) };
        let effect = screen.effect(this)?;
        effect.validation = Some(Validation { technique: found, result: 0, search: None, chosen: current });
        device::start(effect)?;
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}

/// ID3DXEffect::FindNextValidTechnique。
#[derive(Debug)]
pub struct FindNextValidTechnique;

impl Function for FindNextValidTechnique {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        if inside(screen, this)? {
            return Ok(invalid());
        }
        let first = if handle == 0 {
            0
        } else {
            let at = screen.addressed(this, handle)?;
            let Some(after) = technique(screen, at, None)? else { return Ok(invalid()) };
            after.saturating_add(1)
        };
        if out.get() == 0 {
            return Err(refused(EffectCase::UnmeasuredArgument));
        }
        let effect = screen.effect(this)?;
        if sake_num::host_len(first) >= effect.table.techniques.len() {
            screen.guest.write(out, &0_u32.to_le_bytes())?;
            return Ok(Begun::Answer(NONE_LEFT));
        }
        effect.validation = Some(Validation { technique: first, result: 0, search: Some(out.get()), chosen: effect.technique });
        device::start(effect)?;
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}

/// S_FALSE。
const NONE_LEFT: u32 = 1;

/// 一つのテクニックを確かめ終えた。答える値を返す。次のテクニックを確かめるなら、その呼び出しを並べて `None`。
fn finished(screen: &mut Screen<'_>, this: ComObject) -> Result<Option<u32>, Halt> {
    let effect = screen.effect(this)?;
    let Some(mut validation) = effect.validation.take() else { return Err(refused(EffectCase::BrokenEffect)) };
    effect.technique = validation.chosen;
    effect.run = Run::default();
    let Some(out) = validation.search else { return Ok(Some(validation.result)) };
    if validation.result == 0 {
        let number = effect.table.number(Item::Technique(validation.technique)).ok_or(refused(EffectCase::BrokenEffect))?;
        let handle = effect.handles.wrapping_add(number);
        screen.guest.write(Va::new(out), &handle.to_le_bytes())?;
        return Ok(Some(0));
    }
    validation.technique = validation.technique.saturating_add(1);
    validation.result = 0;
    if sake_num::host_len(validation.technique) >= effect.table.techniques.len() {
        screen.guest.write(Va::new(out), &0_u32.to_le_bytes())?;
        return Ok(Some(NONE_LEFT));
    }
    effect.validation = Some(validation);
    device::start(effect)?;
    Ok(None)
}

/// 次に呼ぶものの前にある、装置を呼ばない手順を済ませる。確かめ終えたら、答える値を返す。
pub(super) fn settle(screen: &mut Screen<'_>, this: ComObject) -> Result<Option<u32>, Halt> {
    let mut answer = None;
    while let Some(effect) = screen.effects.each.get_mut(&this.0) {
        match device::internal(effect)? {
            device::Internal::Done => break,
            device::Internal::Again => {}
            device::Internal::Validated => answer = finished(screen, this)?,
        }
    }
    Ok(answer)
}

/// ID3DXEffect::IsParameterUsed。
#[derive(Debug)]
pub struct IsParameterUsed;

impl Function for IsParameterUsed {
    type Args = (ComObject, Handle, Handle);

    fn begin(screen: &mut Screen<'_>, (this, Handle(parameter), Handle(handle)): Self::Args) -> Result<Begun, Halt> {
        let named = screen.addressed(this, parameter)?;
        // 別の効果の引数で何が答えになるかは測っていない。
        if named.on() != this {
            return Err(refused(EffectCase::UnmeasuredHandle));
        }
        let parameter = match given(screen, named)? {
            Given::Item(Item::Parameter(index)) => Some(index),
            Given::Text(text) => screen.effect(this)?.table.by_name(None, &text),
            Given::Null | Given::Item(Item::Technique(_) | Item::Pass(_)) => None,
        };
        let current = screen.effect(this)?.technique;
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let found = technique(screen, at, Some(current))?;
        let (Some(parameter), Some(found)) = (parameter, found) else { return Ok(done()) };
        let used = screen.effect(this)?.table.used(found).map_err(super::run::broken)?;
        Ok(Begun::Answer(u32::from(used.contains(&parameter))))
    }
}
