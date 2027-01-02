//! 装置とシェーダーに、作るときと忘れるときに呼ぶもの (guest/d3dxfx.golden の呼び出しの順)。

use sake_save::Save;

use super::saving::{Action, Role, Slot};
use super::validate::{Check, Declared};
use super::{Answered, Copied, EffectCase, Gone, Next, refused};
use crate::effect::apply::calls::Call;
use crate::effect::{Effect, Effects};
use crate::sprite::operation::{Given, Method};
use sake_winapi::step::Halt;

/// IUnknown の AddRef の欄。
const ADD_REF: u32 = 1;
/// IUnknown の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DDevice9 の CreateVertexShader の欄。
const CREATE_VERTEX_SHADER: u32 = 91;
/// IDirect3DDevice9 の CreatePixelShader の欄。
const CREATE_PIXEL_SHADER: u32 = 106;
/// シェーダーの GetDevice の欄。
const GET_DEVICE: u32 = 3;
/// シェーダーの GetFunction の欄。
const GET_FUNCTION: u32 = 4;
/// IDirect3DDevice9 の BeginStateBlock の欄。
const BEGIN_STATE_BLOCK: u32 = 60;
/// IDirect3DDevice9 の EndStateBlock の欄。
const END_STATE_BLOCK: u32 = 61;
/// IDirect3DStateBlock9 の Capture の欄。
const CAPTURE: u32 = 4;
/// IDirect3DStateBlock9 の Apply の欄。
const APPLY: u32 = 5;

/// 読み戻すシェーダー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Read {
    /// この効果が作ったもの。
    Own(u32),
    /// 複製の元の効果のもの。
    Lent {
        /// [`crate::effect::Table::shaders`] の中の番号。
        index: u32,
        /// シェーダー。
        object: u32,
    },
}

/// 呼ぶもの一つ。番号は [`crate::effect::Table::shaders`] の中の場所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Item {
    /// 装置の AddRef。
    AddRef,
    /// 装置の Release。
    Release,
    /// シェーダーを作る。
    Create(u32),
    /// GetFunction で大きさを聞く。
    FunctionSize(Read),
    /// GetDevice。
    Device(Read),
    /// GetFunction で中身を読む。
    Function(Read),
    /// シェーダーの Release。
    Drop(u32),
    /// 番地のオブジェクトの AddRef。
    Hold(u32),
    /// 番地のオブジェクトの Release。
    Unhold(u32),
    /// 状態を装置に渡す (状態のブロックを作る時など)。
    Apply(Call),
    /// パスの状態を、状態マネージャーがあればそれに、無ければ装置に渡す。
    Pass(Call),
    /// BeginStateBlock。
    BeginRecord,
    /// 残りの組を記録している中の BeginStateBlock。失敗する装置では [`Item::Nested`] までを捨てる。
    Nest,
    /// [`Item::Nest`] の始めた呼び出しの終わり。
    Nested,
    /// 場所の覚えているブロックを、作り直す前の古いブロックにする。
    Retire(Slot),
    /// EndStateBlock。作ったブロックを場所に置く。
    EndRecord(Slot),
    /// 場所のブロックの方法。
    Block(Slot, Action),
    /// テクニックを確かめる時の呼び出しと手順。
    Check(Check),
    /// 文字列の写しを値の語に置く。
    Keep {
        /// 値の語の場所。
        at: u32,
        /// NUL を除く中身。
        text: Vec<u8>,
    },
}

/// 戻りで番地を受け取るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Made {
    /// シェーダー ([`crate::effect::Table::shaders`] の中の番号)。
    Shader(u32),
    /// 状態のブロック。
    Block(Slot),
    /// 頂点の宣言。
    Declaration(Declared),
    /// 失敗を見る呼び出し。
    Checked,
    /// 状態マネージャーの呼び出し。
    Managed,
    /// 記録の中の BeginStateBlock。
    Nest,
}

/// 作るときに呼ぶもの (次に呼ぶ順の逆)。装置の AddRef、シェーダーを `creation` の順に作り、番号の順に読み戻して、そのたびに装置を一つ Release する。
///
/// @test(effect::tests::the_script_makes_and_drops_each_shader_once)
pub fn created(creation: &[u32]) -> Option<Vec<Item>> {
    let count = sake_num::len32(creation.len())?;
    let mut items = vec![Item::AddRef];
    items.extend(creation.iter().copied().map(Item::Create));
    for index in 0..count {
        let read = Read::Own(index);
        items.extend([Item::FunctionSize(read), Item::Device(read), Item::Function(read), Item::Release]);
    }
    items.reverse();
    Some(items)
}

/// 忘れる時に、シェーダーとテクスチャの前と後に呼ぶもの。
#[derive(Debug, Default)]
pub struct Around {
    /// 前に呼ぶもの。
    pub before: Vec<Item>,
    /// 後に呼ぶもの。
    pub after: Vec<Item>,
}

/// 忘れるときに呼ぶもの (次に呼ぶ順の逆)。
///
/// @test(effect::tests::the_script_makes_and_drops_each_shader_once)
pub fn released(shaders: usize, textures: &[u32], Around { mut before, after }: Around) -> Option<Vec<Item>> {
    let count = sake_num::len32(shaders)?;
    before.extend((0..count).map(Item::Drop));
    before.extend(textures.iter().copied().map(Item::Unhold));
    before.extend(after);
    before.push(Item::Release);
    before.reverse();
    Some(before)
}

/// 次の呼び出し。
pub struct Popped {
    /// 呼び出し。
    pub method: Method,
    /// 戻りで番地を受け取るもの。
    pub made: Option<Made>,
    /// 最後の呼び出しなら、忘れた効果の持っていたもの。
    pub gone: Option<Gone>,
}

/// `item` の呼び出し。
fn method(effect: &Effect, item: &Item) -> Option<Method> {
    let shader = |index: u32| effect.table.shaders.get(sake_num::host_len(index));
    let made = |index: u32| effect.created.get(sake_num::host_len(index)).copied();
    let object = |read| match read {
        Read::Own(index) => made(index),
        Read::Lent { object, .. } => Some(object),
    };
    let call = |object, slot, args| Method { object, slot, args, frees: None };
    Some(match *item {
        Item::AddRef => call(effect.device, ADD_REF, Vec::new()),
        Item::Release => call(effect.device, RELEASE, Vec::new()),
        Item::Create(index) => {
            let found = shader(index)?;
            let slot = if found.vertex { CREATE_VERTEX_SHADER } else { CREATE_PIXEL_SHADER };
            call(effect.device, slot, vec![Given::Block(found.code.clone()), Given::Block(vec![0; 4])])
        }
        Item::FunctionSize(read) => call(object(read)?, GET_FUNCTION, vec![Given::Value(0), Given::Block(vec![0; 4])]),
        Item::Device(read) => call(object(read)?, GET_DEVICE, vec![Given::Block(vec![0; 4])]),
        Item::Function(read) => {
            let (Read::Own(index) | Read::Lent { index, .. }) = read;
            let code = &shader(index)?.code;
            let length = sake_num::len32(code.len())?;
            call(object(read)?, GET_FUNCTION, vec![Given::Block(vec![0; code.len()]), Given::Block(length.to_le_bytes().to_vec())])
        }
        Item::Drop(index) => call(made(index)?, RELEASE, Vec::new()),
        Item::Hold(object) => call(object, ADD_REF, Vec::new()),
        Item::Unhold(object) => call(object, RELEASE, Vec::new()),
        Item::Pass(ref apply) if effect.manager != 0 => apply.managed(effect.manager),
        Item::Apply(ref apply) | Item::Pass(ref apply) => apply.method(effect.device),
        Item::BeginRecord | Item::Nest => call(effect.device, BEGIN_STATE_BLOCK, Vec::new()),
        Item::EndRecord(_) => call(effect.device, END_STATE_BLOCK, vec![Given::Block(vec![0; 4])]),
        Item::Block(slot, action) => {
            let slot_of = match action {
                Action::Capture => CAPTURE,
                Action::Apply => APPLY,
                Action::Release => RELEASE,
            };
            call(effect.blocks.get(&slot).copied()?, slot_of, Vec::new())
        }
        Item::Check(ref check) => check.method(effect)?,
        // 装置の呼び出しでないので [`copy`] と [`pop`] が先に取り出す。
        Item::Keep { .. } | Item::Nested | Item::Retire(_) => return None,
    })
}

/// `address` の効果の次に呼ぶものが文字列の写しなら、取り出す。
///
/// @test(sake::guests d3dxfxblock::the_default_host_matches_windows)
pub fn copy(effects: &mut Effects, address: u32) -> Option<Copied> {
    let effect = effects.each.get_mut(&address)?;
    if !matches!(effect.script.last(), Some(Item::Keep { .. })) {
        return None;
    }
    let Item::Keep { at, text } = effect.script.pop()? else { return None };
    Some(Copied { effect: address, at, text })
}

/// 次が装置の呼び出しでない組の付け替えと区切りなら、済ませて取り除く。
fn retire(effect: &mut Effect) {
    loop {
        let slot = match effect.script.last() {
            Some(&Item::Retire(slot)) => Some(slot),
            Some(Item::Nested) => None,
            _ => return,
        };
        effect.script.truncate(effect.script.len().saturating_sub(1));
        if let Some(slot) = slot
            && let Some(old) = effect.blocks.remove(&slot)
        {
            effect.blocks.insert(Slot { role: Role::Old, ..slot }, old);
        }
    }
}

/// `address` の効果の次の呼び出し。最後の呼び出しの後の効果は忘れる。
///
/// @test(sake::guests d3dxfx::the_default_host_matches_windows)
pub fn pop(effects: &mut Effects, address: u32) -> Option<Popped> {
    let effect = effects.each.get_mut(&address)?;
    retire(effect);
    let item = effect.script.pop()?;
    let mut method = method(effect, &item)?;
    let over = effect.references == 0 && effect.script.is_empty();
    method.frees = over.then_some(address);
    let made = match item {
        Item::Pass(_) => (effect.manager != 0).then_some(Made::Managed),
        Item::Create(index) => Some(Made::Shader(index)),
        Item::Nest => Some(Made::Nest),
        Item::EndRecord(slot) => Some(Made::Block(slot)),
        Item::Check(Check::Create(which, _)) => Some(Made::Declaration(which)),
        Item::Check(Check::Checked(_) | Check::ValidateDevice) => Some(Made::Checked),
        Item::Block(slot, Action::Release) => {
            effect.blocks.remove(&slot);
            None
        }
        Item::AddRef
        | Item::Release
        | Item::FunctionSize(_)
        | Item::Device(_)
        | Item::Function(_)
        | Item::Drop(_)
        | Item::Hold(_)
        | Item::Unhold(_)
        | Item::Apply(_)
        | Item::BeginRecord
        | Item::Nested
        | Item::Retire(_)
        | Item::Block(..)
        | Item::Check(_)
        | Item::Keep { .. } => None,
    };
    let gone = if over { effects.each.remove(&address).map(|effect| Gone { block: effect.block, handles: effect.handles, copies: effect.copies.into_values().collect() }) } else { None };
    Some(Popped { method, made, gone })
}

/// 作ったシェーダーと状態のブロックの番地を覚える。
///
/// # Errors
///
/// 装置が作れなかった。
pub(crate) fn returned(effects: &mut Effects, next: &Next, reply: &Answered) -> Result<(), Halt> {
    let Some(made) = next.made else { return Ok(()) };
    if made == Made::Checked {
        if reply.result.cast_signed() < 0 {
            let effect = effects.each.get_mut(&next.effect).ok_or(refused(EffectCase::DeviceFailed))?;
            super::validate::failed(effect, reply.result);
        }
        return Ok(());
    }
    if made == Made::Managed {
        let effect = effects.each.get_mut(&next.effect).ok_or(refused(EffectCase::DeviceFailed))?;
        effect.run.opening = effect.run.opening.answered(reply.result);
        return Ok(());
    }
    if made == Made::Nest {
        let effect = effects.each.get_mut(&next.effect).ok_or(refused(EffectCase::DeviceFailed))?;
        match effect.run.growing.take() {
            Some((technique, wider)) if reply.result.cast_signed() >= 0 => {
                effect.coverage.insert(technique, wider);
            }
            _ => while effect.script.pop().is_some_and(|item| item != Item::Nested) {},
        }
        return Ok(());
    }
    if reply.result.cast_signed() < 0 {
        return Err(refused(EffectCase::DeviceFailed));
    }
    let object = reply.contents.last().and_then(|block| block.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes));
    let (Some(object), Some(effect)) = (object, effects.each.get_mut(&next.effect)) else { return Err(refused(EffectCase::DeviceFailed)) };
    match made {
        Made::Shader(index) => *effect.created.get_mut(sake_num::host_len(index)).ok_or(refused(EffectCase::DeviceFailed))? = object,
        Made::Block(slot) => {
            effect.blocks.insert(slot, object);
        }
        Made::Declaration(Declared::Probe) => effect.probe = Some(object),
        Made::Declaration(Declared::Pass) => effect.declared = Some(object),
        Made::Checked | Made::Managed | Made::Nest => {}
    }
    Ok(())
}
