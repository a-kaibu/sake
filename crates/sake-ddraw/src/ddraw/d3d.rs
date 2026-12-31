//! IDirect3D7 / IDirect3DDevice7 / IDirect3DVertexBuffer7。
//!
//! 列挙・装置の状態・頂点バッファ・XYZ 系の変換とライティング・走査に分ける。
//! 列挙する装置と D3DDEVICEDESC7 (caps) はこのマシンの実機測定 (target/handoff/d3d7enum-measure.txt)。

pub(super) mod early;
pub(super) mod early_draw;
pub(super) mod view;
pub(crate) mod backdrop;
mod draw;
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

pub(super) use self::draw::{clear, draw_indexed_primitive, draw_indexed_primitive_strided, draw_primitive, draw_primitive_strided};
pub(super) use self::vb::{draw_indexed_primitive_vb_early, draw_primitive_vb_early, process_vertices_early, draw_indexed_primitive_vb, draw_primitive_vb, process_vertices, process_vertices_strided};

use super::Device7 as Device7State;
use sake::end::End;
use sake::win::kernel32::vm::ended;
use crate::ddraw::Ddraw;

pub(super) const E_INVALIDARG: u32 = 0x8007_0057;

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

/// IDirect3DVertexBuffer7 のオブジェクトの状態。
fn vertex_buffer<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a super::VertexBuffer7, End> {
    ddraw.table.vertex_buffer(this).map_err(|halt| ended(api, halt))
}
