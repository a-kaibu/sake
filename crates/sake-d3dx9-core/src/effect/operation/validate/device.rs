//! テクニックを確かめる時の装置の呼び出しと、その並べ方 (guest/d3dxfxvalid.golden)。

use sake_save::Save;

use super::super::run::{self, Moment, Run};
use super::super::saving::{Action, Group, Role, Slot};
use super::super::script::Item;
use super::super::{EffectCase, refused};
use crate::effect::apply::{Grouping, Planner};
use crate::effect::apply::calls::Call;
use crate::effect::{Effect, Shader};
use crate::sprite::operation::{Given, Method};
use sake_winapi::step::Halt;

mod elements;

/// IUnknown の AddRef の欄。
const ADD_REF: u32 = 1;
/// IUnknown の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DDevice9 の GetDeviceCaps の欄。
const GET_DEVICE_CAPS: u32 = 7;
/// IDirect3DDevice9 の ValidateDevice の欄。
const VALIDATE_DEVICE: u32 = 70;
/// IDirect3DDevice9 の CreateVertexDeclaration の欄。
const CREATE_VERTEX_DECLARATION: u32 = 86;
/// IDirect3DDevice9 の SetVertexDeclaration の欄。
const SET_VERTEX_DECLARATION: u32 = 87;
/// D3DCAPS9 のバイト数。
const CAPS_BYTES: usize = 304;

/// 頂点シェーダーと画素シェーダーを外した状態を覚えるブロックの場所。
const PROBE: Slot = Slot { technique: 0, group: Group::Probe, role: Role::Kept };

/// 頂点の宣言。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Declared {
    /// 効果が持ち続ける、確かめる前に置くもの。
    Probe,
    /// パスの頂点シェーダーの入力に合わせた、置いてすぐ手放すもの。
    Pass,
}

/// 確かめる時だけの呼び出しと手順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Check {
    /// パスの状態を渡し、失敗を見る。
    Checked(Call),
    /// ValidateDevice。失敗を見る。
    ValidateDevice,
    /// GetDeviceCaps (テクスチャを置くたび)。
    Caps,
    /// CreateVertexDeclaration。
    Create(Declared, Vec<u8>),
    /// SetVertexDeclaration。
    Set(Declared),
    /// 頂点の宣言の AddRef。
    Hold(Declared),
    /// 頂点の宣言の Release。
    Drop(Declared),
    /// パスを通す (装置は呼ばず、呼び出しを並べる)。
    Pass(u32),
    /// ここから装置を戻す (装置は呼ばない)。
    Restore,
    /// 確かめ終えた (装置は呼ばない)。
    Validated,
}

/// 装置を呼ばない手順を一つ進めた結果。
pub(super) enum Internal {
    /// 次は装置の呼び出しか、何も無い。
    Done,
    /// 一つ進めた。
    Again,
    /// 一つのテクニックを確かめ終えた。
    Validated,
}

const fn object(effect: &Effect, which: Declared) -> Option<u32> {
    match which {
        Declared::Probe => effect.probe,
        Declared::Pass => effect.declared,
    }
}

impl Check {
    /// 呼ぶもの。装置を呼ばない手順は `None`。
    pub(in crate::effect::operation) fn method(&self, effect: &Effect) -> Option<Method> {
        let call = |object, slot, args| Method { object, slot, args, frees: None };
        Some(match self {
            Self::Checked(apply) => apply.method(effect.device),
            Self::ValidateDevice => call(effect.device, VALIDATE_DEVICE, vec![Given::Block(vec![0; 4])]),
            Self::Caps => call(effect.device, GET_DEVICE_CAPS, vec![Given::Block(vec![0; CAPS_BYTES])]),
            Self::Create(_, elements) => {
                call(effect.device, CREATE_VERTEX_DECLARATION, vec![Given::Block(elements.clone()), Given::Block(vec![0; 4])])
            }
            Self::Set(which) => call(effect.device, SET_VERTEX_DECLARATION, vec![Given::Value(object(effect, *which)?)]),
            Self::Hold(which) => call(object(effect, *which)?, ADD_REF, Vec::new()),
            Self::Drop(which) => call(object(effect, *which)?, RELEASE, Vec::new()),
            Self::Pass(_) | Self::Restore | Self::Validated => return None,
        })
    }
}

fn push(effect: &mut Effect, items: Vec<Item>) {
    effect.script.extend(items.into_iter().rev());
}

/// 頂点シェーダーと画素シェーダーを外し、テクスチャ座標の宣言を置く呼び出し。初めは、戻すためのブロックを作る。
fn cleared(effect: &Effect) -> Vec<Item> {
    let bare = || {
        [Item::Check(Check::Set(Declared::Probe)), Item::Apply(Call::VertexShader(0)), Item::Apply(Call::PixelShader(0))]
    };
    let mut items = Vec::new();
    if effect.probe.is_none() {
        items.push(Item::Check(Check::Create(Declared::Probe, elements::probe())));
        items.push(Item::BeginRecord);
        items.extend(bare());
        items.push(Item::EndRecord(PROBE));
    }
    items.push(Item::Block(PROBE, Action::Capture));
    items.extend(bare());
    items
}

/// 確かめるテクニックの呼び出しを並べる。
pub(super) fn start(effect: &mut Effect) -> Result<(), Halt> {
    let technique = effect.validation.as_ref().ok_or(refused(EffectCase::BrokenEffect))?.technique;
    effect.technique = technique;
    effect.run = Run::validating();
    let mut items = cleared(effect);
    items.extend(run::saving(effect, Moment::Begin)?);
    items.extend((0..run::passes(effect)).map(|number| Item::Check(Check::Pass(number))));
    items.push(Item::Check(Check::Restore));
    items.extend(run::saving(effect, Moment::End)?);
    items.push(Item::Block(PROBE, Action::Apply));
    items.push(Item::Check(Check::Validated));
    push(effect, items);
    Ok(())
}

/// パス `number` の呼び出しを並べる。頂点シェーダーには入力に合う宣言を置き、テクスチャの前に能力を聞く。
fn passed(effect: &mut Effect, number: u32) -> Result<(), Halt> {
    let pass = run::pass(effect, number).ok_or(refused(EffectCase::BrokenEffect))?;
    let planner = Planner { table: &effect.table, values: &effect.values, created: &effect.created, grouping: Grouping::Validating };
    let calls = planner.pass(&pass, &mut effect.run.lighting).map_err(run::broken)?;
    let mut items = run::grown(effect, &calls)?;
    for call in calls {
        match (&call, &pass.vertex) {
            (Call::VertexShader(_), Shader::Code(shader)) => {
                let code = &effect.table.shaders.get(sake_num::host_len(*shader)).ok_or(refused(EffectCase::BrokenEffect))?.code;
                let inputs = elements::inputs(code).ok_or(refused(EffectCase::UnmeasuredState))?;
                let made = [Check::Create(Declared::Pass, inputs), Check::Set(Declared::Pass), Check::Drop(Declared::Pass)];
                items.extend(made.map(Item::Check));
            }
            (Call::VertexShader(_), _) => {
                let back = [Check::Hold(Declared::Probe), Check::Set(Declared::Probe), Check::Drop(Declared::Probe)];
                items.extend(back.map(Item::Check));
            }
            (Call::Texture(..), _) => items.push(Item::Check(Check::Caps)),
            _ => {}
        }
        items.push(Item::Check(Check::Checked(call)));
    }
    items.push(Item::Check(Check::ValidateDevice));
    push(effect, items);
    Ok(())
}

/// 装置を呼ばない手順を一つ進める。
pub(super) fn internal(effect: &mut Effect) -> Result<Internal, Halt> {
    if matches!(effect.script.last(), Some(Item::Check(Check::ValidateDevice | Check::Pass(_)))) && effect.validation.as_ref().is_some_and(|validation| validation.result != 0) {
        restore(effect);
        return Ok(Internal::Again);
    }
    let Some(Item::Check(check @ (Check::Pass(_) | Check::Restore | Check::Validated))) = effect.script.last() else {
        return Ok(Internal::Done);
    };
    let check = check.clone();
    effect.script.pop();
    match check {
        Check::Pass(number) => passed(effect, number)?,
        Check::Validated => return Ok(Internal::Validated),
        Check::Restore | Check::Checked(_) | Check::ValidateDevice | Check::Caps | Check::Create(..) | Check::Set(_) | Check::Hold(_) | Check::Drop(_) => {}
    }
    Ok(Internal::Again)
}

/// 残りのパスを飛ばして、装置を戻す呼び出しに進む。
fn restore(effect: &mut Effect) {
    while let Some(item) = effect.script.pop() {
        if item == Item::Check(Check::Restore) {
            break;
        }
    }
}

/// 装置が `result` の失敗を返した。状態を渡す呼び出しの失敗では、そのパスの残りは呼ぶ。後の ValidateDevice とパスは飛ばし、
/// 最初の失敗の値を答える。
pub(in crate::effect::operation) const fn failed(effect: &mut Effect, result: u32) {
    if let Some(validation) = effect.validation.as_mut()
        && validation.result == 0
    {
        validation.result = result;
    }
}
