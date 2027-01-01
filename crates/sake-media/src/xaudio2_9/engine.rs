//! 2.7 の作成が使う、エンジンの IUnknown。

use sake::end::End;
use sake_xaudio2_core::control::objects::Object;
use sake::win::ctx::Ctx;
use super::state::{Generation, Xaudio2, interface_of};

/// エンジンの IUnknown。初めて求められた時に作る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32) -> Result<u32, End>)]
pub(super) fn unknown_of(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32) -> Result<u32, End> {
    if let Some(known) = ctx.dll().instance(engine)?.unknown {
        return Ok(known);
    }
    let legacy = ctx.dll().instance(engine)?.generation != Generation::Current;
    let interface = interface_of(Object::Unknown { legacy });
    let made = ctx.com_object(interface)?;
    ctx.dll_mut().unknowns.insert(made, engine);
    ctx.dll_mut().instance_mut(engine)?.unknown = Some(made);
    Ok(made)
}
