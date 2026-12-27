//! IDirect3DDevice7 の生成と、レンダーステート・ビューポート・変換・描画先の管理。

mod clipping;
mod transform;
use transform::identity_transforms;
pub(in crate::ddraw) use clipping::{get_clip_status, get_info, set_clip_status, set_clip_plane, get_clip_plane, load, pre_load};
pub(in crate::ddraw) use transform::{get_viewport, set_viewport, set_transform, get_transform, multiply_transform};

use sake_ddraw_core::quads::placed_at;
use sake_ddraw_core::view::fits;
use sake_raster::geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::fixed3d::mat_mul;
use sake_num::Clamped;
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, Index, Number, ValueType};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, DDERR_INVALIDPARAMS, DDERR_NOPALETTEATTACHED, read_in, read_rect, read_words, surface, write_out, write_words};
use super::super::refs::{draw_version, drop_ref, lend, new_object, owned, retain};
use super::super::transfer::load as load_surface;
use super::super::tables::{HAL_DEVICE_CAPS, MMX_DEVICE_CAPS, RGB_CAPS};
use sake_ddraw_core::states::state_default;
use super::super::{Device7 as Device7State, Kind, Owner, Rasterizer, Surface};
use sake_ddraw_core::devices::{Entry, Named, Refusal, rasterizer_of};
use super::{DDERR_INVALIDSURFACETYPE, DDERR_NO3D, E_INVALIDARG, E_NOINTERFACE, any_device7, any_device7_mut, d3d7_owner, device7, device7_mut, measured7};
use sake::end::End;
use sake_ddraw_core::devices::Edition;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake_raster::surface::plane::Plane;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// 描画先 `target` に描き、IDirect3D の版の `d3d` が作った、何も据えていない装置。
pub(super) fn made(rasterizer: Rasterizer, owner: Owner, (d3d, target): (u32, u32), viewport: [u32; 6]) -> Device7State {
    Device7State { rasterizer, owner, d3d, surface: target, vertex_buffer: None, states: [0; 256], in_scene: false, viewport, transforms: identity_transforms(), textures: Vec::new(), texstates: Vec::new(), material: [0; 17], lights: Vec::new(), recording: None, state_blocks: Vec::new(), clip_status: (0x01ff_f000, [0x4500_0000, 0, 0x4500_0000, 0]), clip_planes: Vec::new(), early: None }
}

/// 描画先 `target` と描く仕組みで装置を作れない理由。
///
/// # 契約
/// - 後: DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE、ビデオメモリに無い面の HAL・T&L HAL は DDERR_NO3D、色表の無い 8 ビットの面は DDERR_NOPALETTEATTACHED、作れれば `None` @test(sake::guests d3d7hal::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
pub(super) const fn unusable_target(target: &Surface, rasterizer: Rasterizer) -> Option<u32> {
    let in_video = target.is(super::super::DDSCAPS_VIDEOMEMORY);
    match (target.is(super::super::DDSCAPS_3DDEVICE), rasterizer, in_video) {
        (false, _, _) => Some(DDERR_INVALIDSURFACETYPE),
        (true, Rasterizer::Hal | Rasterizer::Tnl, false) => Some(DDERR_NO3D),
        (true, Rasterizer::Hal | Rasterizer::Tnl, true) | (true, Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Ramp, _) => {
            // 色表の要る面に色表が無い (kikizake の D3D7.DEVICE)
            if matches!(target.plane.format(), sake_raster::surface::plane::Format::Indexed8) && target.palette.is_none() { Some(DDERR_NOPALETTEATTACHED) } else { None }
        }
    }
}

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない GUID、描画先が DirectDraw の面でない、
///   書けない出力先なら `End`。IDirectDraw・2 から求めた IDirect3D7 と知らない GUID は E_INVALIDARG、参照の装置と NULL の装置は E_NOINTERFACE、
///   DDSCAPS_3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE、ビデオメモリに無い面の HAL・T&L HAL は DDERR_NO3D で、
///   知らない GUID の他は出力先に NULL を書く @test(sake::guests d3d7hal::the_default_host_matches_windows) @test(sake::guests ddshare::the_default_host_matches_windows)
/// - 後: 面を描画先に持ちレンダーステートを既定にした装置を参照の数 1 で作り、渡された版の面の参照を一つと、IDirect3D7 の持ち主の参照を
///   [`Rasterizer::holds`] だけ増やし、その番地を書いて DD_OK
/// - 失敗: 変えうる ctx — 装置を作った後で書けずに止まる
/// - 順序: 面と IDirect3D7 の持ち主の参照を増やしてから装置を作り、番地を書く
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, guid, target, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateDevice";
    let maker = d3d7_owner(ctx, API, this.0)?;
    if !draw_version(ctx.dll(), API, maker)?.held() {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let wanted = read_in(ctx, API, guid.get(), 16)?;
    let rasterizer = match rasterizer_of(Named::of(&wanted), Entry::Seventh) {
        Ok(rasterizer) => rasterizer,
        Err(Refusal::Invalid) => return Ok(Reply::Return(E_INVALIDARG)),
        Err(Refusal::NoInterface) => {
            write_out(ctx, API, out.get(), &[0; 4])?;
            return Ok(Reply::Return(E_NOINTERFACE));
        }
    };
    let drawn = surface(ctx.dll(), API, target.get())?;
    let has_depth = drawn.zbuf().is_some();
    let viewport = initial_viewport(&drawn.plane);
    if let Some(error) = unusable_target(drawn, rasterizer) {
        write_out(ctx, API, out.get(), &[0; 4])?;
        return Ok(Reply::Return(error));
    }
    retain(ctx, API, target.get())?;
    let owner = owned(ctx, API, maker, rasterizer.holds())?;
    let mut device = made(rasterizer, owner, (this.0, target.get()), viewport);
    device.states = core::array::from_fn(|index| state_default(rasterizer, index).absent(Absent::Unset, 0));
    // 実機: 深度の面が貼り付いた描画先では ZENABLE (7) は 1 になる (d3d7zbuf.golden の rs7)
    if has_depth && let Some(slot) = device.states.get_mut(7) {
        *slot = 1;
    }
    let kind = Kind::Device7(Box::new(device));
    let addr = new_object(ctx, &super::super::vtables::IDIRECT3DDEVICE7, kind)?;
    write_out(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// 有効なステートなら書いて DD_OK。無効なステートは E_INVALIDARG、256 以上は何もせず DD_OK。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Number)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_render_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, value): (ComObject, ValueType, Number)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetRenderState";
    let index = usize::clamped(st.0);
    if index >= 256 {
        // 実機: 表より大きいステートへの書き込みは無視して DD_OK (d3d7dev.golden の set999)。
        measured7(ctx.dll(), API, this.0)?;
        return Ok(Reply::Return(DD_OK));
    }
    if state_default(measured7(ctx.dll(), API, this.0)?.rasterizer, index).is_none() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    if let Some(recording) = dev.recording.as_mut() {
        // 実機: 録画の間は装置に効かずブロックにだけ録られる (d3d7sb.golden の sb-mid — 録画の最中も 0)
        if let Some((_, slot)) = recording.iter_mut().find(|(at, _)| *at == st.0) {
            *slot = value.0;
        } else {
            recording.push((st.0, value.0));
        }
        return Ok(Reply::Return(DD_OK));
    }
    let slot = dev.states.get_mut(index).ok_or(state("レンダーステートの番号"))?;
    *slot = value.0;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 有効なステートなら値を書いて DD_OK。無効なステートと 256 以上は E_INVALIDARG
///   (d3d7dev.golden の rgb rs*) @test(sake::guests d3d7dev::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 出力先の検査で止まると値は残る
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_render_state(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, out): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderState";
    let index = usize::clamped(st.0);
    let dev = measured7(ctx.dll(), API, this.0)?;
    if state_default(dev.rasterizer, index).is_none() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let value = dev.states.get(index).copied().ok_or(state("レンダーステートの番号"))?;
    write_out(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// シーンの中か `inside` から、BeginScene (`begin`) か EndScene の後にシーンの中かと、答え。
///
/// # 契約
/// - 後: 中と外が変わるなら DD_OK、変わらなければ D3DERR_SCENE_IN_SCENE か D3DERR_SCENE_NOT_IN_SCENE。いつも `begin` の側になる @kani(ddraw_scenes_open_and_close)
pub(in crate::ddraw) const fn scene(inside: bool, begin: bool) -> (bool, u32) {
    const D3DERR_SCENE_IN_SCENE: u32 = 0x8876_02f8;
    const D3DERR_SCENE_NOT_IN_SCENE: u32 = 0x8876_02f9;
    let answer = match (inside, begin) {
        (true, true) => D3DERR_SCENE_IN_SCENE,
        (false, false) => D3DERR_SCENE_NOT_IN_SCENE,
        (true, false) | (false, true) => DD_OK,
    };
    (begin, answer)
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの外ならシーンに入って DD_OK。シーンの中なら D3DERR_SCENE_IN_SCENE
///   (d3d7draw.golden の beginscene-twice) @test(sake::guests d3d7draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn begin_scene(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::BeginScene";
    measured7(ctx.dll(), API, this.0)?;
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    let (inside, answer) = scene(dev.in_scene, true);
    dev.in_scene = inside;
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでないなら `End`
/// - 後: シーンの中ならシーンを出て DD_OK。シーンの外なら D3DERR_SCENE_NOT_IN_SCENE
///   (d3d7draw.golden の endscene-outside) @test(sake::guests d3d7draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn end_scene(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::EndScene";
    measured7(ctx.dll(), API, this.0)?;
    let dev = any_device7_mut(ctx.dll_mut(), API, this.0)?;
    let (inside, answer) = scene(dev.in_scene, false);
    dev.in_scene = inside;
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、書けない出力先なら `End`
/// - 後: 描画先の面の参照を一つ増やして書き、DD_OK (d3d7draw.golden の getrt) @test(sake::guests d3d7draw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_render_target(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetRenderTarget";
    let target = device7(ctx.dll(), API, this.0)?.surface;
    lend(ctx, API, out.get(), target)?;
    Ok(Reply::Return(DD_OK))
}


/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でないか、値を測っていない MMX Emulation・T&L HAL か、書けない出力先なら `End`
/// - 後: D3DDEVICEDESC7 の 236 バイトを書く。RGB Emulation は列挙の値と同じ (d3d7rt.golden)、MMX Emulation は [`MMX_DEVICE_CAPS`] (d3d7mmx.golden)、HAL は
///   [`HAL_DEVICE_CAPS`] @test(sake::guests d3d7rt::the_default_host_matches_windows) @test(sake::guests d3d7hal::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_device_caps(ctx: &mut Ctx<'_, '_, Ddraw>, (this, caps): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetCaps";
    let bytes = match any_device7(ctx.dll(), API, this.0)?.rasterizer {
        Rasterizer::Rgb => RGB_CAPS,
        Rasterizer::Mmx => MMX_DEVICE_CAPS.as_slice(),
        Rasterizer::Hal => HAL_DEVICE_CAPS.as_slice(),
        Rasterizer::Tnl | Rasterizer::Ramp => return Err(unsupported(API, DdrawCase::HardwareDevice)),
    };
    write_out(ctx, API, caps.get(), bytes)?;
    Ok(Reply::Return(DD_OK))
}


/// 装置を作ったときのビューポート — 描画先いっぱいで z は 0 から 1 (d3d7vp.golden の vp)。
pub(super) const fn initial_viewport(plane: &Plane) -> [u32; 6] {
    [0, 0, plane.width(), plane.height(), 0, 0x3F80_0000]
}

/// 実機: NULL の描画先 (d3d7rt.golden の setrt-null)。
const DDERR_SETRT_NULL: u32 = 0x8876_0082;

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`。面が DirectDraw の
///   オブジェクトでなければ `End`
/// - 後: NULL なら 0x88760082、DDSCAPS_3DDEVICE の無い面なら DDERR_INVALIDSURFACETYPE。
///   さもなければ描画先を差し替える — フラグは見ない (実機は 1 でも 99 でも DD_OK)。
///   新しい面に参照を一つ足し、古い面の参照を落とす
///   (d3d7rt.golden) @test(sake::guests d3d7rt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい面の参照を足した後で古い面を落とす途中で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_render_target(ctx: &mut Ctx<'_, '_, Ddraw>, (this, target, _flags): (ComObject, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetRenderTarget";
    let _ = device7(ctx.dll(), API, this.0)?;
    if target.0 == 0 {
        return Ok(Reply::Return(DDERR_SETRT_NULL));
    }
    if !surface(ctx.dll(), API, target.0)?.is(super::super::DDSCAPS_3DDEVICE) {
        return Ok(Reply::Return(DDERR_INVALIDSURFACETYPE));
    }
    retain(ctx, API, target.0)?;
    let old = device7_mut(ctx.dll_mut(), API, this.0)?.surface;
    device7_mut(ctx.dll_mut(), API, this.0)?.surface = target.0;
    drop_ref(ctx, old)?;
    Ok(Reply::Return(DD_OK))
}
/// パスの数 1 を書いて DD_OK (実機: d3d7misc.golden の vd — 既定の状態では 1 パス)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn validate_device(ctx: &mut Ctx<'_, '_, Ddraw>, (this, passes): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ValidateDevice";
    let _ = device7(ctx.dll(), API, this.0)?;
    write_out(ctx, API, passes.get(), &1u32.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// この装置を作った IDirect3D7 のオブジェクトを書いて DD_OK (実機: d3d7misc.golden の gd3d-same)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_direct3d(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetDirect3D";
    let d3d = device7(ctx.dll(), API, this.0)?.d3d;
    lend(ctx, API, out.get(), d3d)?;
    Ok(Reply::Return(DD_OK))
}
