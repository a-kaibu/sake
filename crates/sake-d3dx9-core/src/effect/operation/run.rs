//! Begin、BeginPass、CommitChanges、EndPass、End (guest/d3dxfxapply.golden)。状態を保存しない Begin だけを扱う。
//!
//! End はパスの中でも受け付け、パスは残るので次の EndPass は成功する。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::script::Item;
use super::values::{done, invalid};
use super::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::apply::{Lighting, Planner, Refusal};
use crate::effect::{Effect, Pass};

/// D3DXFX_DONOTSAVESTATE。
const DO_NOT_SAVE_STATE: u32 = 1;

/// Begin の後の状態。
#[derive(Debug, Default, Save)]
pub struct Run {
    begun: bool,
    pass: Option<u32>,
    lighting: Lighting,
}

/// 今のテクニックのパスの数。
fn passes(effect: &Effect) -> u32 {
    let found = effect.table.techniques.get(sake_num::host_len(effect.technique));
    found.and_then(|technique| sake_num::len32(technique.passes.len())).absent(Absent::NotFound, 0)
}

/// 今のテクニックの `number` 番のパス。
fn pass(effect: &Effect, number: u32) -> Option<Pass> {
    effect.table.techniques.get(sake_num::host_len(effect.technique))?.passes.get(sake_num::host_len(number)).cloned()
}

/// `plan` の呼び出しを並べて、書いた語を送り直したことにする。
fn apply(screen: &mut Screen<'_>, this: ComObject, number: u32, commit: bool) -> Result<Begun, Halt> {
    let effect = screen.effect(this)?;
    let found = pass(effect, number).ok_or(refused(EffectCase::BrokenEffect))?;
    let planner = Planner { table: &effect.table, values: &effect.values, created: &effect.created };
    let calls = if commit { planner.commit(&found, &mut effect.run.lighting) } else { planner.pass(&found, &mut effect.run.lighting) };
    let calls = calls.map_err(|refusal| {
        refused(match refusal {
            Refusal::Broken => EffectCase::BrokenEffect,
            Refusal::Unmeasured => EffectCase::UnmeasuredState,
        })
    })?;
    effect.values.settle();
    // 次に呼ぶ順の逆に並べる。
    effect.script.extend(calls.into_iter().rev().map(Item::Apply));
    Ok(Begun::Run { effect: this.0, answer: 0 })
}

/// ID3DXEffect::Begin。
#[derive(Debug)]
pub struct Begin;

impl Function for Begin {
    type Args = (ComObject, Va, Flags);

    fn begin(screen: &mut Screen<'_>, (this, out, Flags(flags)): Self::Args) -> Result<Begun, Halt> {
        if flags != DO_NOT_SAVE_STATE {
            return Err(refused(EffectCase::BeginFlags));
        }
        let effect = screen.effect(this)?;
        let count = passes(effect);
        effect.run = Run { begun: true, pass: None, lighting: Lighting::default() };
        if out.get() != 0 {
            screen.guest.write(out, &count.to_le_bytes())?;
        }
        Ok(done())
    }
}

/// ID3DXEffect::BeginPass。
#[derive(Debug)]
pub struct BeginPass;

impl Function for BeginPass {
    type Args = (ComObject, Number);

    fn begin(screen: &mut Screen<'_>, (this, Number(number)): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        if !effect.run.begun || effect.run.pass.is_some() || number >= passes(effect) {
            return Ok(invalid());
        }
        effect.run.pass = Some(number);
        apply(screen, this, number, false)
    }
}

/// ID3DXEffect::CommitChanges。
#[derive(Debug)]
pub struct CommitChanges;

impl Function for CommitChanges {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let run = &screen.effect(this)?.run;
        match run.pass.filter(|_| run.begun) {
            Some(number) => apply(screen, this, number, true),
            None => Ok(done()),
        }
    }
}

/// ID3DXEffect::EndPass。
#[derive(Debug)]
pub struct EndPass;

impl Function for EndPass {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        Ok(if screen.effect(this)?.run.pass.take().is_some() { done() } else { invalid() })
    }
}

/// ID3DXEffect::End。
#[derive(Debug)]
pub struct End;

impl Function for End {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        screen.effect(this)?.run.begun = false;
        Ok(done())
    }
}
