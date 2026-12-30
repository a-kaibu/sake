//! GetGDISurface、GetSurfaceFromDC、GetAttachedSurface、材料の QueryInterface、GetBackgroundDepth2、IDirect3DDevice3::GetTexture。

use sake_num::host_len;
use sake_winapi::args::{ComObject, Hdc, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Found, LendFace, Lending, Lent};
use crate::borrow::Surfaces;
use crate::codes::{DD_OK, DDERR_NOTFOUND, E_INVALIDARG};
use crate::create::face::Face;
use crate::device7::broken;
use crate::faces::{SurfaceVersion, TextureVersion};
use crate::view::MaterialVersion;
use crate::wire::{Caps2, Layout};

const E_NOINTERFACE: u32 = 0x8000_4002;

/// 本体 `core` の `version` の面を `out` へ渡す。
fn face_of(state: &Surfaces<'_>, core: u32, version: SurfaceVersion, out: Va) -> Found {
    let core = state.table.core_of(core);
    Found::Lend(Lent { face: Face::Surface { core, version }, out, valid: None })
}

/// GetGDISurface。主面が無ければ面を書かず DDERR_NOTFOUND。渡す版は、IDirectDraw7・4 なら同じ番号の版、前の版なら主面を作った版。
pub struct Gdi;

impl Lending for Gdi {
    type Args = (ComObject, Va);

    fn find(state: &mut Surfaces<'_>, (this, out): Self::Args) -> Result<Found, Halt> {
        let Some(primary) = state.table.directdraw(this.0)?.primary else { return Ok(Found::Done(DDERR_NOTFOUND)) };
        let version = state.table.draw_version(this.0)?;
        if version.held() {
            return Ok(face_of(state, primary, version.surface(), out));
        }
        state.lend(out, ComObject(primary))?;
        Ok(Found::Done(DD_OK))
    }
}

/// GetSurfaceFromDC。NULL の出力先は E_INVALIDARG、GetDC の DC でなければ NULL を書いて DDERR_NOTFOUND。
pub struct FromDc;

impl Lending for FromDc {
    type Args = (ComObject, Hdc, Va);

    fn find(state: &mut Surfaces<'_>, (this, hdc, out): Self::Args) -> Result<Found, Halt> {
        let version = state.table.draw_version(this.0)?.of_dc_surface();
        if out.get() == 0 {
            return Ok(Found::Done(E_INVALIDARG));
        }
        let Some(core) = state.table.surface_of_dc(hdc.0) else {
            state.put_words(out, &[0])?;
            return Ok(Found::Done(DDERR_NOTFOUND));
        };
        Ok(face_of(state, core, version, out))
    }
}

/// GetAttachedSurface。[`crate::objects::Table::attachments`] のうち求めた性質の初めの面を、呼んだ版の番地で渡す。
/// さもなければ 0 を書いて DDERR_NOTFOUND。
pub struct Attached;

impl Lending for Attached {
    type Args = (ComObject, Va, Va);

    fn find(state: &mut Surfaces<'_>, (this, caps, out): Self::Args) -> Result<Found, Halt> {
        let called = state.table.surface_version(this.0)?;
        // 実機: 三つ目までの版は DDSCAPS を渡し、IDirectDrawSurface4 は DDSCAPS2 を渡すが最初の語だけを比べる。
        let asked = match called {
            SurfaceVersion::Seventh => Caps2::read(&state.read(caps, host_len(Caps2::LEN))?).ok_or(broken("構造体の長さ"))?,
            SurfaceVersion::First | SurfaceVersion::Second | SurfaceVersion::Third | SurfaceVersion::Fourth => Caps2 { caps: state.word(caps)?, ..Caps2::default() },
        };
        let Some(found) = state.table.answering(this.0, asked)? else {
            state.put_words(out, &[0])?;
            return Ok(Found::Done(DDERR_NOTFOUND));
        };
        Ok(face_of(state, found, called.attached(), out))
    }
}

/// IDirect3DMaterial・2・3::QueryInterface。版ごとのインターフェイスは別の番地で、参照は一つの数で数える (guest/d3d6part.golden)。
pub struct MaterialFaces;

impl Lending for MaterialFaces {
    type Args = (ComObject, Va, Va);

    fn find(state: &mut Surfaces<'_>, (this, iid, out): Self::Args) -> Result<Found, Halt> {
        let core = state.table.core_of(this.0);
        state.table.material(core)?;
        let wanted: [u8; 16] = state.read(iid, 16)?.try_into().map_err(|_| broken("IID の長さ"))?;
        let Some(version) = MaterialVersion::of_iid(&wanted) else {
            state.put_words(out, &[0])?;
            return Ok(Found::Done(E_NOINTERFACE));
        };
        Ok(Found::Lend(Lent { face: Face::Material { core, version }, out, valid: None }))
    }
}

/// IDirect3DViewport3::GetBackgroundDepth2。IDirectDrawSurface4 を参照を一つ増やして渡す。
pub struct BackgroundDepth;

impl Lending for BackgroundDepth {
    type Args = (ComObject, Va, Va);

    fn find(state: &mut Surfaces<'_>, (this, out, valid): Self::Args) -> Result<Found, Halt> {
        let Some(backdrop) = state.table.viewport(this.0)?.depth else {
            state.put_words(out, &[0])?;
            state.put_words(valid, &[0])?;
            return Ok(Found::Done(DD_OK));
        };
        let core = state.table.core_of(backdrop.face);
        Ok(Found::Lend(Lent { face: Face::Surface { core, version: SurfaceVersion::Fourth }, out, valid: Some(valid) }))
    }
}

/// IDirect3DDevice3::GetTexture。段に据えた面の IDirect3DTexture2 を参照を一つ増やして書く。据えていない段は NULL (実機: d3d6more.golden)。
pub struct Texture;

impl Lending for Texture {
    type Args = (ComObject, Index, Va);

    fn find(state: &mut Surfaces<'_>, (this, stage, out): Self::Args) -> Result<Found, Halt> {
        let device = state.table.any_device7(this.0)?;
        let Some(held) = device.textures.iter().find(|(at, _)| *at == stage.0).map(|(_, held)| *held) else {
            state.put_words(out, &[0])?;
            return Ok(Found::Done(DD_OK));
        };
        let core = state.table.core_of(held);
        Ok(Found::Lend(Lent { face: Face::Texture { core, version: TextureVersion::Second }, out, valid: None }))
    }
}

/// GetGDISurface の行。
pub type GetGdiSurface = LendFace<Gdi>;
/// GetSurfaceFromDC の行。
pub type GetSurfaceFromDc = LendFace<FromDc>;
/// GetAttachedSurface の行。
pub type GetAttachedSurface = LendFace<Attached>;
/// IDirect3DMaterial::QueryInterface の行。
pub type QueryInterfaceMaterial = LendFace<MaterialFaces>;
/// GetBackgroundDepth2 の行。
pub type GetBackgroundDepth2 = LendFace<BackgroundDepth>;
/// GetTexture の行。
pub type GetTexture = LendFace<Texture>;

#[cfg(test)]
mod tests;
