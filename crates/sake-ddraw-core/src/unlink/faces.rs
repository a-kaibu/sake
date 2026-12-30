//! 面や装置の持つ参照を差し替える関数: SetClipper、SetRenderTarget、SetTexture。

use sake_winapi::args::{ComObject, Flags, Index};
use sake_winapi::step::Halt;

use super::{Unlink, Unlinking};
use crate::borrow::Surfaces;
use crate::codes::DD_OK;
use crate::creation::DDSCAPS_3DDEVICE;
use crate::release::Free;

/// 実機: NULL の描画先 (d3d7rt.golden の setrt-null)。
const DDERR_SETRT_NULL: u32 = 0x8876_0082;
/// 描画先にできない面。
const DDERR_INVALIDSURFACETYPE: u32 = 0x8876_0064;

/// SetClipper。クリッパを付けて参照を一つ増やす。NULL なら外す。外れた前のクリッパの参照は一つ減る。
pub struct Clip;

impl Unlinking for Clip {
    type Args = (ComObject, ComObject);

    fn unlink(state: Surfaces<'_>, (this, clipper): Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        state.table.surface(this.0)?;
        // 実機: オフスクリーン面にも付けられる。NULL は外し、付け直しもできる (ddclip.golden)。
        if clipper.0 != 0 {
            state.table.clipper_mut(clipper.0)?;
        }
        let previous = state.table.surface(this.0)?.clipper;
        if clipper.0 != 0 {
            state.table.retain(clipper, 1)?;
        }
        if let Some(previous) = previous {
            state.table.release(ComObject(previous), 1, freed)?;
        }
        state.table.surface_mut(this.0)?.clipper = (clipper.0 != 0).then_some(clipper.0);
        Ok(DD_OK)
    }
}

/// IDirect3DDevice7::SetRenderTarget。
///
/// # 契約
/// - 後: NULL なら 0x88760082、DDSCAPS_3DDEVICE の無い面なら DDERR_INVALIDSURFACETYPE。さもなければ描画先を差し替える。
///   フラグは見ない (実機は 1 でも 99 でも DD_OK)。新しい面に参照を一つ足し、古い面の参照を落とす (d3d7rt.golden) @test(sake::guests d3d7rt::the_default_host_matches_windows)
pub struct Target;

impl Unlinking for Target {
    type Args = (ComObject, ComObject, Flags);

    fn unlink(state: Surfaces<'_>, (this, target, _): Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        state.table.device7(this.0)?;
        if target.0 == 0 {
            return Ok(DDERR_SETRT_NULL);
        }
        if !state.table.surface(target.0)?.is(DDSCAPS_3DDEVICE) {
            return Ok(DDERR_INVALIDSURFACETYPE);
        }
        state.table.retain(target, 1)?;
        let device = state.table.device7_mut(this.0)?;
        let old = core::mem::replace(&mut device.surface, target.0);
        state.table.release(ComObject(old), 1, freed)?;
        Ok(DD_OK)
    }
}

/// IDirect3DDevice7::SetTexture。
///
/// # 契約
/// - 後: DD_OK (d3d7tex.golden)。NULL は段を空にする。面なら、どの版で渡しても、作った版の番地を据えてその参照を増やす @test(sake::guests ddshare::the_default_host_matches_windows) @test(sake::guests d3d7tex::the_default_host_matches_windows)
pub struct Texture;

impl Unlinking for Texture {
    type Args = (ComObject, Index, ComObject);

    fn unlink(state: Surfaces<'_>, (this, stage, texture): Self::Args, freed: &mut Vec<Free>) -> Result<u32, Halt> {
        state.table.any_device7(this.0)?;
        let texture = state.table.core_of(texture.0);
        if texture != 0 && state.table.objects.contains_key(&texture) {
            state.table.retain(ComObject(texture), 1)?;
        }
        let textures = &mut state.table.any_device7_mut(this.0)?.textures;
        let old = textures.iter().position(|(at, _)| *at == stage.0).map(|at| textures.remove(at).1);
        if texture != 0 {
            textures.push((stage.0, texture));
        }
        if let Some(old) = old
            && state.table.objects.contains_key(&old)
        {
            state.table.release(ComObject(old), 1, freed)?;
        }
        Ok(DD_OK)
    }
}

/// SetClipper の行。
pub type SetClipper = Unlink<Clip>;
/// IDirect3DDevice7::SetRenderTarget の行。
pub type SetRenderTarget = Unlink<Target>;
/// IDirect3DDevice7::SetTexture の行。
pub type SetTexture = Unlink<Texture>;

#[cfg(test)]
mod tests;
