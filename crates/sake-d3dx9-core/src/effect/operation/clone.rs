//! ID3DXEffect::CloneEffect (guest/d3dxfxclone.golden)。
//!
//! 複製は今の値、テクスチャ、文字列を持ち、テクニックの選び、状態マネージャー、パラメーターブロック、Begin と記録の状態は持たない。
//! 同じ装置ではシェーダーを分け合い、別の装置では読み戻した中身から作り直す。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::script::{Item, Read};
use super::{Created, EffectCase, LONGEST, Next, Request, Screen, Stepped, refused, resumed};
use crate::effect::image;
use crate::effect::{Effect, written};
use crate::sprite::operation::{Answered, INVALIDCALL};

/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;

/// D3DXCreateEffect のフラグで決まる、複製を作れるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Cloning {
    /// 作れる。
    #[default]
    Allowed,
    /// D3DXFX_NOT_CLONEABLE。
    Forbidden,
}

/// ID3DXEffect::CloneEffect。
#[derive(Debug)]
pub struct CloneEffect;

impl Operation for CloneEffect {
    type Args = (ComObject, ComObject, Va);
    type State<'a> = Screen<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut screen: Screen<'_>, (this, device, out): Self::Args) -> Stepped {
        let cloning = screen.effect(this)?.cloning;
        if device.0 == 0 || out.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        if cloning == Cloning::Forbidden {
            return Ok(Step::Done(Answer::new(E_FAIL)));
        }
        let created = copy(&mut screen, this, device.0)?;
        screen.guest.write(out, &[0; 4])?;
        Ok(Step::Ask(Request::Create(Box::new(created)), Next { effect: 0, publish: out.get(), answer: 0, made: None }))
    }

    fn resume(screen: Screen<'_>, next: Next, reply: Answered) -> Stepped {
        resumed(screen, next, &reply)
    }
}

/// `this` の複製を `device` に作る中身。
fn copy(screen: &mut Screen<'_>, this: ComObject, device: u32) -> Result<Created, Halt> {
    let source = screen.effect(this)?;
    if !source.overwritten.is_empty() {
        return Err(refused(EffectCase::RawObject));
    }
    let table = source.table.clone();
    let (block, offsets) = image::build(&table).ok_or(refused(EffectCase::BrokenEffect))?;
    let handles = table.items().ok_or(refused(EffectCase::BrokenEffect))?;
    let shaders = if device == source.device { Shaders::Shared } else { Shaders::Recreated };
    let script = script(source, shaders).ok_or(refused(EffectCase::BrokenEffect))?;
    let created = match shaders {
        Shaders::Shared => source.created.clone(),
        Shaders::Recreated => vec![0; table.shaders.len()],
    };
    let inherited = source.bequeathed();
    let copies: Vec<(u32, u32)> = source.copies.iter().map(|(&at, &address)| (at, address)).collect();
    let effect = Effect { table, image: offsets, device, references: 1, created, script, values: written::Values::default(), ..Effect::default() };
    let mut made = Created { effect, block, handles, inherited };
    for (at, address) in copies {
        let text = screen.guest.c_string(Va::new(address), LONGEST)?.ok_or(refused(EffectCase::BrokenEffect))?;
        // 呼ぶものは逆の順に並ぶので、初めに置いた写しは装置の呼び出しの後になる。
        made.effect.script.insert(0, Item::Keep { on: None, at, text });
    }
    Ok(made)
}

/// 複製のシェーダーの持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shaders {
    /// 同じ装置なので、元の効果のシェーダーを分け合う。
    Shared,
    /// 別の装置なので、作り直す。
    Recreated,
}

/// `source` の複製を作る時に呼ぶもの (次に呼ぶ順の逆)。装置は複製のもの。
///
/// @test(sake::guests d3dxfxclone::the_default_host_matches_windows)
fn script(source: &Effect, shaders: Shaders) -> Option<Vec<Item>> {
    let lent = |index: u32| source.created.get(sake_num::host_len(index)).copied();
    let count = sake_num::len32(source.created.len())?;
    let mut items = vec![Item::AddRef];
    match shaders {
        Shaders::Shared => {
            for index in source.table.referenced() {
                items.push(Item::Hold(lent(index)?));
            }
        }
        Shaders::Recreated => items.extend(source.table.creation.iter().copied().map(Item::Create)),
    }
    for index in 0..count {
        let read = Read::Lent { index, object: lent(index)? };
        items.extend([Item::FunctionSize(read), Item::Device(read), Item::Function(read)]);
        if shaders == Shaders::Recreated {
            items.extend([Item::Drop(index), Item::Create(index)]);
        }
        items.push(Item::Unhold(source.device));
    }
    items.extend(source.textures().into_iter().rev().map(Item::Hold));
    for &(_, index) in &source.table.bound {
        match shaders {
            Shaders::Shared => items.extend([Item::Hold(lent(index)?), Item::Unhold(lent(index)?)]),
            Shaders::Recreated => items.extend([Item::Drop(index), Item::Create(index)]),
        }
    }
    items.reverse();
    Some(items)
}
