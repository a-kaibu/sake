//! 頂点バッファの ProcessVertices。
//!
//! 実機 (RGB エミュレーション) は `op` の TRANSFORM・CLIP・EXTENTS の有無や、範囲の外れ・
//! 行き先の FVF の不一致でエラーにせず DD_OK を返す (guest/d3d7pv.golden)。測った形では
//! 画面の座標に 10^-6 が乗る ([`Screen::placed`])。

use sake_num::Clamped as _;
use sake_raster::fixed3d::fvf_stride;
use sake_raster::soft3d::clip::Screen;
use sake_winapi::args::{ComObject, DataLength, Flags, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::arrays::{read_run, strided_vertices};
use super::early::ready;
use super::transform::transformed;
use crate::borrow::Surfaces;
use crate::buffers::{Row, Run, Window, Writing, processed, words_of, written};
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::device7::broken;

/// 行き先の光を当てる指定 (D3DVOP_LIGHT)。
const D3DVOP_LIGHT: u32 = 1 << 10;

fn refused(case: DdrawCase) -> Halt {
    Halt::Refused(case.into())
}

/// 行き先の頂点バッファと、そこへの書き方。
#[derive(Clone, Copy)]
struct Target {
    buffer: u32,
    device: u32,
    op: u32,
    from: u32,
    flags: u32,
}

/// 平らな源のバイト列を変換して行き先へ書く。
fn process(state: &mut Surfaces<'_>, Target { buffer, device, op, from, flags }: Target, (bytes, source): (&[u8], u32)) -> Result<Answer, Halt> {
    let held = state.table.vertex_buffer(buffer)?;
    let (fvf, memory, total) = (held.fvf, held.memory, held.numverts);
    let stride = fvf_stride(fvf);
    let source_stride = fvf_stride(source);
    if stride == 0 || source_stride == 0 {
        return Err(refused(DdrawCase::VertexBufferWithoutPosition));
    }
    let moved = transformed(state.table, device, bytes, (source, op & D3DVOP_LIGHT != 0))?;
    let dev = state.table.device7(device)?;
    let viewport = dev.viewport;
    // Direct3D 6 の装置は端をずらさない (実機: d3d6vb.golden の process)。
    let screen = if dev.early.is_some() { Screen::early(&viewport) } else { Screen::of(&viewport) };
    let depth = [viewport[4], viewport[5]].map(f32::from_bits);
    let mut made = Vec::new();
    for vertex in &moved {
        let Some(vertex) = processed(vertex, &screen, depth) else { return Err(refused(DdrawCase::VertexWithoutDepth)) };
        made.push(vertex);
    }
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let writing = Writing { source, target: fvf, lit: op & D3DVOP_LIGHT != 0, copy: flags & 1 == 0 };
    let row = Row { base: memory, stride };
    for (at, (vertex, source)) in (from..total).zip(made.iter().zip(words.chunks_exact(words_of(source_stride)))) {
        let address = row.at(at).ok_or(broken("頂点の番地"))?;
        let mut words = vec![0u32; words_of(stride)];
        if flags & 1 != 0 {
            // D3DPV_DONOTCOPYDATA: 変換で決まる位置だけを書き、色や uv は行き先にあった値を残す。
            let old = state.read(Va::new(address), usize::clamped(stride))?;
            for (slot, word) in words.iter_mut().zip(old.as_chunks::<4>().0) {
                *slot = u32::from_le_bytes(*word);
            }
        }
        if !written(&mut words, vertex, source, writing) {
            return Err(refused(DdrawCase::DestVertexNotXyzOrRhw));
        }
        state.put_words(Va::new(address), &words)?;
    }
    Ok(Answer::new(DD_OK))
}

/// ProcessVertices の引数。
type Buffers = (ComObject, Flags, Index, DataLength, ComObject, Index, ComObject, Flags);

/// IDirect3DVertexBuffer7::ProcessVertices。XYZ 系の源を変換して行き先のバッファへ書く。
///
/// # Errors
///
/// 頂点バッファか装置でないか、源が XYZ でないか、読めない頂点なら扱わない使い方。
pub fn process_vertices(mut state: Surfaces<'_>, (this, op, dst_idx, count, src, src_idx, device, flags): Buffers) -> Result<Answer, Halt> {
    let destination = state.table.vertex_buffer(this.0)?.fvf;
    let source = state.table.vertex_buffer(src.0)?;
    let (fvf, memory, total) = (source.fvf, source.memory, source.numverts);
    state.table.device7(device.0)?;
    if count.0 == 0 {
        return Ok(Answer::new(DD_OK));
    }
    let stride = fvf_stride(fvf);
    if fvf & 0x0e != 0x02 {
        return Err(refused(DdrawCase::SourceVertexNotXyz));
    }
    if fvf_stride(destination) == 0 || stride == 0 {
        return Err(refused(DdrawCase::VertexBufferWithoutPosition));
    }
    let available = Window { total, from: src_idx.0, wanted: count.0 }.available();
    if available == 0 {
        return Ok(Answer::new(DD_OK));
    }
    let first = Row { base: memory, stride }.at(src_idx.0).ok_or(broken("頂点の番地"))?;
    let bytes = read_run(&mut state, first, Run { count: available, stride })?;
    process(&mut state, Target { buffer: this.0, device: device.0, op: op.0, from: dst_idx.0, flags: flags.0 }, (&bytes, fvf))
}

/// IDirect3DVertexBuffer7::ProcessVerticesStrided。ユーザーのメモリの頂点を変換して書く。
///
/// 源は D3DDRAWPRIMITIVESTRIDEDDATA。第5引数の FVF がどの配列を読むかを決める。
/// 実機 (RGB エミュレーション): 位置は FVF に無関係に必ず読む、色の無い源の行き先の色は
/// 0xffffffff、構造や位置の指し先の NULL はクラッシュする (guest/d3d7pvs.golden)。
///
/// # Errors
///
/// 頂点バッファか装置でないか、読めない構造や頂点なら扱わない使い方。
pub fn process_vertices_strided(mut state: Surfaces<'_>, (this, op, dst_idx, count, data, fvf, device, flags): (ComObject, Flags, Index, DataLength, Va, Flags, ComObject, Flags)) -> Result<Answer, Halt> {
    state.table.vertex_buffer(this.0)?;
    state.table.device7(device.0)?;
    if count.0 == 0 {
        return Ok(Answer::new(DD_OK));
    }
    let (bytes, built) = strided_vertices(&mut state, data.get(), (count.0, fvf.0, true))?;
    process(&mut state, Target { buffer: this.0, device: device.0, op: op.0, from: dst_idx.0, flags: flags.0 }, (&bytes, built))
}

/// IDirect3DVertexBuffer::ProcessVertices。Direct3D 6 の装置は、描くときと同じく選んだビューポートと材料と光を使う。
///
/// # Errors
///
/// [`process_vertices`] の訳に加え、Direct3D 6 までの装置でないなら扱わない使い方。
pub fn process_vertices_early(state: Surfaces<'_>, (this, op, dst_idx, count, src, src_idx, device, flags): Buffers) -> Result<Answer, Halt> {
    let core = state.table.core_of(device.0);
    state.table.early_of(core)?;
    let fvf = state.table.vertex_buffer(src.0)?.fvf;
    if let Some(answer) = ready(state.table, core, (fvf, 0))? {
        return Ok(Answer::new(answer));
    }
    process_vertices(state, (this, op, dst_idx, count, src, src_idx, ComObject(core), flags))
}

#[cfg(test)]
mod tests;
