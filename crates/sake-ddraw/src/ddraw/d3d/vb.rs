//! IDirect3DVertexBuffer7 の生成・ロックと、頂点バッファからの描画。

mod process;
pub(in crate::ddraw) use process::{process_vertices, process_vertices_strided, process_vertices_early};

use sake_ddraw_core::buffers::{Row, Run, Window, Writing, processed, words_of, written};
use sake_raster::fixed3d::fvf_stride;
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, Index, ValueType};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, write_out};
use sake_ddraw_core::figures::{Asked, Figures, Reading, Topology};
use sake_raster::soft3d::clip::Screen;
use super::render::{Drawing, parse_vertices, remap_by_indices, render};
use super::xyz::{XyzDrawArgs, draw_xyz_primitive, xyz_transform};
use super::{any_device7, device7, vertex_buffer};
use super::early::any_early;
use crate::ddraw::refs::core_of;
use super::early_draw::{counted, ready};
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// 頂点バッファのどの頂点を描くか。
#[derive(Clone, Copy)]
enum VbTake {
    /// バッファの `start` 番目から `count` 個。
    Run { start: u32, count: u32 },
    /// ゲストの番地 `indices` の 16 ビットの索引 `count` 個 (バッファの先頭からの位置)。
    Indexed { indices: u32, count: u32 },
}

/// 頂点バッファで描く。DrawPrimitiveVB と DrawIndexedPrimitiveVB に共通。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, u32, u32, VbTake) -> Result<Reply, End>)]
fn draw_vb(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, vb: u32, primtype: u32, flags: u32, take: VbTake) -> Result<Reply, End> {
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    let _ = device7(ctx.dll(), api, this)?;
    if vb == 0 {
        return Err(unsupported(api, DdrawCase::NullVertexBuffer));
    }
    let buffer = vertex_buffer(ctx.dll(), api, vb)?;
    let (fvf, numverts, memory) = (buffer.fvf, buffer.numverts, buffer.memory);
    let placed = fvf == D3DFVF_TLVERTEX;
    let (start, count, indices) = match take {
        VbTake::Run { start, count } => (start, count, None),
        VbTake::Indexed { indices, count } => (0, numverts, Some((indices, count))),
    };
    let Some(Reading { topology, count, used, indices }) = Reading::of(Asked { kind: primtype, count }, indices) else {
        // 実機は、列挙の外の種類と、画面の座標の頂点を索引で指す点だけを断る (d3d7vb.golden の drawvb-badtype、d3d7place.golden の placed 01 02 01)。
        return Ok(Reply::Return(if placed || Topology::of(primtype).is_none() { E_FAIL } else { DD_OK }));
    };
    let picked = match indices {
        Some((_, picks)) => picks,
        None => count,
    };
    if picked == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    if !placed && fvf & 0x0e != 0x02 {
        return Err(unsupported(api, DdrawCase::DrawVertexBufferOtherFvf));
    }
    if placed && topology == Topology::Fan && count == 1 {
        return Err(unsupported(api, DdrawCase::FanOfOneVertex));
    }
    let first = Row { base: memory, stride: fvf_stride(fvf) }.at(start).ok_or(state("頂点の番地"))?;
    if !placed {
        return draw_xyz_primitive(ctx, XyzDrawArgs { api, this, primtype, fvf, vertices: first, count, flags, indices });
    }
    let bytes = read_in(ctx, api, first, Run { count: used, stride: 32 }.bytes().ok_or(state("頂点の大きさ"))?)?;
    let (verts, loose) = remap_by_indices(ctx, api, indices, parse_vertices(&bytes, used)?)?;
    render(ctx, api, this, Drawing::Screen(Figures::of(topology, &verts), Some(vb), loose))
}

/// バッファの開始から数えた頂点で描く — DrawPrimitive と同じ規則。未知の種類は。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, ComObject, Index, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_primitive_vb(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, vb, start, count, flags): (ComObject, ValueType, ComObject, Index, DataLength, Flags)) -> Result<Reply, End> {
    draw_vb(ctx, "IDirect3DDevice7::DrawPrimitiveVB", this.0, vb.0, primtype.0, flags.0, VbTake::Run { start: start.0, count: count.0 })
}

/// 索引の示すバッファの頂点で描く — 索引はバッファの先頭からの絶対の位置。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, ComObject, Index, DataLength, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_indexed_primitive_vb(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, vb, start, count, indices, index_count, flags): (ComObject, ValueType, ComObject, Index, DataLength, Va, DataLength, Flags)) -> Result<Reply, End> {
    // 実機は索引をバッファの先頭から数える: start と count は描く頂点を決めない (d3d7vb.golden)。
    let _ = (start, count);
    draw_vb(ctx, "IDirect3DDevice7::DrawIndexedPrimitiveVB", this.0, vb.0, primtype.0, flags.0, VbTake::Indexed { indices: indices.get(), count: index_count.0 })
}

/// Direct3D 6 の装置で描く前の支度 (ビューポート・材料・光) をして、装置の本体を返す。描けないならその答え。
fn prepared_for(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, vb: u32, flags: u32) -> Result<Result<u32, u32>, End> {
    let core = core_of(ctx.dll(), this);
    let fvf = vertex_buffer(ctx.dll(), api, vb)?.fvf;
    Ok(match ready(ctx.dll_mut(), api, core, fvf, flags)? {
        Some(answer) => Err(answer),
        None => Ok(core),
    })
}

/// IDirect3DDevice3::DrawPrimitiveVB。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, ComObject, Index, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_primitive_vb_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, vb, start, count, flags): (ComObject, ValueType, ComObject, Index, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::DrawPrimitiveVB";
    match prepared_for(ctx, API, this.0, vb.0, flags.0)? {
        Ok(core) => {
            let drawn = draw_vb(ctx, API, core, vb.0, kind.0, 0, VbTake::Run { start: start.0, count: count.0 })?;
            counted(ctx.dll_mut(), core, count.0, drawn)
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}

/// IDirect3DDevice3::DrawIndexedPrimitiveVB。Direct3D 7 と違い、最初の頂点と数を渡さない。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn draw_indexed_primitive_vb_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, kind, vb, indices, index_count, flags): (ComObject, ValueType, ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice3::DrawIndexedPrimitiveVB";
    match prepared_for(ctx, API, this.0, vb.0, flags.0)? {
        Ok(core) => {
            let drawn = draw_vb(ctx, API, core, vb.0, kind.0, 0, VbTake::Indexed { indices: indices.get(), count: index_count.0 })?;
            counted(ctx.dll_mut(), core, index_count.0, drawn)
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}
