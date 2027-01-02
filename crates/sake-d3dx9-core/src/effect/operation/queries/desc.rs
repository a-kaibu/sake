//! 問い合わせの答えの構造体を書く方法。

use sake_winapi::args::{ComObject, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Given, Parent, given, parameter, technique};
use crate::effect::lookup::Item;
use crate::effect::operation::{Begun, EffectCase, Function, Screen, refused};
use crate::sprite::operation::INVALIDCALL;

/// 答えの構造体を書く。
fn put(screen: &mut Screen<'_>, out: Va, words: &[u32]) -> Result<Begun, Halt> {
    if out.get() == 0 {
        return Err(refused(EffectCase::UnmeasuredArgument));
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    screen.guest.write(out, &bytes)?;
    Ok(Begun::Answer(0))
}

/// ID3DXEffect::GetDesc。
pub struct GetDesc;

impl Function for GetDesc {
    type Args = (ComObject, Va);

    fn begin(screen: &mut Screen<'_>, (this, out): Self::Args) -> Result<Begun, Halt> {
        let words = screen.effect(this)?.effect_desc();
        put(screen, out, &words)
    }
}

/// ID3DXEffect::GetParameterDesc。
pub struct GetParameterDesc;

impl Function for GetParameterDesc {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let index = match parameter(screen, at)? {
            Parent::Found(index) => index,
            Parent::Unknown => return Ok(Begun::Answer(INVALIDCALL)),
            Parent::Top => return Err(refused(EffectCase::UnmeasuredHandle)),
        };
        let words = screen.effect(this)?.parameter_desc(index).ok_or(refused(EffectCase::BrokenEffect))?;
        put(screen, out, &words)
    }
}

/// ID3DXEffect::GetTechniqueDesc。
pub struct GetTechniqueDesc;

impl Function for GetTechniqueDesc {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Some(index) = technique(screen, at)? else { return Ok(Begun::Answer(INVALIDCALL)) };
        let words = screen.effect(this)?.technique_desc(index).ok_or(refused(EffectCase::BrokenEffect))?;
        put(screen, out, &words)
    }
}

/// ID3DXEffect::GetPassDesc。
pub struct GetPassDesc;

impl Function for GetPassDesc {
    type Args = (ComObject, Handle, Va);

    fn begin(screen: &mut Screen<'_>, (this, Handle(handle), out): Self::Args) -> Result<Begun, Halt> {
        let at = screen.addressed(this, handle)?;
        let this = at.on();
        let Given::Item(Item::Pass(pass)) = given(screen, at)? else { return Err(refused(EffectCase::UnmeasuredHandle)) };
        let words = screen.effect(this)?.pass_desc(pass).ok_or(refused(EffectCase::ComputedShader))?;
        put(screen, out, &words)
    }
}
