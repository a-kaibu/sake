//! 文字列とテクスチャの引数、テクニックの選び方、装置 (guest/d3dxfxset.golden)。

use sake_winapi::args::{ComObject, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::addressed::Addressed;
use super::queries::{Given, given};
use super::script::Item;
use super::values::{done, invalid, named, pointed, texture, write};
use super::{Begun, Copied, EffectCase, Function, LONGEST, Screen, refused};
use crate::effect::lookup;
use crate::effect::values::Sort;

/// `handle` の引数のうち、扱い方が `sort` のものの値の場所。
fn slot(screen: &mut Screen<'_>, at: Addressed, sort: Sort) -> Result<Option<usize>, Halt> {
    let this = at.on();
    let Some(index) = named(screen, at)? else { return Ok(None) };
    screen.effect(this)?.untouched(index)?;
    let table = &screen.effect(this)?.table;
    if table.sort(index) != sort {
        return Ok(None);
    }
    Ok(table.parameters.get(sake_num::host_len(index)).map(|found| sake_num::host_len(found.at)))
}

fn held(screen: &mut Screen<'_>, this: ComObject, at: usize) -> Result<u32, Halt> {
    screen.effect(this)?.values.all().get(at).copied().ok_or(refused(EffectCase::BrokenEffect))
}

/// ID3DXEffect::SetString。中身の写しを持つ。
#[derive(Debug)]
pub struct SetString;

impl Function for SetString {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), text): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some(at) = slot(screen, at, Sort::Text)? else { return Ok(invalid()) };
        let text = screen.guest.c_string(pointed(text)?, LONGEST)?.ok_or(refused(EffectCase::UnmeasuredArgument))?;
        let at = sake_num::len32(at).ok_or(refused(EffectCase::BrokenEffect))?;
        Ok(match screen.effect(this)?.values.text(at, text) {
            Some(text) => Begun::Keep(Copied { effect: this.0, at, text }),
            None => done(),
        })
    }
}

/// ID3DXEffect::GetString。
#[derive(Debug)]
pub struct GetString;

impl Function for GetString {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some(at) = slot(screen, at, Sort::Text)? else { return Ok(invalid()) };
        let text = held(screen, this, at)?;
        write(screen, pointed(out)?, 0, text)?;
        Ok(done())
    }
}

/// ID3DXEffect::SetTexture。
#[derive(Debug)]
pub struct SetTexture;

impl Function for SetTexture {
    type Args = (ComObject, Handle, ComObject);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), object): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some(at) = slot(screen, at, Sort::Texture)? else { return Ok(invalid()) };
        texture(screen, this, at, object.0)
    }
}

/// ID3DXEffect::GetTexture。
#[derive(Debug)]
pub struct GetTexture;

impl Function for GetTexture {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some(at) = slot(screen, at, Sort::Texture)? else { return Ok(invalid()) };
        let object = held(screen, this, at)?;
        handed(screen, this, pointed(out)?, object)
    }
}

/// `object` (0 は NULL) を `out` に書き、NULL でなければ AddRef する。
pub(super) fn handed(screen: &mut Screen<'_>, this: ComObject, out: Va, object: u32) -> Result<Begun, Halt> {
    write(screen, out, 0, object)?;
    if object == 0 {
        return Ok(done());
    }
    screen.effect(this)?.script.push(Item::Hold(object));
    Ok(Begun::Run { effect: this.0, answer: 0 })
}

/// ID3DXEffect::SetTechnique。
#[derive(Debug)]
pub struct SetTechnique;

impl Function for SetTechnique {
    type Args = (ComObject, Handle);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle)): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let found = match given(screen, at)? {
            Given::Item(lookup::Item::Technique(index)) => Some(index),
            Given::Text(text) => screen.effect(this)?.table.technique_by_name(&text),
            Given::Null => None,
            Given::Item(lookup::Item::Parameter(_) | lookup::Item::Pass(_)) => return Err(refused(EffectCase::UnmeasuredHandle)),
        };
        let Some(found) = found else { return Ok(invalid()) };
        screen.effect(this)?.technique = found;
        Ok(done())
    }
}

/// ID3DXEffect::GetCurrentTechnique。
#[derive(Debug)]
pub struct GetCurrentTechnique;

impl Function for GetCurrentTechnique {
    type Args = (ComObject,);

    fn begin(screen: &mut Screen<'_>, (this,): Self::Args) -> Result<Begun, Halt> {
        let effect = screen.effect(this)?;
        if sake_num::host_len(effect.technique) >= effect.table.techniques.len() {
            return Ok(Begun::Answer(0));
        }
        let number = effect.table.number(lookup::Item::Technique(effect.technique)).ok_or(refused(EffectCase::BrokenEffect))?;
        Ok(Begun::Answer(effect.handles.wrapping_add(number)))
    }
}

/// ID3DXEffect::GetDevice。
#[derive(Debug)]
pub struct GetDevice;

impl Function for GetDevice {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Result<Begun, Halt> {
        let device = screen.effect(this)?.device;
        write(screen, pointed(out)?, 0, device)?;
        screen.effect(this)?.script.push(Item::AddRef);
        Ok(Begun::Run { effect: this.0, answer: 0 })
    }
}
