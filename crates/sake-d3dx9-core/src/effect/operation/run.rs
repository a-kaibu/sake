//! Begin、BeginPass、CommitChanges、EndPass、End (guest/d3dxfxapply.golden、guest/d3dxfxsave.golden)。
//!
//! End はパスの中でも受け付け、パスは残るので次の EndPass は成功する。状態を保存する Begin と End は [`super::saving`] の
//! ブロックで現在の値を覚えて戻す。OnLostDevice はブロックと [`super::lost`] のテクスチャを返す。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::lost;
use super::manager::Opening;
use super::saving::{self, Coverage, Saving};
use super::script::Item;
use super::values::{done, invalid};
use super::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::apply::calls::Call;
use crate::effect::apply::{Grouping, Lighting, Planner, Refusal};
use crate::effect::{Effect, Pass};

/// Begin のフラグの全て (状態、シェーダー、サンプラーを保存しない)。
const FLAGS: u32 = 7;

/// Begin の後の状態。
#[derive(Debug, Default, Save)]
pub struct Run {
    begun: bool,
    /// Begin のフラグ。
    flags: u32,
    pub(super) pass: Option<u32>,
    pub(super) lighting: Lighting,
    pub(super) opening: Opening,
    /// 記録の中でブロックを広げられた時に覚える、テクニックと範囲。
    pub(super) growing: Option<(u32, Coverage)>,
}

impl Run {
    /// テクニックを確かめる時の、状態を保存する Begin の後。
    pub(super) fn validating() -> Self {
        Self { begun: true, ..Self::default() }
    }

    /// BeginPass の成り行きを置く。
    ///
    /// @test(effect::tests::a_pass_answers_the_first_failure)
    #[cfg(test)]
    pub(crate) const fn open(&mut self, opening: Opening) {
        self.opening = opening;
    }

    /// Begin と End の間か。
    pub(super) const fn begun(&self) -> bool {
        self.begun
    }
}

/// 今のテクニックのパスの数。
pub(super) fn passes(effect: &Effect) -> u32 {
    let found = effect.table.techniques.get(sake_num::host_len(effect.technique));
    found.and_then(|technique| sake_num::len32(technique.passes.len())).absent(Absent::NotFound, 0)
}

/// 今のテクニックの `number` 番のパス。
pub(super) fn pass(effect: &Effect, number: u32) -> Option<Pass> {
    effect.table.techniques.get(sake_num::host_len(effect.technique))?.passes.get(sake_num::host_len(number)).cloned()
}

pub(super) fn broken(refusal: Refusal) -> Halt {
    refused(match refusal {
        Refusal::Broken => EffectCase::BrokenEffect,
        Refusal::Unmeasured => EffectCase::UnmeasuredState,
    })
}

/// 呼ぶ順の `items` を、次に呼ぶ順の逆に並べる。
fn script(effect: &mut Effect, items: Vec<Item>) {
    effect.script.extend(items.into_iter().rev());
}

/// 今のテクニックの、パスの状態の書く所と、残りの組の中身。
fn covered(effect: &Effect) -> Result<(Coverage, Vec<Call>, Vec<Call>), Halt> {
    let planner = Planner { table: &effect.table, values: &effect.values, created: &effect.created, grouping: Grouping::Passing };
    let technique = effect.table.techniques.get(sake_num::host_len(effect.technique)).ok_or(refused(EffectCase::BrokenEffect))?;
    let mut coverage = Coverage::default();
    let mut rest = Vec::new();
    let mut every = Vec::new();
    for pass in &technique.passes {
        coverage.state(&planner.stated(pass).map_err(broken)?);
        let calls = planner.pass(pass, &mut Lighting::default()).map_err(broken)?;
        every.extend(calls.iter().cloned());
        for call in calls {
            if !matches!(call, Call::Sampler(..) | Call::VertexShader(_) | Call::PixelShader(_) | Call::Constant { .. }) {
                rest.push(call);
            }
        }
    }
    Ok((coverage, rest, every))
}

/// ブロックを扱う時。
#[derive(Clone, Copy)]
pub(super) enum Moment {
    Begin,
    /// BeginPass。OnLostDevice が返したブロックを作り直す。
    Pass,
    End,
}

/// 今の Begin のフラグで、ブロックを扱う呼び出し (呼ぶ順)。
pub(super) fn saving(effect: &mut Effect, moment: Moment) -> Result<Vec<Item>, Halt> {
    let (initial, rest, every) = covered(effect)?;
    let technique = effect.technique;
    let coverage = effect.coverage.get(&technique).copied().absent(Absent::Unset, initial);
    let saving = Saving { technique, flags: effect.run.flags, coverage: &coverage, rest: &rest };
    let items = match moment {
        Moment::Begin => {
            // 残りの組を記録する Begin は、全てのパスの書く所まで、記録の中で他の組を広げる。
            let mut wider = coverage;
            let grown = wider.grow(&every);
            let (items, nested) = saving.begin(&effect.blocks, (&wider, &grown));
            effect.run.growing = nested.then_some((technique, wider));
            items
        }
        Moment::Pass => saving.keep(&effect.blocks),
        Moment::End => saving.end(&effect.blocks),
    };
    effect.coverage.insert(technique, coverage);
    Ok(items)
}

/// パスの呼び出し (`commit` は書いた引数を使うものだけ) を並べて、書いた語を送り直したことにする。
fn apply(screen: &mut Screen<'_>, this: ComObject, number: u32, commit: bool) -> Result<Begun, Halt> {
    let effect = screen.effect(this)?;
    let found = pass(effect, number).ok_or(refused(EffectCase::BrokenEffect))?;
    if !effect.overwritten.is_empty() {
        for reached in effect.table.reached(&found).map_err(broken)? {
            effect.untouched(reached)?;
        }
    }
    let planner = Planner { table: &effect.table, values: &effect.values, created: &effect.created, grouping: Grouping::Passing };
    let calls = if commit { planner.commit(&found, &mut effect.run.lighting) } else { planner.pass(&found, &mut effect.run.lighting) };
    let calls = calls.map_err(broken)?;
    effect.values.settle();
    let mut items = if commit { Vec::new() } else { saving(effect, Moment::Pass)? };
    if !commit {
        items.extend(grown(effect, &calls)?);
    }
    items.extend(calls.into_iter().map(Item::Pass));
    script(effect, items);
    Ok(Begun::Run { effect: this.0, answer: 0 })
}

/// BeginPass の呼び出し `calls` がブロックの範囲の外を書くなら、ブロックを作り直す呼び出し。
pub(super) fn grown(effect: &mut Effect, calls: &[Call]) -> Result<Vec<Item>, Halt> {
    let technique = effect.technique;
    let Some(mut coverage) = effect.coverage.get(&technique).copied().filter(|_| effect.run.begun) else { return Ok(Vec::new()) };
    let groups = coverage.grow(calls);
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let rest = covered(effect)?.1;
    let items = Saving { technique, flags: effect.run.flags, coverage: &coverage, rest: &rest }.grow(&groups);
    effect.coverage.insert(technique, coverage);
    Ok(items)
}

/// ID3DXEffect::Begin。
#[derive(Debug)]
pub struct Begin;

impl Function for Begin {
    type Args = (ComObject, Va, Flags);

    fn begin(screen: &mut Screen<'_>, (this, out, Flags(flags)): Self::Args) -> Result<Begun, Halt> {
        if flags > FLAGS {
            return Err(refused(EffectCase::BeginFlags));
        }
        let effect = screen.effect(this)?;
        let count = passes(effect);
        effect.run = Run { begun: true, flags, ..Run::default() };
        effect.values.abandon();
        let items = saving(effect, Moment::Begin)?;
        script(effect, items);
        if out.get() != 0 {
            screen.guest.write(out, &count.to_le_bytes())?;
        }
        Ok(Begun::Run { effect: this.0, answer: 0 })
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
        effect.run.opening = Opening::Accepted;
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
        let effect = screen.effect(this)?;
        if !core::mem::replace(&mut effect.run.begun, false) {
            return Ok(done());
        }
        let items = saving(effect, Moment::End)?;
        script(effect, items);
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}

/// ID3DXEffect::OnLostDevice。状態のブロックを返し (次の Begin で作り直す)、D3DPOOL_DEFAULT のテクスチャを手放す。
#[derive(Debug)]
pub struct OnLostDevice;

impl Function for OnLostDevice {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        effect.coverage = BTreeMap::new();
        let saving::Dropped { state, probe } = saving::dropped(&effect.blocks);
        let textures = lost::inspections(effect)?;
        let items = probe.into_iter().chain(state).chain(textures).collect();
        script(effect, items);
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}

/// ID3DXEffect::OnResetDevice。
#[derive(Debug)]
pub struct OnResetDevice;

impl Function for OnResetDevice {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        screen.effect(this)?;
        Ok(done())
    }
}
