//! ID3DXEffect の QueryInterface、GetPool、GetFunction 系、シェーダーの引数の取り出し、SetArrayRange、SetRawValue
//! (guest/d3dxfxmore.golden)。

use sake_winapi::args::{ComObject, Handle, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::queries::{Given, given};
use super::script::Item;
use super::values::{done, invalid, named, pointed, write};
use super::{Begun, EffectCase, Function, Screen, refused};
use crate::effect::lookup;
use crate::effect::parse::{PIXEL_SHADER, VERTEX_SHADER};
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

/// ID3DXEffect::GetFunction。
#[derive(Debug)]
pub struct GetFunction;

impl Function for GetFunction {
    type Args = (ComObject, Index);

    fn begin(screen: &mut Screen<'_>, (this, _): Self::Args) -> Result<Begun, Halt> {
        screen.effect(this)?;
        Ok(Begun::Answer(0))
    }
}

/// ID3DXEffect::GetFunctionByName。
#[derive(Debug)]
pub struct GetFunctionByName;

impl Function for GetFunctionByName {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, _): Self::Args) -> Result<Begun, Halt> {
        screen.effect(this)?;
        Ok(Begun::Answer(0))
    }
}

/// `kind` のシェーダー一つの引数が指すシェーダーを、AddRef して返す。
fn shader(screen: &mut Screen<'_>, this: ComObject, handle: u32, out: Va, kind: u32) -> Result<Begun, Halt> {
    let index = match given(screen, this, handle)? {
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
    write(screen, out, 0, object)?;
    if object == 0 {
        return Ok(done());
    }
    screen.effect(this)?.script.push(Item::Hold(object));
    Ok(Begun::Run { effect: this.0, answer: 0 })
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
        let Some(index) = named(screen, this, handle)? else { return Ok(invalid()) };
        let found = screen.effect(this)?.table.parameters.get(sake_num::host_len(index)).ok_or(refused(EffectCase::BrokenEffect))?;
        if start > found.elements || end > found.elements {
            return Ok(invalid());
        }
        Ok(done())
    }
}

/// ID3DXEffect::SetRawValue。
#[derive(Debug)]
pub struct SetRawValue;

impl Function for SetRawValue {
    type Args = (ComObject, Handle, Va, Index, Index);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), data, Index(offset), Index(bytes)): Self::Args) -> Result<Begun, Halt> {
        let Some(index) = named(screen, this, handle)? else { return Ok(invalid()) };
        let table = &screen.effect(this)?.table;
        let found = table.parameters.get(sake_num::host_len(index)).ok_or(refused(EffectCase::BrokenEffect))?;
        let start = sake_num::host_len(found.at);
        let words = start..start.saturating_add(sake_num::host_len(found.bytes / 4));
        let Some(layout) = table.raw_layout(index) else {
            let owner = crate::effect::usage::owner(table, index).ok_or(refused(EffectCase::BrokenEffect))?;
            screen.effect(this)?.overwritten.insert(owner);
            return Ok(done());
        };
        let size = sake_num::len32(layout.len()).and_then(|count| count.checked_mul(4)).ok_or(refused(EffectCase::BrokenEffect))?;
        let length = bytes.min(size.saturating_sub(offset));
        let mut read = vec![0; sake_num::host_len(length)];
        if length != 0 {
            screen.guest.read_into(pointed(data)?, &mut read)?;
        }
        let effect = screen.effect(this)?;
        let values = effect.values.write(words).ok_or(refused(EffectCase::BrokenEffect))?;
        for (at, byte) in (offset..).zip(read) {
            let slot = layout.get(sake_num::host_len(at / 4)).copied().flatten();
            let Some(slot) = slot else { continue };
            let local = sake_num::host_len(slot.word).checked_sub(start).ok_or(refused(EffectCase::BrokenEffect))?;
            let word = values.get_mut(local).ok_or(refused(EffectCase::BrokenEffect))?;
            let mut parts = word.to_le_bytes();
            if let Some(part) = parts.get_mut(sake_num::host_len(at % 4)) {
                *part = byte;
            }
            *word = u32::from_le_bytes(parts);
            if slot.boolean {
                *word = u32::from(*word != 0);
            }
        }
        Ok(done())
    }
}
