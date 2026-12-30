//! 参照の数と、版ごとのインターフェイスと、本体の終わり。
//!
//! 実機は、版ごとのインターフェイスの参照を別々に数え、どの版の参照も尽きたときに本体を消す (guest/ddrefs.golden・guest/ddfaces.golden)。
//! 作ったものは、作った DirectDraw のインターフェイスの参照を持つ。持つ数は版と物で違う ([`super::faces::DrawVersion::held`]・guest/ddshare.golden)。

mod face;
use crate::ddraw::faces::Interfaced as _;
pub(super) use face::{new_object, core_of, counted, draw_version, surface_version, draw_face, surface_face, texture_face, gamma_face};

use sake_ddraw_core::release::Free;
use sake::win::args::ComObject;
use sake_num::{Absent, OrAbsent as _};
use super::VertexBufferVersion;
use super::faces::{Direct3dVersion, DrawVersion, SurfaceVersion, TextureVersion};
use super::{Kind, Object, Owner};
use super::api::{surface_mut, write_out};
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake::guest::Va;
use sake::win::api::unsupported;
use crate::ddraw::cases::DdrawCase;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::ole32::com::Interface;
use sake::win::state;

/// 方法の名前 (扱わない使い方の報告に使う)。
const fn method_name(kind: &Kind) -> &'static str {
    match kind {
        Kind::Device(_) | Kind::DrawFace { .. } => "IDirectDraw7::Release",
        Kind::Surface(_) | Kind::SurfaceFace { .. } => "IDirectDrawSurface7::Release",
        Kind::Palette(_) => "IDirectDrawPalette::Release",
        Kind::Clipper(_) => "IDirectDrawClipper::Release",
        Kind::Texture { .. } => "IDirect3DTexture2::Release",
        Kind::Gamma { .. } => "IDirectDrawGammaControl::Release",
        Kind::Direct3d { .. } => "IDirect3D7::Release",
        Kind::Device7(_) | Kind::DeviceFace { .. } => "IDirect3DDevice7::Release",
        Kind::VertexBuffer7(buffer) if matches!(buffer.version, VertexBufferVersion::First) => "IDirect3DVertexBuffer::Release",
        Kind::VertexBuffer7(_) => "IDirect3DVertexBuffer7::Release",
        Kind::Viewport(_) => "IDirect3DViewport3::Release",
        Kind::Material(_) | Kind::MaterialFace { .. } => "IDirect3DMaterial3::Release",
        Kind::Light(_) => "IDirect3DLight::Release",
        Kind::ExecuteBuffer(_) => "IDirect3DExecuteBuffer::Release",
    }
}

/// オブジェクトでないポインタの Release を報告するときの名前。
pub(super) const ANY_RELEASE: &str = "IDirectDraw7::Release";

/// 参照を一つ増やす。増やした後の数を返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(super) fn retain(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    retain_many(ctx, api, this, 1)
}

/// 参照を `count` 増やす。増やした後の数を返す。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照を `count` 増やし、増やした後の数を返す @test(sake::guests ddshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<u32, End>)]
pub(super) fn retain_many(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, count: u32) -> Result<u32, End> {
    ctx.dll_mut().table.retain(ComObject(this), count).map_err(|halt| ended(api, halt))
}

/// 既にあるオブジェクト `object` をゲストへ渡す: 参照を一つ増やしてから番地を `out` へ書く (受け取った側が Release する COM の決まり)。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでないか書けない出力先なら `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: 参照が一つ増え、`out` に番地がある @test(sake::guests ddclipfree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後の書き込みで止まる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<(), End>)]
pub(super) fn lend(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, out: u32, object: u32) -> Result<(), End> {
    retain(ctx, api, object)?;
    write_out(ctx, api, out, &object.to_le_bytes())
}

/// 確かめた参照の数を書く (確かめた後なので失敗しない)。
#[flux_rs::sig(fn(&mut Ddraw, u32, u32))]
fn set_refs(ddraw: &mut Ddraw, this: u32, refs: u32) {
    if let Some(object) = ddraw.objects.get_mut(&this) {
        object.refs = refs;
    }
}

/// 参照を一つ減らす。残りの数を返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32) -> Result<u32, End>)]
pub(super) fn drop_ref(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32) -> Result<u32, End> {
    drop_refs(ctx, this, 1)
}

/// 作った物に、作った DirectDraw のインターフェイス `face` の参照を `refs` 持たせる。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: `face` の参照が `refs` 増え、それを覚えた [`Owner`] @test(sake::guests ddshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Owner, End>)]
pub(super) fn owned(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, face: u32, refs: u32) -> Result<Owner, End> {
    retain_many(ctx, api, face, refs)?;
    Ok(Owner { face, refs })
}

/// DirectDraw `this` から作る面・色表・クリッパの持ち主。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`。参照の数があふれれば `Limit(Objects)`
/// - 後: [`DrawVersion::held`] の版なら一つ、ほかは 0 の参照を持つ [`Owner`] @test(sake::guests ddrefs::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<Owner, End>)]
pub(super) fn owned_by(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<Owner, End> {
    let refs = u32::from(draw_version(ctx.dll(), api, this)?.held());
    owned(ctx, api, this, refs)
}

/// DirectDraw `this` の本体の `version` の IDirect3D。まだ無ければ `this` を持ち主にして作る。参照は増やさない。
///
/// 実機: 番地は本体ごとに一つで、参照はいつも、初めに作らせた DirectDraw のインターフェイスが数える (guest/ddshare.golden)。
/// DirectDrawCreateEx の本体のテクスチャの面も、作るときに作らせる (guest/ddowner.golden)。
///
/// # 契約
/// - 拒む: DirectDraw のインターフェイスでなければ `End`。区画が尽きれば `Limit`
/// - 後: 本体の `version` の IDirect3D の番地。作ったなら最後のエラーは 0 @test(sake::guests ddshare::the_default_host_matches_windows) @test(sake::guests ddowner::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, Direct3dVersion) -> Result<u32, End>)]
pub(super) fn d3d_face(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, version: Direct3dVersion) -> Result<u32, End> {
    if let Some(known) = super::api::body(ctx.dll(), api, this)?.d3d.find(version) {
        return Ok(known);
    }
    // 実機: どの版の IDirect3D も一つの物で、初めに作らせた DirectDraw のインターフェイスがまとめて数える (guest/d3d6make.golden)。
    let [first, ..] = super::api::body(ctx.dll(), api, this)?.d3d.all();
    let owner = first.map(|known| counted(ctx.dll(), known)).absent(Absent::Unset, this);
    let made = new_object(ctx, version.interface(), Kind::Direct3d { owner, version })?;
    set_refs(ctx.dll_mut(), made, 0);
    super::faces::kept(super::api::body_mut(ctx.dll_mut(), api, this)?.d3d.add(version, made))?;
    ctx.set_last_error(sake::win::WinError::SUCCESS)?;
    Ok(made)
}

/// 参照を `count` 減らし、本体のどの版の参照も尽きたら本体を壊す。残りの数を返す。
///
/// # 契約
/// - 拒む: 持っている数より多く手放すなら `End` ([`Table::release`])
/// - 後: 表から外したものの区画・ページ・画面の DC を順に返す @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, u32, u32) -> Result<u32, End>)]
pub(super) fn drop_refs(ctx: &mut Ctx<'_, '_, Ddraw>, this: u32, count: u32) -> Result<u32, End> {
    let at = counted(ctx.dll(), this);
    let api = ctx.dll().objects.get(&at).map(|object| method_name(&object.kind)).ok_or(state("DirectDraw のオブジェクトが無い"))?;
    let mut freed = Vec::new();
    let left = ctx.dll_mut().table.release(ComObject(this), count, &mut freed).map_err(|halt| ended(api, halt))?;
    free(ctx, freed)?;
    Ok(left)
}

/// 表から外したものを順に返す。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, Vec<Free>) -> Result<(), End>)]
pub(super) fn free(ctx: &mut Ctx<'_, '_, Ddraw>, freed: Vec<Free>) -> Result<(), End> {
    for gone in freed {
        match gone {
            Free::Object(at) => ctx.free_com_object(at)?,
            Free::Pages(at) => ctx.free_pages(Va::new(at))?,
            Free::ScreenDc(dc) => super::needs::drop_screen_dc(ctx, sake_gdi32::Hgdi(dc)),
        }
    }
    Ok(())
}
