//! IDirect3D7 / IDirect3DDevice7 / IDirect3DVertexBuffer7。
//!
//! 列挙・装置の状態・頂点バッファ・XYZ 系の変換とライティング・走査に分ける。
//! 列挙する装置と D3DDEVICEDESC7 (caps) はこのマシンの実機測定 (target/handoff/d3d7enum-measure.txt)。

mod clip;
pub(super) mod device;
mod draw;
mod enumerate;
pub(super) mod hal;
#[cfg(kani)]
mod proofs;
mod render;
mod stateblock;
mod strided;
mod vb;
mod xyz;

pub use self::enumerate::{returned, returned_formats};
pub(super) use self::device::{begin_scene, create_device, get_info, load, end_scene, get_device_caps, get_direct3d, get_render_state, get_render_target, get_transform, get_viewport, multiply_transform, pre_load, set_render_state, set_render_target, set_transform, set_viewport, validate_device, set_clip_status, get_clip_status, set_clip_plane, get_clip_plane};
pub(super) use self::draw::{clear, draw_indexed_primitive, draw_indexed_primitive_strided, draw_primitive, draw_primitive_strided};
pub(super) use self::enumerate::{enum_devices, enum_texture_formats, enum_zbuffer_formats, evict_managed_textures};
pub(super) use self::stateblock::{apply_state_block, begin_state_block, capture_state_block, create_state_block, delete_state_block, end_state_block};
pub(super) use self::vb::{create_vertex_buffer, draw_indexed_primitive_vb, draw_primitive_vb, optimize, process_vertices, process_vertices_strided, vb_get_desc, vb_lock, vb_unlock};
pub(super) use self::xyz::{compute_sphere_visibility, get_light, get_light_enable, get_material, light_enable, set_light, set_material};

use crate::win::cases::DdrawCase;
use super::{Device7 as Device7State, Rasterizer, Kind};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;

pub(super) const E_INVALIDARG: u32 = 0x8007_0057;

const E_NOINTERFACE: u32 = 0x8000_4002;

/// 実機: HAL・T&L HAL の装置は、ビデオメモリに無い描画先では作れない (d3d7hal.golden の system、d3d7dev.golden の dev-hal・dev-tnl)。
pub(super) const DDERR_NO3D: u32 = 0x8876_02EB;

/// 実機: DDSCAPS_3DDEVICE の無い面では装置を作れない (d3d7dev.golden の dev-plain)。
pub(super) const DDERR_INVALIDSURFACETYPE: u32 = 0x8876_0064;

/// RGB Emulation の IDirect3DDevice7 のオブジェクトを読む。HAL・T&L HAL で測った操作は [`any_device7`] を使う。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、IDirect3DDevice7 でないか、HAL・T&L HAL の装置なら `End`
/// - 後: 装置の状態への参照
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&Device7State, End>)]
pub(super) fn device7<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device7State, End> {
    let device = any_device7(ddraw, api, this)?;
    if device.rasterizer == Rasterizer::Rgb { Ok(device) } else { Err(unsupported(api, DdrawCase::HardwareDevice)) }
}

/// レンダーステートと DrawPrimitive を測った、RGB Emulation か HAL の IDirect3DDevice7 のオブジェクトを読む。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、IDirect3DDevice7 でないか、MMX Emulation か T&L HAL の装置なら `End`
/// - 後: 装置の状態への参照
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&Device7State, End>)]
pub(super) fn measured7<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device7State, End> {
    let device = any_device7(ddraw, api, this)?;
    match device.rasterizer {
        Rasterizer::Rgb | Rasterizer::Hal => Ok(device),
        Rasterizer::Mmx | Rasterizer::Tnl => Err(unsupported(api, DdrawCase::HardwareDevice)),
    }
}

/// どの描く仕組みでも、IDirect3DDevice7 のオブジェクトを読む。
///
/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`
/// - 後: 装置の状態への参照
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&Device7State, End>)]
pub(super) fn any_device7<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a Device7State, End> {
    match ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Device7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, DdrawCase::NotDirect3dDevice7)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// RGB Emulation の IDirect3DDevice7 のオブジェクトを書き換える。HAL・T&L HAL で測った操作は [`any_device7_mut`] を使う。
///
/// # 契約
/// - 拒む: オブジェクトが無いか、IDirect3DDevice7 でないか、HAL・T&L HAL の装置なら `End`
/// - 後: 装置の状態への可変の参照
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Device7State, End>)]
pub(super) fn device7_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device7State, End> {
    let device = any_device7_mut(ddraw, api, this)?;
    if device.rasterizer == Rasterizer::Rgb { Ok(device) } else { Err(unsupported(api, DdrawCase::HardwareDevice)) }
}

/// どの描く仕組みでも、IDirect3DDevice7 のオブジェクトを書き換える。
///
/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`
/// - 後: 装置の状態への可変の参照
/// - 変える: ddraw
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ddraw, &str, u32) -> Result<&mut Device7State, End>)]
pub(super) fn any_device7_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut Device7State, End> {
    match ddraw.objects.get_mut(&this).map(|object| &mut object.kind) {
        Some(Kind::Device7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, DdrawCase::NotDirect3dDevice7)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// IDirect3D7 の持ち主の DirectDraw のインターフェイス。
///
/// # 契約
/// - 拒む: DirectDraw のオブジェクトでない、または IDirect3D7 のオブジェクトでないなら `End`
/// - 後: IDirect3D7 を初めて求めた版のインターフェイスの番地
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Ddraw>, &str, u32) -> Result<u32, End>)]
pub(super) fn d3d7_owner(ctx: &Ctx<'_, '_, Ddraw>, api: &'static str, this: u32) -> Result<u32, End> {
    match ctx.dll().objects.get(&this).map(|object| &object.kind) {
        Some(Kind::Direct3d { owner, version: super::faces::Direct3dVersion::Seventh }) => Ok(*owner),
        Some(_) => Err(unsupported(api, DdrawCase::NotDirect3d7)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// FVF の頂点一つの大きさ (バイト)。位置は XYZ (0x2) が 12・XYZRHW (0x4) が 16、
/// NORMAL (0x10) は 12・DIFFUSE (0x40) は 4・SPECULAR (0x80) は 4、テクスチャは組ごとに 8。
/// 分からない位置の形は 0 とする (実機は FVF 0 のバッファも作れる — d3d7vb.golden の cvb-fvf0)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: その FVF の頂点の大きさ
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(in crate::win) fn fvf_stride(fvf: u32) -> u32 {
    let position: u32 = match fvf & 0x0e {
        0x02 => 12,
        0x04 => 16,
        _ => 0,
    };
    let normal: u32 = if fvf & 0x10 != 0 { 12 } else { 0 };
    let diffuse: u32 = if fvf & 0x40 != 0 { 4 } else { 0 };
    let specular: u32 = if fvf & 0x80 != 0 { 4 } else { 0 };
    let textures = fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    position
        .saturating_add(normal)
        .saturating_add(diffuse)
        .saturating_add(specular)
        .saturating_add(textures.saturating_mul(8))
}

/// IDirect3DVertexBuffer7 のオブジェクトの状態。
///
/// # 契約
/// - 拒む: Direct3D の頂点バッファでなければ `End`
/// - 後: そのバッファの状態
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Ddraw, &str, u32) -> Result<&super::VertexBuffer7, End>)]
fn vertex_buffer<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a super::VertexBuffer7, End> {
    match ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::VertexBuffer7(state)) => Ok(state),
        Some(_) => Err(unsupported(api, DdrawCase::NotVertexBuffer7)),
        None => Err(unsupported(api, DdrawCase::NotDirectDrawObject)),
    }
}

/// 行列の積 — 引数×現在 の順で、各演算を単精度で丸めながら左から順に足す
/// (MultiplyTransform と同じ規則 — 実機: d3d7xform.golden)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: a × b の 16 個のビット
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u32; 16], &[u32; 16]) -> [u32; 16])]
pub(in crate::win) fn mat_mul(a: &[u32; 16], b: &[u32; 16]) -> [u32; 16] {
    let mut collected = Vec::with_capacity(16);
    for row in a.as_chunks::<4>().0 {
        for j in 0..4usize {
            let mut acc = 0.0f32;
            let column = b.iter().skip(j).step_by(4);
            for (x, y) in row.iter().zip(column) {
                acc += f32::from_bits(*x) * f32::from_bits(*y);
            }
            collected.push(acc.to_bits());
        }
    }
    let mut out = [0u32; 16];
    for (slot, value) in out.iter_mut().zip(collected.iter()) {
        *slot = *value;
    }
    out
}
