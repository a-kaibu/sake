//! 頂点バッファの ProcessVertices。

use super::*;

/// IDirect3DVertexBuffer7::ProcessVertices。XYZ 系の源を変換して行き先のバッファへ書く。
///
/// 実機 (RGB エミュレーション) は `op` の TRANSFORM・CLIP・EXTENTS の有無や、範囲の外れ・
/// 行き先の FVF の不一致でエラーにせず DD_OK を返す (guest/d3d7pv.golden)。測った形では
/// 画面の座標に 10^-6 が乗る ([`Screen::placed`])。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Index, DataLength, ComObject, Index, ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn process_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, (this, op, dst_idx, count, src, src_idx, device, flags): (ComObject, Flags, Index, DataLength, ComObject, Index, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::ProcessVertices";
    let dst = vertex_buffer(ctx.dll(), API, this.0)?;
    let source = vertex_buffer(ctx.dll(), API, src.0)?;
    let _ = device7(ctx.dll(), API, device.0)?;
    if count.0 == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let dst_stride = fvf_stride(dst.fvf);
    let dst_fields = (dst.fvf, dst.memory, dst.numverts);
    let (src_fvf, src_memory, src_numverts, src_stride) = (source.fvf, source.memory, source.numverts, fvf_stride(source.fvf));
    if src_fvf & 0x0e != 0x02 {
        return Err(unsupported(API, DdrawCase::SourceVertexNotXyz));
    }
    if dst_stride == 0 || src_stride == 0 {
        return Err(unsupported(API, DdrawCase::VertexBufferWithoutPosition));
    }
    let available = Window { total: src_numverts, from: src_idx.0, wanted: count.0 }.available();
    if available == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let src_first = Row { base: src_memory, stride: src_stride }.at(src_idx.0).ok_or(state("頂点の番地"))?;
    let bytes_len = Run { count: available, stride: src_stride }.bytes().ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(ctx, API, src_first, bytes_len)?;
    process_vertices_core(ctx, API, &ProcessVerticesArgs { dst: dst_fields, op: op.0, dst_idx: dst_idx.0, device: device.0, flags: flags.0, bytes: &bytes, src_fvf })
}

/// process_vertices_core の引数の束ね。
pub(in crate::ddraw) struct ProcessVerticesArgs<'a> {
    /// 行き先の (fvf, メモリの番地, 頂点の数)。
    pub(in crate::ddraw) dst: (u32, u32, u32),
    /// 変換の演算のビット。
    pub(in crate::ddraw) op: u32,
    /// 行き先の最初の頂点の番号。
    pub(in crate::ddraw) dst_idx: u32,
    /// IDirect3DDevice7 のオブジェクト。
    pub(in crate::ddraw) device: u32,
    /// DONOTCOPYDATA などのフラグ。
    pub(in crate::ddraw) flags: u32,
    /// 源の頂点の平らなバイト列。
    pub(in crate::ddraw) bytes: &'a [u8],
    /// 源の FVF。
    pub(in crate::ddraw) src_fvf: u32,
}

/// ProcessVertices の変換と書き戻し — 平らな源のバイト列から行き先へ。Strided と共有。
pub(in crate::ddraw) fn process_vertices_core(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, args: &ProcessVerticesArgs<'_>) -> Result<Reply, End> {
    const D3DVOP_LIGHT: u32 = 1u32 << 10;
    let ProcessVerticesArgs { dst, op, dst_idx, device, flags, bytes, src_fvf } = *args;
    let (dst_fvf, dst_memory, dst_numverts) = dst;
    let dst_stride = fvf_stride(dst_fvf);
    let src_stride = fvf_stride(src_fvf);
    if dst_stride == 0 || src_stride == 0 {
        return Err(unsupported(api, DdrawCase::VertexBufferWithoutPosition));
    }
    let transformed = xyz_transform(ctx, api, device, bytes, src_fvf, op & D3DVOP_LIGHT != 0)?;
    let dev = device7(ctx.dll(), api, device)?;
    let viewport = dev.viewport;
    // Direct3D 6 の装置は端をずらさない (実機: d3d6vb.golden の process)。
    let screen = if dev.early.is_some() { Screen::early(&viewport) } else { Screen::of(&viewport) };
    let depth = [viewport[4], viewport[5]].map(f32::from_bits);
    let mut made = Vec::new();
    for vertex in &transformed {
        let Some(vertex) = processed(vertex, &screen, depth) else { return Err(unsupported(api, DdrawCase::VertexWithoutDepth)) };
        made.push(vertex);
    }
    let src_words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let src_stride_words = words_of(src_stride);
    let dst_stride_words = words_of(dst_stride);
    let writing = Writing { source: src_fvf, target: dst_fvf, lit: op & D3DVOP_LIGHT != 0, copy: flags & 1 == 0 };
    let target = Row { base: dst_memory, stride: dst_stride };
    for (at, (vertex, source)) in (dst_idx..dst_numverts).zip(made.iter().zip(src_words.chunks_exact(src_stride_words))) {
        let address = target.at(at).ok_or(state("頂点の番地"))?;
        let mut words = vec![0u32; dst_stride_words];
        if flags & 1 != 0 {
            // D3DPV_DONOTCOPYDATA: 変換で決まる位置だけを書き、色や uv は行き先にあった値を残す。
            let old = read_in(ctx, api, address, dst_stride)?;
            for (slot, word) in words.iter_mut().zip(old.as_chunks::<4>().0.iter()) {
                *slot = u32::from_le_bytes(*word);
            }
        }
        if !written(&mut words, vertex, source, writing) {
            return Err(unsupported(api, DdrawCase::DestVertexNotXyzOrRhw));
        }
        let mut bytes = Vec::with_capacity(sake::guest::host_len(dst_stride));
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        write_out(ctx, api, address, &bytes)?;
    }
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DVertexBuffer7::ProcessVerticesStrided。ユーザーのメモリの頂点を変換して書く。
///
/// 源は D3DDRAWPRIMITIVESTRIDEDDATA — position・normal・diffuse・specular・texture[8] の
/// {指し先, ストライド} の対の並び (96 バイト)。第5引数の FVF がどの配列を読むかを決める。
/// 実機 (RGB エミュレーション): 位置は FVF に無関係に必ず読む、色の無い源の行き先の色は
/// 0xffffffff、構造や位置の指し先の NULL はクラッシュする (guest/d3d7pvs.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Index, DataLength, Va, Flags, ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn process_vertices_strided(ctx: &mut Ctx<'_, '_, Ddraw>, (this, op, dst_idx, count, data, fvf, device, flags): (ComObject, Flags, Index, DataLength, Va, Flags, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::ProcessVerticesStrided";
    let dst = vertex_buffer(ctx.dll(), API, this.0)?;
    let dst_fields = (dst.fvf, dst.memory, dst.numverts);
    let _ = device7(ctx.dll(), API, device.0)?;
    if count.0 == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let (bytes, build_fvf) = crate::ddraw::d3d::strided::read_strided_vertices(ctx, API, data.get(), count.0, fvf.0, true)?;
    process_vertices_core(ctx, API, &ProcessVerticesArgs { dst: dst_fields, op: op.0, dst_idx: dst_idx.0, device: device.0, flags: flags.0, bytes: &bytes, src_fvf: build_fvf })
}

/// IDirect3DVertexBuffer::ProcessVertices。Direct3D 6 の装置は、描くときと同じく選んだビューポートと材料と光を使う。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Flags, Index, DataLength, ComObject, Index, ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn process_vertices_early(ctx: &mut Ctx<'_, '_, Ddraw>, (this, op, dst_idx, count, src, src_idx, device, flags): (ComObject, Flags, Index, DataLength, ComObject, Index, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer::ProcessVertices";
    let core = core_of(ctx.dll(), device.0);
    let _ = any_early(ctx.dll(), API, core)?;
    let _ = any_device7(ctx.dll(), API, core)?;
    match prepared_for(ctx, API, core, src.0, 0)? {
        Ok(core) => process_vertices(ctx, (this, op, dst_idx, count, src, src_idx, ComObject(core), flags)),
        Err(answer) => Ok(Reply::Return(answer)),
    }
}
