//! ID3DXEffect の QueryInterface、GetPool、GetFunction 系、シェーダーの引数の取り出し、SetArrayRange、SetRawValue
//! (guest/d3dxfxmore.golden)。

use sake_winapi::args::{ComObject, Handle, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::queries::{Given, given};
use super::objects::handed;
use super::values::{done, invalid, named, pointed, write};
use super::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::lookup;
use crate::effect::parse::{PIXEL_SHADER, VERTEX_SHADER};
use crate::effect::Effect;
use crate::effect::written::{Patch, Record};
use crate::unknown::{self, E_NOINTERFACE};

/// IID_ID3DXEffect。
const IID_EFFECT: [u32; 4] = [0xF6CE_B4B3, 0x40DD_4E4C, 0x8D8D_83B8, 0xD50C_EAE5];
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;

/// ID3DXEffect::QueryInterface。持たない IID では出力先に何も書かない。
#[derive(Debug)]
pub struct QueryInterface;

impl Function for QueryInterface {
    type Args = (ComObject, Va, Va);

    fn begin(screen: &mut Screen<'_>, (this, iid, out): Self::Args) -> Result<Begun, Halt> {
        screen.effect(this)?;
        if !unknown::wants(&mut screen.guest, iid, IID_EFFECT)? {
            return Ok(Begun::Answer(E_NOINTERFACE));
        }
        write(screen, pointed(out)?, 0, this.0)?;
        let effect = screen.effect(this)?;
        effect.references = effect.references.saturating_add(1);
        Ok(done())
    }
}

/// ID3DXEffect::GetPool。共有の入れ物なしで作った効果は NULL。
#[derive(Debug)]
pub struct GetPool;

impl Function for GetPool {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Result<Begun, Halt> {
        screen.effect(this)?;
        if out.get() == 0 {
            return Ok(invalid());
        }
        write(screen, out, 0, 0)?;
        Ok(done())
    }
}

/// ID3DXEffect::GetFunctionDesc。コンパイル済みの効果は関数を持たない。
#[derive(Debug)]
pub struct GetFunctionDesc;

impl Function for GetFunctionDesc {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, _, _): Self::Args) -> Result<Begun, Halt> {
        screen.effect(this)?;
        Ok(Begun::Answer(E_FAIL))
    }
}

/// 関数を持たない効果の、NULL を返す方法。
macro_rules! no_function {
    ($name:ident, $argument:ty, $about:literal) => {
        #[doc = $about]
        #[derive(Debug)]
        pub struct $name;

        impl Function for $name {
            type Args = (ComObject, $argument);

            fn begin(screen: &mut Screen<'_>, (this, _): Self::Args) -> Result<Begun, Halt> {
                screen.effect(this)?;
                Ok(Begun::Answer(0))
            }
        }
    };
}

no_function!(GetFunction, Index, "ID3DXEffect::GetFunction。");
no_function!(GetFunctionByName, Va, "ID3DXEffect::GetFunctionByName。");

/// `handle` の引数の持ち主と番号。
fn owned(screen: &mut Screen<'_>, this: ComObject, handle: u32) -> Result<Option<(ComObject, u32)>, Halt> {
    let at = screen.addressed(this, handle)?;
    Ok(named(screen, at)?.map(|index| (at.on(), index)))
}

/// `kind` のシェーダー一つの引数が指すシェーダーを、AddRef して返す。
fn shader(screen: &mut Screen<'_>, this: ComObject, handle: u32, out: Va, kind: u32) -> Result<Begun, Halt> {
    let at = screen.addressed(this, handle)?;
    let this = at.on();
    let index = match given(screen, at)? {
        Given::Item(lookup::Item::Parameter(index)) => Some(index),
        Given::Null | Given::Item(lookup::Item::Technique(_) | lookup::Item::Pass(_)) => None,
        Given::Text(text) => screen.effect(this)?.table.by_name(None, &text),
    };
    let Some(index) = index else { return Ok(invalid()) };
    if out.get() == 0 {
        return Ok(invalid());
    }
    let effect = screen.effect(this)?;
    effect.untouched(index)?;
    let found = effect.table.parameters.get(sake_num::host_len(index)).ok_or(refused(EffectCase::BrokenEffect))?;
    if found.kind != kind || found.elements != 0 {
        return Ok(invalid());
    }
    let object = match effect.table.bound.iter().find(|(bound, _)| *bound == index) {
        Some(&(_, shader)) => *effect.created.get(sake_num::host_len(shader)).ok_or(refused(EffectCase::BrokenEffect))?,
        None => 0,
    };
    handed(screen, this, out, object)
}

/// ID3DXEffect::GetPixelShader。
#[derive(Debug)]
pub struct GetPixelShader;

impl Function for GetPixelShader {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        shader(screen, this, handle, out, PIXEL_SHADER)
    }
}

/// ID3DXEffect::GetVertexShader。
#[derive(Debug)]
pub struct GetVertexShader;

impl Function for GetVertexShader {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        shader(screen, this, handle, out, VERTEX_SHADER)
    }
}

/// ID3DXEffect::SetArrayRange。範囲は確かめるだけで、送る定数は変わらない。
#[derive(Debug)]
pub struct SetArrayRange;

impl Function for SetArrayRange {
    type Args = (ComObject, Handle, Index, Index);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), Index(start), Index(end)): Self::Args) -> Result<Begun, Halt> {
        let Some((this, index)) = owned(screen, this, handle)? else { return Ok(invalid()) };
        let found = screen.effect(this)?.table.parameters.get(sake_num::host_len(index)).ok_or(refused(EffectCase::BrokenEffect))?;
        if start > found.elements || end > found.elements {
            return Ok(invalid());
        }
        Ok(done())
    }
}

/// SetRawValue の位置と長さ。
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    /// 引数のレジスターの並びの中の始まりのバイト。
    pub offset: u32,
    /// バイトの数。
    pub bytes: u32,
}

/// オブジェクトの引数への SetRawValue。実機はその後の使い方で落ちる。
pub(super) fn overwrite(effect: &mut Effect, owner: u32) {
    if effect.values.call(Record::Overwritten(owner)).is_some() {
        effect.overwritten.insert(owner);
    }
}

/// 引数 `index` の大きさ (レジスターの並びのバイト)。
fn size(effect: &Effect, index: u32) -> Option<u32> {
    sake_num::len32(effect.table.raw_layout(index)?.len())?.checked_mul(4)
}

/// `data` の呼び出しで使うバイトの数。記録は引数の大きさまで写し、適用は引数の中に収まる分を書く。
fn taken(effect: &Effect, size: u32, Span { offset, bytes }: Span) -> u32 {
    bytes.min(if effect.values.recording() { size } else { size.saturating_sub(offset) })
}

/// 数の引数 `index` の SetRawValue。`data` の足りない分は 0 (実機は写しの後ろのヒープを読む)。
pub(super) fn raw(effect: &mut Effect, index: u32, span: Span, mut data: Vec<u8>) -> Result<(), Halt> {
    let size = size(effect, index).ok_or(refused(EffectCase::BrokenEffect))?;
    data.resize(sake_num::host_len(taken(effect, size, span)), 0);
    let call = Record::Raw { index, offset: span.offset, bytes: span.bytes, data };
    let Some(Record::Raw { data, .. }) = effect.values.call(call) else { return Ok(()) };
    let table = &effect.table;
    let (Some(layout), Some(found)) = (table.raw_layout(index), table.parameters.get(sake_num::host_len(index))) else {
        return Err(refused(EffectCase::BrokenEffect));
    };
    let start = sake_num::host_len(found.at);
    let words = start..start.saturating_add(sake_num::host_len(found.bytes / 4));
    let mut patches = Vec::new();
    for (at, byte) in (span.offset..).zip(data) {
        let slot = layout.get(sake_num::host_len(at / 4)).copied().flatten();
        let Some(slot) = slot else { continue };
        let shift = (at % 4).saturating_mul(8);
        let mask = 0xff_u32.checked_shl(shift).ok_or(refused(EffectCase::BrokenEffect))?;
        let bits = u32::from(byte).checked_shl(shift).ok_or(refused(EffectCase::BrokenEffect))?;
        patches.push(Patch { word: slot.word, mask, bits, boolean: slot.boolean });
    }
    effect.values.store(words, patches).ok_or(refused(EffectCase::BrokenEffect))
}

/// ID3DXEffect::SetRawValue。
#[derive(Debug)]
pub struct SetRawValue;

impl Function for SetRawValue {
    type Args = (ComObject, Handle, Va, Index, Index);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, Index(offset), Index(bytes)): Self::Args) -> Result<Begun, Halt> {
        let Some((this, index)) = owned(screen, this, handle)? else { return Ok(invalid()) };
        let effect = screen.effect(this)?;
        let Some(size) = size(effect, index) else {
            let owner = crate::effect::usage::owner(&effect.table, index).ok_or(refused(EffectCase::BrokenEffect))?;
            overwrite(effect, owner);
            return Ok(done());
        };
        let span = Span { offset, bytes };
        let mut read = vec![0; sake_num::host_len(taken(effect, size, span))];
        if !read.is_empty() {
            screen.guest.read_into(pointed(data)?, &mut read)?;
        }
        raw(screen.effect(this)?, index, span, read)?;
        Ok(done())
    }
}
