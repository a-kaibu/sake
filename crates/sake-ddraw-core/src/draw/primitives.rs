//! IDirect3DDevice7 のメモリと頂点バッファからの描画。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::fixed3d::fvf_stride;
use sake_winapi::args::{ComObject, DataLength, Flags, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::arrays::{Indices, read_run, remap, screen_vertices};
use super::meshed::{self, Meshed, TLVERTEX, meshed};
use super::render::{Drawing, render};
use super::{Painting, Shown};
use crate::borrow::Surfaces;
use crate::buffers::{Row, Run};
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_FAIL};
use crate::device7::broken;
use crate::figures::{Asked, Figures, Reading, Topology};

fn refused(case: DdrawCase) -> Halt {
    Halt::Refused(case.into())
}

/// DrawPrimitive の引数。
type Listed = (ComObject, ValueType, Flags, Va, DataLength, Flags);
/// DrawIndexedPrimitive の引数。
type Picked = (ComObject, ValueType, Flags, Va, DataLength, Va, DataLength, Flags);

const fn listed((this, kind, fvf, vertices, count, _): Listed) -> Meshed {
    Meshed { this: this.0, kind: kind.0, fvf: fvf.0, vertices: vertices.get(), count: count.0, indices: None }
}

const fn chosen((this, kind, fvf, vertices, count, indices, index_count, _): Picked) -> Meshed {
    Meshed { indices: Some(Indices { at: indices.get(), count: index_count.0 }), ..listed((this, kind, fvf, vertices, count, Flags(0))) }
}

/// IDirect3DDevice7::DrawPrimitive。
pub struct DrawPrimitive;

impl Painting for DrawPrimitive {
    type Args = Listed;

    fn paint(state: &mut Surfaces<'_>, args: Listed, shown: &mut Shown) -> Result<u32, Halt> {
        meshed(state, listed(args), shown)
    }
}

/// IDirect3DDevice7::DrawIndexedPrimitive。索引の示す頂点で描く。索引の数が 3 の倍数でなければ描ける分だけ (d3d7idx.golden)。
pub struct DrawIndexedPrimitive;

impl Painting for DrawIndexedPrimitive {
    type Args = Picked;

    fn paint(state: &mut Surfaces<'_>, args: Picked, shown: &mut Shown) -> Result<u32, Halt> {
        meshed(state, chosen(args), shown)
    }
}

/// IDirect3DDevice7::DrawPrimitiveStrided。
pub struct DrawPrimitiveStrided;

impl Painting for DrawPrimitiveStrided {
    type Args = Listed;

    fn paint(state: &mut Surfaces<'_>, args: Listed, shown: &mut Shown) -> Result<u32, Halt> {
        meshed::strided(state, listed(args), shown)
    }
}

/// IDirect3DDevice7::DrawIndexedPrimitiveStrided。
pub struct DrawIndexedPrimitiveStrided;

impl Painting for DrawIndexedPrimitiveStrided {
    type Args = Picked;

    fn paint(state: &mut Surfaces<'_>, args: Picked, shown: &mut Shown) -> Result<u32, Halt> {
        meshed::strided(state, chosen(args), shown)
    }
}

/// 頂点バッファのどの頂点を描くか。
#[derive(Clone, Copy)]
pub(super) enum Take {
    /// バッファの `start` 番目から `count` 個。
    Run { start: u32, count: u32 },
    /// ゲストの番地の 16 ビットの索引 (バッファの先頭からの位置)。
    Indexed(Indices),
}

/// 装置と頂点バッファと種類。
#[derive(Clone, Copy)]
pub(super) struct Buffered {
    pub(super) this: u32,
    pub(super) buffer: u32,
    pub(super) kind: u32,
}

/// 頂点バッファで描く。
pub(super) fn draw_buffer(state: &mut Surfaces<'_>, Buffered { this, buffer, kind }: Buffered, take: Take, shown: &mut Shown) -> Result<u32, Halt> {
    // HAL の装置は、画面の座標の頂点だけを描く (guest/d3d7dpflags.golden)。ほかは HAL の描画が断る。
    let software = state.table.measured7(this)?.rasterizer.draws_in_software();
    if buffer == 0 {
        return Err(refused(DdrawCase::NullVertexBuffer));
    }
    let held = state.table.vertex_buffer(buffer)?;
    let (fvf, total, memory) = (held.fvf, held.numverts, held.memory);
    let placed = fvf == TLVERTEX;
    let (start, count, indices) = match take {
        Take::Run { start, count } => (start, count, None),
        Take::Indexed(indices) => (0, total, Some((indices.at, indices.count))),
    };
    let Some(Reading { topology, count, used, indices }) = Reading::of(Asked { kind, count }, indices) else {
        // 実機は、列挙の外の種類と、画面の座標の頂点を索引で指す点だけを断る (d3d7vb.golden の drawvb-badtype、d3d7place.golden の placed 01 02 01)。
        return Ok(if placed || Topology::of(kind).is_none() { E_FAIL } else { DD_OK });
    };
    let indices = indices.map(|(at, count)| Indices { at, count });
    if indices.map(|indices| indices.count).absent(Absent::Omitted, count) == 0 {
        return Ok(DD_OK);
    }
    if !placed && fvf & 0x0e != 0x02 {
        return Err(refused(DdrawCase::DrawVertexBufferOtherFvf));
    }
    if placed && topology == Topology::Fan && count == 1 {
        return Err(refused(DdrawCase::FanOfOneVertex));
    }
    let first = Row { base: memory, stride: fvf_stride(fvf) }.at(start).ok_or(broken("頂点の番地"))?;
    if !placed || !software {
        return meshed::projected(state, Meshed { this, kind, fvf, vertices: first, count, indices }, shown);
    }
    let bytes = read_run(state, first, Run { count: used, stride: 32 })?;
    let (verts, loose) = remap(state, indices, screen_vertices(&bytes, used)?)?;
    render(state, this, Drawing::Screen(Figures::of(topology, &verts), Some(buffer), loose), shown)
}

/// IDirect3DDevice7::DrawPrimitiveVB。バッファの開始から数えた頂点で、DrawPrimitive と同じ規則で描く。
pub struct DrawPrimitiveVb;

impl Painting for DrawPrimitiveVb {
    type Args = (ComObject, ValueType, ComObject, Index, DataLength, Flags);

    fn paint(state: &mut Surfaces<'_>, (this, kind, buffer, start, count, _): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        draw_buffer(state, Buffered { this: this.0, buffer: buffer.0, kind: kind.0 }, Take::Run { start: start.0, count: count.0 }, shown)
    }
}

/// IDirect3DDevice7::DrawIndexedPrimitiveVB。
pub struct DrawIndexedPrimitiveVb;

impl Painting for DrawIndexedPrimitiveVb {
    type Args = (ComObject, ValueType, ComObject, Index, DataLength, Va, DataLength, Flags);

    fn paint(state: &mut Surfaces<'_>, (this, kind, buffer, _, _, indices, index_count, _): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        // 実機は索引をバッファの先頭から数える: 最初の頂点と数は描く頂点を決めない (d3d7vb.golden)。
        let take = Take::Indexed(Indices { at: indices.get(), count: index_count.0 });
        draw_buffer(state, Buffered { this: this.0, buffer: buffer.0, kind: kind.0 }, take, shown)
    }
}
