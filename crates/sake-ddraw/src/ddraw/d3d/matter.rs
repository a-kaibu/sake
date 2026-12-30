//! IDirect3DMaterial2・3 と IDirect3DLight。

pub(crate) use sake_ddraw_core::scene::{Light, Material};
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake_ddraw_core::view::MaterialVersion;
use sake::win::ole32::com::Interface;

use super::E_NOINTERFACE;
use super::early::{give, root_owner};
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, kind, kind_mut};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::ask::{read_iid, refuse};
use crate::ddraw::faces::{Direct3dVersion, Known};
use crate::ddraw::refs::{core_of, lend, new_object};
use crate::ddraw::vtables::{IDIRECT3DLIGHT, IDIRECT3DMATERIAL, IDIRECT3DMATERIAL3};
use crate::ddraw::Kind;

const MATERIAL_SIZE: u32 = 80;

/// 材料 `this` の状態。
fn material<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Material, End> {
    ddraw.material(this).map_err(|halt| ended(api, halt))
}

/// 版 `version` の材料の表。IDirect3DMaterial2 の並びは IDirect3DMaterial3 と同じ。
const fn interface(version: MaterialVersion) -> &'static Interface {
    match version {
        MaterialVersion::First => &IDIRECT3DMATERIAL,
        MaterialVersion::Second | MaterialVersion::Third => &IDIRECT3DMATERIAL3,
    }
}

/// IDirect3DMaterial・2・3::QueryInterface。版ごとのインターフェイスは別の番地で、参照は一つの数で数える (guest/d3d6part.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn query_interface_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DMaterial3::QueryInterface";
    let core = core_of(ctx.dll(), this.0);
    let own = material(ctx.dll(), API, core)?.version;
    let Some(version) = MaterialVersion::of_iid(&read_iid(ctx, API, iid.get())?) else { return refuse(ctx, API, out.get(), E_NOINTERFACE) };
    let known = if version == own { Some(core) } else { material(ctx.dll(), API, core)?.faces.find(version) };
    let at = if let Some(at) = known {
        at
    } else {
        let at = new_object(ctx, interface(version), Kind::MaterialFace { core })?;
        if let Kind::Material(material) = kind_mut(ctx.dll_mut(), API, core)? {
            crate::ddraw::faces::kept(material.faces.add(version, at))?;
        }
        at
    };
    lend(ctx, API, out.get(), at)?;
    Ok(Reply::Return(DD_OK))
}

/// [`light`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Light, End>)]
pub(super) fn light_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Light, End> {
    ddraw.light_mut(this).map_err(|halt| ended(api, halt))
}

/// IDirect3D2・3::CreateMaterial。大きさの他が 0 の材料を作る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateMaterial";
    let owner = root_owner(ctx.dll(), API, this.0)?;
    let mut words = [0; 20];
    words[0] = MATERIAL_SIZE;
    let Kind::Direct3d { version: maker, .. } = kind(ctx.dll(), API, this.0)? else { return Err(unsupported(API, DdrawCase::OtherDirectDrawKind)) };
    let version = match maker {
        Direct3dVersion::First => MaterialVersion::First,
        Direct3dVersion::Second => MaterialVersion::Second,
        Direct3dVersion::Third | Direct3dVersion::Seventh => MaterialVersion::Third,
    };
    give(ctx, API, (out, outer), interface(version), Kind::Material(Box::new(Material { owner, words, version, faces: Known::new() })))
}

/// IDirect3D2・3::CreateLight。記述の無い光を作る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateLight";
    let owner = root_owner(ctx.dll(), API, this.0)?;
    give(ctx, API, (out, outer), &IDIRECT3DLIGHT, Kind::Light(Light { owner, words: Vec::new(), viewport: None }))
}

