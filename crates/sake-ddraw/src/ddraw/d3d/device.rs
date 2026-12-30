//! IDirect3DDevice7 の生成と、レンダーステート・ビューポート・変換・描画先の管理。

mod clipping;
mod transform;
use transform::identity_transforms;
pub(in crate::ddraw) use clipping::load;

use sake_ddraw_core::quads::placed_at;
use sake_raster::geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{ComObject, Flags};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, DDERR_INVALIDPARAMS, DDERR_NOPALETTEATTACHED, read_in, read_rect, read_words, surface, write_out};
use super::super::refs::{draw_version, drop_ref, new_object, owned, retain};
use super::super::transfer::load as load_surface;
use super::super::tables::{HAL_DEVICE_CAPS, MMX_DEVICE_CAPS, RGB_CAPS};
use sake_ddraw_core::states::state_default;
use super::super::{Device7 as Device7State, Kind, Owner, Rasterizer, Surface};
use sake_ddraw_core::devices::{Entry, Named, Refusal, rasterizer_of};
use super::{DDERR_INVALIDSURFACETYPE, DDERR_NO3D, E_INVALIDARG, E_NOINTERFACE, any_device7, d3d7_owner, device7, device7_mut};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake_raster::surface::plane::Plane;
use sake::win::api::unsupported;
use sake::win::Reply;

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
