//! IDirect3D7 / IDirect3DDevice7 / IDirect3DVertexBuffer7。
//!
//! 列挙・装置の状態・頂点バッファ・XYZ 系の変換とライティング・走査に分ける。
//! 列挙する装置と D3DDEVICEDESC7 (caps) はこのマシンの実機測定 (target/handoff/d3d7enum-measure.txt)。

pub(super) mod device;
pub(super) mod early;
pub(super) mod early_draw;
pub(super) mod matter;
pub(super) mod view;
pub(crate) mod backdrop;
pub(crate) mod transform_vertices;
mod draw;
mod enumerate;
pub(super) mod first;
mod image;
pub(super) mod execute;
pub(super) mod pick;
pub(super) mod hal;
#[cfg(kani)]
mod proofs;
mod render;
mod strided;
mod vb;
mod xyz;

pub(super) use self::early::{get_stats_early, get_texture_early};
pub(super) use self::device::{create_device, load, get_device_caps, set_render_target};
pub(super) use self::draw::{clear, draw_indexed_primitive, draw_indexed_primitive_strided, draw_primitive, draw_primitive_strided};
pub(super) use self::enumerate::{enum_devices, enum_devices_early, enum_texture_formats_early, find_device, enum_texture_formats, enum_zbuffer_formats, enum_zbuffer_formats_early, evict_managed_textures};
pub(super) use self::vb::{create_vertex_buffer, create_vertex_buffer_early, draw_indexed_primitive_vb_early, draw_primitive_vb_early, process_vertices_early, draw_indexed_primitive_vb, draw_primitive_vb, optimize, process_vertices, process_vertices_strided, vb_get_desc, vb_lock, vb_unlock};
pub(super) use self::xyz::{compute_sphere_visibility, get_light, get_light_enable, get_material, light_enable, set_light, set_material};

use crate::ddraw::cases::DdrawCase;
use super::{Device7 as Device7State, Kind};
use sake::end::End;
use sake::win::kernel32::vm::ended;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;

pub(super) const E_INVALIDARG: u32 = 0x8007_0057;

const E_NOINTERFACE: u32 = 0x8000_4002;

/// 実機: HAL・T&L HAL の装置は、ビデオメモリに無い描画先では作れない (d3d7hal.golden の system、d3d7dev.golden の dev-hal・dev-tnl)。
pub(super) const DDERR_NO3D: u32 = 0x8876_02EB;

/// 実機: DDSCAPS_3DDEVICE の無い面では装置を作れない (d3d7dev.golden の dev-plain)。
pub(super) const DDERR_INVALIDSURFACETYPE: u32 = 0x8876_0064;

/// RGB Emulation の IDirect3DDevice7 のオブジェクトを読む。HAL・T&L HAL で測った操作は [`any_device7`] を使う。
pub(super) fn device7<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device7State, End> {
    ddraw.device7(this).map_err(|halt| ended(api, halt))
}

/// レンダーステートと DrawPrimitive を測った、RGB Emulation か MMX か HAL の IDirect3DDevice7 のオブジェクトを読む。
pub(super) fn measured7<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device7State, End> {
    ddraw.measured7(this).map_err(|halt| ended(api, halt))
}

/// どの描く仕組みでも、IDirect3DDevice7 のオブジェクトを読む。
pub(super) fn any_device7<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device7State, End> {
    ddraw.any_device7(this).map_err(|halt| ended(api, halt))
}

/// RGB Emulation の IDirect3DDevice7 のオブジェクトを書き換える。HAL・T&L HAL で測った操作は [`any_device7_mut`] を使う。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Device7State, End>)]
pub(super) fn device7_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device7State, End> {
    ddraw.device7_mut(this).map_err(|halt| ended(api, halt))
}

/// どの描く仕組みでも、IDirect3DDevice7 のオブジェクトを書き換える。
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Device7State, End>)]
pub(super) fn any_device7_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device7State, End> {
    ddraw.any_device7_mut(this).map_err(|halt| ended(api, halt))
}

/// IDirect3D7 の持ち主の DirectDraw のインターフェイス。
pub(super) fn d3d7_owner(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    match ctx.dll().objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Direct3d { owner, version: super::faces::Direct3dVersion::Seventh }) => Ok(*owner),
        Some(_) => Err(unsupported(api, DdrawCase::NotDirect3d7)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// IDirect3D3 の持ち主の DirectDraw のインターフェイス。
pub(super) fn d3d3_owner(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    match ctx.dll().objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Direct3d { owner, version: super::faces::Direct3dVersion::Third }) => Ok(*owner),
        Some(_) => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// [`vertex_buffer`] の書き換える形。
fn vertex_buffer_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut super::VertexBuffer7, End> {
    match ddraw.objects.get_mut(&this).map(|object| &mut object.kind) {
        Some(Kind::VertexBuffer7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, DdrawCase::NotVertexBuffer7)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// IDirect3DVertexBuffer7 のオブジェクトの状態。
fn vertex_buffer<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a super::VertexBuffer7, End> {
    match ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::VertexBuffer7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, DdrawCase::NotVertexBuffer7)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}
