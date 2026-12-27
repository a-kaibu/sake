//! IDirect3DVertexBuffer7 の生成・ロックと、頂点バッファからの描画。

mod process;
pub(in crate::ddraw) use process::{process_vertices, process_vertices_strided, process_vertices_early};

use sake_ddraw_core::buffers::{Row, Run, Window, Writing, processed, words_of, written};
use sake_raster::fixed3d::fvf_stride;
use sake::guest::Va;
use sake::win::args::{ComObject, DataLength, Flags, Index, ValueType};
use crate::ddraw::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, write_out};
use super::super::refs::{draw_version, new_object, owned};
use super::super::Kind;
use sake_ddraw_core::figures::{Asked, Figures, Reading, Topology};
use sake_raster::soft3d::clip::Screen;
use super::render::{Drawing, parse_vertices, remap_by_indices, render};
use super::xyz::{XyzDrawArgs, draw_xyz_primitive, xyz_transform};
use super::{any_device7, d3d3_owner, d3d7_owner, device7, vertex_buffer, vertex_buffer_mut};
use super::early::any_early;
use crate::ddraw::refs::core_of;
use super::early_draw::{counted, ready};
use super::super::VertexBufferVersion;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::guest::PageLen;
use sake::win::api::unsupported;
use sake::win::{Reply, state};

/// 頂点バッファを参照の数 1 で作って番地を書く。頂点の数 0 と、IDirectDraw・2 から求めた IDirect3D7 は E_INVALIDARG、FVF 0・大きすぎる desc も。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_vertex_buffer(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, unused): (ComObject, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateVertexBuffer";
    let maker = d3d7_owner(ctx, API, this.0)?;
    // 実機: IDirectDraw・2 から求めた IDirect3D7 は頂点バッファを作れない (ddshare.golden の vertices)。
    if !draw_version(ctx.dll(), API, maker)?.held() {
        return Ok(Reply::Return(E_INVALIDARG_VB));
    }
    let form = read_form(ctx, API, desc)?;
    if form.numverts == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VB));
    }
    let _ = unused;
    make_buffer(ctx, API, maker, (VertexBufferVersion::Seventh, form), out)
}

/// IDirect3D3::CreateVertexBuffer。頂点の数 0 は E_INVALIDARG、FVF 0 は D3DERR_INVALIDVERTEXFORMAT で、どちらも NULL を書く。
/// 実機は dwSize とフラグを確かめない (d3d6vb.golden の size・flags)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, Flags, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_vertex_buffer_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, flags, unused): (ComObject, Va, Va, Flags, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3D3::CreateVertexBuffer";
    let maker = d3d3_owner(ctx, API, this.0)?;
    let form = read_form(ctx, API, desc)?;
    let refused = if form.numverts == 0 {
        Some(E_INVALIDARG_VB)
    } else if form.fvf == 0 {
        Some(D3DERR_INVALIDVERTEXFORMAT)
    } else {
        None
    };
    if let Some(answer) = refused {
        write_out(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(answer));
    }
    let _ = (flags, unused);
    make_buffer(ctx, API, maker, (VertexBufferVersion::First, form), out)
}

/// D3DVERTEXBUFFERDESC の dwCaps・dwFVF・dwNumVertices。
#[derive(Clone, Copy)]
struct Form {
    caps: u32,
    fvf: u32,
    numverts: u32,
}

fn read_form(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, desc: Va) -> Result<Form, End> {
    let bytes = read_in(ctx, api, desc.get(), 16)?;
    let word = |at| sake::win::api::le_i32_at(&bytes, at).cast_unsigned();
    Ok(Form { caps: word(1), fvf: word(2), numverts: word(3) })
}

fn make_buffer(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, maker: u32, (version, form): (VertexBufferVersion, Form), out: Va) -> Result<Reply, End> {
    let Form { caps, fvf, numverts } = form;
    let size = Run { count: numverts, stride: fvf_stride(fvf) }.bytes().ok_or(unsupported(api, DdrawCase::VertexBufferTooLarge))?;
    let reserved = PageLen::covering(size).ok_or(unsupported(api, DdrawCase::VertexBufferTooLarge))?;
    let base = super::super::needs::allocate_pixels(ctx, reserved)?;
    // Direct3D 6 の頂点バッファは DirectDraw の参照を持たない (実機: d3d6vb.golden の root)。
    let held = u32::from(matches!(version, VertexBufferVersion::Seventh));
    let owner = owned(ctx, api, maker, held)?;
    let kind = Kind::VertexBuffer7(super::super::VertexBuffer7 { owner, fvf, numverts, memory: base.get(), caps, version, optimized: false });
    let table = match version {
        VertexBufferVersion::First => &super::super::vtables::IDIRECT3DVERTEXBUFFER,
        VertexBufferVersion::Seventh => &super::super::vtables::IDIRECT3DVERTEXBUFFER7,
    };
    let addr = new_object(ctx, table, kind)?;
    write_out(ctx, api, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

const E_INVALIDARG_VB: u32 = 0x8007_0057;
const D3DERR_INVALIDVERTEXFORMAT: u32 = 0x8876_0800;
const D3DERR_VERTEXBUFFEROPTIMIZED: u32 = 0x8876_080c;

/// バッファのメモリの番地と大きさ (頂点の数×大きさ) を書く。実機は重ねてロックしても。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn vb_lock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, data, size): (ComObject, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Lock";
    let vb = vertex_buffer(ctx.dll(), API, this.0)?;
    if vb.optimized {
        return Ok(Reply::Return(D3DERR_VERTEXBUFFEROPTIMIZED));
    }
    let memory = vb.memory;
    let total = Run { count: vb.numverts, stride: fvf_stride(vb.fvf) }.bytes().ok_or(state("頂点バッファの大きさ"))?;
    write_out(ctx, API, data.get(), &memory.to_le_bytes())?;
    // 大きさの出力は省ける (実機: d3d6vb.golden の NULL)。
    if size.get() != 0 {
        write_out(ctx, API, size.get(), &total.to_le_bytes())?;
    }
    let _ = flags;
    Ok(Reply::Return(DD_OK))
}

/// なし — 実機はロックしていなくても DD_OK (d3d7vb.golden の unlock-bare)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn vb_unlock(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Unlock";
    vertex_buffer(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(DD_OK))
}

/// caps・fvf・頂点の数を書く — size は書かない (実機: d3d7vb.golden の getdesc と caps-size)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn vb_get_desc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::GetVertexBufferDesc";
    let vb = vertex_buffer(ctx.dll(), API, this.0)?;
    let mut bytes = [0u8; 12];
    let fields = [vb.caps, vb.fvf, vb.numverts];
    for (chunk, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(fields.iter()) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    let addr = desc.checked_add(4).ok_or(state("desc の番地"))?;
    write_out(ctx, API, addr.get(), &bytes)?;
    Ok(Reply::Return(DD_OK))
}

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
/// フラグ 0 なら DD_OK。装置が NULL なら DDERR_INVALIDOBJECT、フラグが 0 でなければ。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn optimize(ctx: &mut Ctx<'_, '_, Ddraw>, (this, device, flags): (ComObject, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Optimize";
    const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;
    const E_INVALIDARG: u32 = 0x8007_0057;
    let _ = vertex_buffer(ctx.dll(), API, this.0)?;
    if device.0 == 0 {
        return Ok(Reply::Return(DDERR_INVALIDOBJECT));
    }
    let _ = device7(ctx.dll(), API, device.0)?;
    if flags.0 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    vertex_buffer_mut(ctx.dll_mut(), API, this.0)?.optimized = true;
    Ok(Reply::Return(DD_OK))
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
