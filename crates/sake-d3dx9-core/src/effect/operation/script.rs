//! 装置とシェーダーに、作るときと忘れるときに呼ぶもの (guest/d3dxfx.golden の呼び出しの順)。

use sake_save::Save;

use super::{Answered, EffectCase, Gone, Next, refused};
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
    FunctionSize(u32),
    /// GetDevice。
    Device(u32),
    /// GetFunction で中身を読む。
    Function(u32),
    /// シェーダーの Release。
    Drop(u32),
    /// 番地のオブジェクトの AddRef。
    Hold(u32),
    /// 番地のオブジェクトの Release。
    Unhold(u32),
    /// 状態を装置に渡す。
    Apply(Call),
}

/// 作るときに呼ぶもの (次に呼ぶ順の逆)。装置の AddRef、シェーダーを作り、作った順に読み戻して、そのたびに装置を一つ Release する。
///
/// @test(effect::tests::the_script_makes_and_drops_each_shader_once)
pub fn created(shaders: usize) -> Option<Vec<Item>> {
    let count = sake_num::len32(shaders)?;
    let mut items = vec![Item::AddRef];
    items.extend((0..count).map(Item::Create));
    for index in 0..count {
        items.extend([Item::FunctionSize(index), Item::Device(index), Item::Function(index), Item::Release]);
    }
    items.reverse();
    Some(items)
}

/// 忘れるときに呼ぶもの (次に呼ぶ順の逆)。
///
/// @test(effect::tests::the_script_makes_and_drops_each_shader_once)
pub fn released(shaders: usize, textures: &[u32]) -> Option<Vec<Item>> {
    let count = sake_num::len32(shaders)?;
    let mut items: Vec<Item> = (0..count).map(Item::Drop).collect();
    items.extend(textures.iter().copied().map(Item::Unhold));
    items.push(Item::Release);
    items.reverse();
    Some(items)
}

/// 次の呼び出し。
pub struct Popped {
    /// 呼び出し。
    pub method: Method,
    /// 戻りで番地を受け取るシェーダーの番号。
    pub made: Option<u32>,
    /// 最後の呼び出しなら、忘れた効果の持っていたもの。
    pub gone: Option<Gone>,
}

/// `item` の呼び出し。
fn method(effect: &Effect, item: &Item) -> Option<Method> {
    let shader = |index: u32| effect.table.shaders.get(sake_num::host_len(index));
    let made = |index: u32| effect.created.get(sake_num::host_len(index)).copied();
    let call = |object, slot, args| Method { object, slot, args, frees: None };
    Some(match *item {
        Item::AddRef => call(effect.device, ADD_REF, Vec::new()),
        Item::Release => call(effect.device, RELEASE, Vec::new()),
        Item::Create(index) => {
            let found = shader(index)?;
            let slot = if found.vertex { CREATE_VERTEX_SHADER } else { CREATE_PIXEL_SHADER };
            call(effect.device, slot, vec![Given::Block(found.code.clone()), Given::Block(vec![0; 4])])
        }
        Item::FunctionSize(index) => call(made(index)?, GET_FUNCTION, vec![Given::Value(0), Given::Block(vec![0; 4])]),
        Item::Device(index) => call(made(index)?, GET_DEVICE, vec![Given::Block(vec![0; 4])]),
        Item::Function(index) => {
            let code = &shader(index)?.code;
            let length = sake_num::len32(code.len())?;
            call(made(index)?, GET_FUNCTION, vec![Given::Block(vec![0; code.len()]), Given::Block(length.to_le_bytes().to_vec())])
        }
        Item::Drop(index) => call(made(index)?, RELEASE, Vec::new()),
        Item::Hold(object) => call(object, ADD_REF, Vec::new()),
        Item::Unhold(object) => call(object, RELEASE, Vec::new()),
        Item::Apply(ref apply) => apply.method(effect.device),
    })
}

/// `address` の効果の次の呼び出し。最後の呼び出しの後の効果は忘れる。
///
/// @test(sake::guests d3dxfx::the_default_host_matches_windows)
pub fn pop(effects: &mut Effects, address: u32) -> Option<Popped> {
    let effect = effects.each.get_mut(&address)?;
    let item = effect.script.pop()?;
    let mut method = method(effect, &item)?;
    let over = effect.references == 0 && effect.script.is_empty();
    method.frees = over.then_some(address);
    let made = match item {
        Item::Create(index) => Some(index),
        Item::AddRef | Item::Release | Item::FunctionSize(_) | Item::Device(_) | Item::Function(_) | Item::Drop(_) | Item::Hold(_) | Item::Unhold(_) | Item::Apply(_) => None,
    };
    let gone = if over { effects.each.remove(&address).map(|effect| Gone { block: effect.block, handles: effect.handles, copies: effect.copies.into_values().collect() }) } else { None };
    Some(Popped { method, made, gone })
}

/// 作ったシェーダーの番地を覚える。
///
/// # Errors
///
/// 装置がシェーダーを作れなかった。
pub(crate) fn returned(effects: &mut Effects, next: &Next, reply: &Answered) -> Result<(), Halt> {
    let Some(index) = next.made else { return Ok(()) };
    if reply.result.cast_signed() < 0 {
        return Err(refused(EffectCase::DeviceFailed));
    }
    let object = reply.contents.last().and_then(|block| block.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes));
    let found = effects.each.get_mut(&next.effect).and_then(|effect| effect.created.get_mut(sake_num::host_len(index)));
    match (object, found) {
        (Some(object), Some(slot)) => {
            *slot = object;
            Ok(())
        }
        _ => Err(refused(EffectCase::DeviceFailed)),
    }
}
