//! IDirect3DMaterial2・3 と IDirect3DLight。

use sake::end::End;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake_ddraw_core::view::{LIGHT_WORDS, LIGHT2_WORDS, light_accepted};
use sake_save::Save;

use super::E_INVALIDARG;
use super::early::{any_early, give, root_owner};
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, kind, kind_mut, read_in, read_word, read_words, write_words};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::refs::core_of;
use crate::ddraw::vtables::{IDIRECT3DLIGHT, IDIRECT3DMATERIAL3};
use crate::ddraw::{Kind, Owner};

/// D3DMATERIAL の大きさ。
const MATERIAL_SIZE: u32 = 80;

/// 材料の状態。
#[derive(Debug, Save)]
pub(crate) struct Material {
    /// 作った DirectDraw。
    #[save(1)]
    pub(crate) owner: Owner,
    /// D3DMATERIAL の 20 語。先頭は大きさ。
    #[save(2)]
    pub(crate) words: [u32; 20],
}

/// 光の状態。
#[derive(Debug, Save)]
pub(crate) struct Light {
    /// 作った DirectDraw。
    #[save(1)]
    pub(crate) owner: Owner,
    /// 渡された D3DLIGHT か D3DLIGHT2 の語。先頭は大きさ。決めるまでは空。
    #[save(2)]
    pub(crate) words: Vec<u32>,
    /// 照らすビューポート。
    #[save(3)]
    pub(crate) viewport: Option<u32>,
}

/// 材料 `this` の状態。
fn material<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Material, End> {
    let Kind::Material(material) = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(material)
}

/// 光 `this` の状態。
fn light<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Light, End> {
    let Kind::Light(light) = kind(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(light)
}

/// [`light`] の書き換える形。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Light, End>)]
pub(super) fn light_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Light, End> {
    let Kind::Light(light) = kind_mut(ddraw, api, this)? else { return Err(unsupported(api, DdrawCase::OtherDirectDrawKind)) };
    Ok(light)
}

/// IDirect3D2・3::CreateMaterial。大きさの他が 0 の材料を作る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateMaterial";
    let owner = root_owner(ctx.dll(), API, this.0)?;
    let mut words = [0; 20];
    words[0] = MATERIAL_SIZE;
    give(ctx, API, (out, outer), &IDIRECT3DMATERIAL3, Kind::Material(Box::new(Material { owner, words })))
}

/// IDirect3D2・3::CreateLight。記述の無い光を作る。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out, outer): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateLight";
    let owner = root_owner(ctx.dll(), API, this.0)?;
    give(ctx, API, (out, outer), &IDIRECT3DLIGHT, Kind::Light(Light { owner, words: Vec::new(), viewport: None }))
}

/// IDirect3DMaterial3::SetMaterial。大きさが違えば E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_d3d_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DMaterial3::SetMaterial";
    material(ctx.dll(), API, this.0)?;
    if read_word(ctx, API, given.get())? != MATERIAL_SIZE {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let words = read_words(ctx, API, given.get())?;
    if let Kind::Material(material) = kind_mut(ctx.dll_mut(), API, this.0)? {
        material.words = words;
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DMaterial3::GetMaterial。大きさが違えば E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_d3d_material(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DMaterial3::GetMaterial";
    let words = material(ctx.dll(), API, this.0)?.words;
    if read_word(ctx, API, out.get())? != MATERIAL_SIZE {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    write_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DMaterial3::GetHandle。番号は材料の番地で、参照は増えない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_material_handle(ctx: &mut Ctx<'_, '_, Ddraw>, (this, device, out): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DMaterial3::GetHandle";
    material(ctx.dll(), API, this.0)?;
    any_early(ctx.dll(), API, core_of(ctx.dll(), device.0))?;
    write_words(ctx, API, out.get(), &[this.0])?;
    Ok(Reply::Return(DD_OK))
}

/// D3DLIGHT か D3DLIGHT2 の大きさか。
fn light_size(size: u32) -> bool {
    [LIGHT_WORDS, LIGHT2_WORDS].iter().any(|words| usize::try_from(size) == Ok(words.saturating_mul(4)))
}

/// IDirect3DLight::SetLight。大きさと種類が受け付けるものでなければ E_INVALIDARG。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_d3d_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DLight::SetLight";
    light(ctx.dll(), API, this.0)?;
    let size = read_word(ctx, API, given.get())?;
    if !light_size(size) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = read_in(ctx, API, given.get(), size)?;
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    if !light_accepted(&words) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    light_mut(ctx.dll_mut(), API, this.0)?.words = words;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DLight::GetLight。決めた記述を、決めたときの大きさのまま書く。決めていなければ何も書かず DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_d3d_light(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DLight::GetLight";
    let words = light(ctx.dll(), API, this.0)?.words.clone();
    if !light_size(read_word(ctx, API, out.get())?) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    write_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(DD_OK))
}
