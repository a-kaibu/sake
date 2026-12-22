//! IDirect3DVertexBuffer7 の生成・ロックと、頂点バッファからの描画。

use crate::win::cases::DdrawCase;
use super::super::api::{DD_OK, read_in, write_out};
use super::super::refs::{draw_version, new_object, owned};
use super::super::Kind;
use super::render::{parse_vertices, remap_by_indices, render};
use super::xyz::{XyzDrawArgs, draw_xyz_primitive, xyz_transform};
use super::{d3d7_owner, device7, fvf_stride, vertex_buffer};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::guest::PageLen;
use crate::win::api::unsupported;
use crate::win::{Reply, state};

/// # 契約
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない desc、作れないメモリなら `End`
/// - 後: 頂点バッファを参照の数 1 で作って番地を書く。頂点の数 0 と、IDirectDraw・2 から求めた IDirect3D7 は E_INVALIDARG、FVF 0・大きすぎる desc も
///   通る (実機: d3d7vb.golden)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作る途中で止まる。オブジェクトは覚えない
/// - 順序: メモリを用意し、IDirect3D7 の持ち主の参照を増やしてからオブジェクトを覚える
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn create_vertex_buffer(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, unused): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateVertexBuffer";
    let maker = d3d7_owner(ctx, API, this)?;
    // 実機: IDirectDraw・2 から求めた IDirect3D7 は頂点バッファを作れない (ddshare.golden の vertices)。
    if !draw_version(ctx.dll(), API, maker)?.held() {
        return Ok(Reply::Return(E_INVALIDARG_VB));
    }
    let bytes = read_in(ctx, API, desc, 16)?;
    let numverts = crate::win::api::le_i32_at(&bytes, 3).cast_unsigned();
    let fvf = crate::win::api::le_i32_at(&bytes, 2).cast_unsigned();
    if numverts == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VB));
    }
    let stride = fvf_stride(fvf);
    let size = stride.checked_mul(numverts).ok_or(unsupported(API, DdrawCase::VertexBufferTooLarge))?;
    let reserved = PageLen::covering(size).ok_or(unsupported(API, DdrawCase::VertexBufferTooLarge))?;
    let base = super::super::needs::allocate_pixels(ctx, reserved)?;
    let owner = owned(ctx, API, maker, 1)?;
    let kind = Kind::VertexBuffer7(super::super::VertexBuffer7 { owner, fvf, numverts, memory: base.get() });
    let addr = new_object(ctx, &super::super::vtables::IDIRECT3DVERTEXBUFFER7, kind)?;
    write_out(ctx, API, out, &addr.to_le_bytes())?;
    let _ = unused;
    Ok(Reply::Return(DD_OK))
}

const E_INVALIDARG_VB: u32 = 0x8007_0057;

/// # 契約
/// - 拒む: 頂点バッファでない、書けない出力なら `End`
/// - 後: バッファのメモリの番地と大きさ (頂点の数×大きさ) を書く。実機は重ねてロックしても
///   DD_OK (d3d7vb.golden の lock-twice) — 状態は持たない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn vb_lock(ctx: &mut Ctx<'_, '_, Ddraw>, (this, flags, data, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Lock";
    let vb = vertex_buffer(ctx.dll(), API, this)?;
    let memory = vb.memory;
    let total = fvf_stride(vb.fvf).saturating_mul(vb.numverts);
    write_out(ctx, API, data, &memory.to_le_bytes())?;
    write_out(ctx, API, size, &total.to_le_bytes())?;
    let _ = flags;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 頂点バッファでなければ `End`
/// - 後: なし — 実機はロックしていなくても DD_OK (d3d7vb.golden の unlock-bare)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn vb_unlock(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Unlock";
    vertex_buffer(ctx.dll(), API, this)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: 頂点バッファでない、書けない desc なら `End`
/// - 後: caps・fvf・頂点の数を書く — size は書かない (実機: d3d7vb.golden の getdesc、
///   0 のまま残る)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn vb_get_desc(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::GetVertexBufferDesc";
    let vb = vertex_buffer(ctx.dll(), API, this)?;
    let mut bytes = [0u8; 12];
    let fields = [0u32, vb.fvf, vb.numverts];
    for (chunk, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(fields.iter()) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    let addr = desc.checked_add(4).ok_or(state("desc の番地"))?;
    write_out(ctx, API, addr, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// 頂点バッファの中で、色とテクスチャ座標の始まる DWORD の位置。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: (diffuse, specular, uv) の位置。無いものは `None`
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> (Option<usize>, Option<usize>, usize))]
pub(super) fn vertex_slots(fvf: u32) -> (Option<usize>, Option<usize>, usize) {
    let position = match fvf & 0x0e {
        0x02 => 3usize,
        0x04 => 4,
        _ => 0,
    };
    let normal = if fvf & 0x10 != 0 { 3usize } else { 0 };
    let diffuse_at = position.saturating_add(normal);
    let diffuse = if fvf & 0x40 != 0 { Some(diffuse_at) } else { None };
    let specular_at = diffuse_at.saturating_add(usize::from(diffuse.is_some()));
    let specular = if fvf & 0x80 != 0 { Some(specular_at) } else { None };
    let uv = specular_at.saturating_add(usize::from(specular.is_some()));
    (diffuse, specular, uv)
}

/// ProcessVertices で画面へ写した頂点。色はライティングを通した後の値。
struct ProcessedVertex {
    x: f32,
    y: f32,
    z: f32,
    rhw: f32,
    color: u32,
}

/// IDirect3DVertexBuffer7::ProcessVertices。XYZ 系の源を変換して行き先のバッファへ書く。
///
/// 実機 (RGB エミュレーション) は `op` の TRANSFORM・CLIP・EXTENTS の有無や、範囲の外れ・
/// 行き先の FVF の不一致でエラーにせず DD_OK を返す (guest/d3d7pv.golden)。測った形では
/// 画面の座標に 2^-20 の subpixel の重りが乗る。
///
/// # 契約
/// - 拒む: 頂点バッファでない、装置でない、読めない頂点、書けない行き先、対応しない位置の形なら `End`
/// - 後: 読めた範囲の頂点を変換して書き DD_OK。頂点の数 0 も DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn process_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, (this, op, dst_idx, count, src, src_idx, device, flags): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::ProcessVertices";
    let dst = vertex_buffer(ctx.dll(), API, this)?;
    let source = vertex_buffer(ctx.dll(), API, src)?;
    let _ = device7(ctx.dll(), API, device)?;
    if count == 0 {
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
    let available = src_numverts.saturating_sub(src_idx).min(count);
    if available == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let src_first = src_memory.checked_add(src_idx.checked_mul(src_stride).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?;
    let bytes_len = available.checked_mul(src_stride).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(ctx, API, src_first, bytes_len)?;
    process_vertices_core(ctx, API, &ProcessVerticesArgs { dst: dst_fields, op, dst_idx, device, flags, bytes: &bytes, src_fvf })
}

/// process_vertices_core の引数の束ね。
struct ProcessVerticesArgs<'a> {
    /// 行き先の (fvf, メモリの番地, 頂点の数)。
    dst: (u32, u32, u32),
    /// 変換の演算のビット。
    op: u32,
    /// 行き先の最初の頂点の番号。
    dst_idx: u32,
    /// IDirect3DDevice7 のオブジェクト。
    device: u32,
    /// DONOTCOPYDATA などのフラグ。
    flags: u32,
    /// 源の頂点の平らなバイト列。
    bytes: &'a [u8],
    /// 源の FVF。
    src_fvf: u32,
}

/// ProcessVertices の変換と書き戻し — 平らな源のバイト列から行き先へ。Strided と共有。
///
/// # 契約
/// - 前: bytes は src_fvf の並びの頂点の列
/// - 拒む: 対応しない位置の形・書けない行き先なら `End`
/// - 後: 読めた範囲の頂点を変換して書き DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
fn process_vertices_core(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, args: &ProcessVerticesArgs<'_>) -> Result<Reply, End> {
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
    let screen = super::clip::Screen::of(&viewport);
    let minz = f32::from_bits(viewport.get(4).copied().unwrap_or(0));
    let maxz = f32::from_bits(viewport.get(5).copied().unwrap_or(0x3f80_0000));
    let mut processed = Vec::new();
    for vertex in &transformed {
        if !vertex.w.is_finite() || vertex.w == 0.0 {
            continue;
        }
        let rhw = 1.0 / vertex.w;
        let ndc_x = vertex.x / vertex.w;
        let ndc_y = vertex.y / vertex.w;
        let ndc_z = vertex.z / vertex.w;
        let (x, y) = screen.place(ndc_x, ndc_y);
        processed.push(ProcessedVertex {
            x,
            y,
            z: minz + ndc_z * (maxz - minz),
            rhw,
            color: vertex.color,
        });
    }
    let (src_diffuse, src_specular, src_uv) = vertex_slots(src_fvf);
    let src_words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let src_stride_words = usize::try_from(src_stride.checked_div(4).unwrap_or(1)).unwrap_or(1);
    let dst_stride_words = usize::try_from(dst_stride.checked_div(4).unwrap_or(1)).unwrap_or(1);
    let (dst_diffuse, dst_specular, dst_uv) = vertex_slots(dst_fvf);
    let tex_pairs = crate::guest::host_len(dst_fvf.checked_shr(8).unwrap_or(0) & 0x0f);
    for (index, vertex) in processed.iter().enumerate() {
        let at = dst_idx.checked_add(u32::try_from(index).map_err(|_| state("頂点の番号"))?).ok_or(state("頂点の番号"))?;
        if at >= dst_numverts {
            break;
        }
        let address = dst_memory.checked_add(at.checked_mul(dst_stride).ok_or(state("頂点の番地"))?).ok_or(state("頂点の番地"))?;
        let mut words = vec![0u32; dst_stride_words];
        if flags & 1 != 0 {
            // D3DPV_DONOTCOPYDATA: 変換で決まる位置だけを書き、色や uv は行き先にあった値を残す。
            let old = read_in(ctx, api, address, dst_stride)?;
            for (slot, word) in words.iter_mut().zip(old.as_chunks::<4>().0.iter()) {
                *slot = u32::from_le_bytes(*word);
            }
        }
        let position = [vertex.x.to_bits(), vertex.y.to_bits(), vertex.z.to_bits(), vertex.rhw.to_bits()];
        let length = match dst_fvf & 0x0e {
            0x04 => 4,
            0x02 => 3,
            _ => return Err(unsupported(api, DdrawCase::DestVertexNotXyzOrRhw)),
        };
        for (word, value) in words.iter_mut().zip(position.iter().take(length)) {
            *word = *value;
        }
        let src_base = index.checked_mul(src_stride_words).unwrap_or(0);
        let src_word = |slot: Option<usize>| slot.and_then(|at| src_words.get(src_base.saturating_add(at))).copied().unwrap_or(0);
        if flags & 1 == 0 && let Some(word) = dst_diffuse.and_then(|slot| words.get_mut(slot)) {
            *word = if op & D3DVOP_LIGHT != 0 || src_diffuse.is_none() { vertex.color } else { src_word(src_diffuse) };
        }
        // 源に specular が無ければ src_word は 0 — 初期値と同じなので書いても書かなくても同じ
        if flags & 1 == 0 && let Some(word) = dst_specular.and_then(|slot| words.get_mut(slot)) {
            *word = src_word(src_specular);
        }
        for pair in 0..if flags & 1 == 0 { tex_pairs } else { 0 } {
            let dst_at = dst_uv.saturating_add(pair.saturating_mul(2));
            let src_at = src_uv.saturating_add(pair.saturating_mul(2));
            if dst_at.saturating_add(1) < words.len() {
                let u = src_words.get(src_base.saturating_add(src_at)).copied().unwrap_or(0);
                let v = src_words.get(src_base.saturating_add(src_at).saturating_add(1)).copied().unwrap_or(0);
                if let Some(word) = words.get_mut(dst_at) {
                    *word = u;
                }
                if let Some(word) = words.get_mut(dst_at.saturating_add(1)) {
                    *word = v;
                }
            }
        }
        let mut bytes = Vec::with_capacity(crate::guest::host_len(dst_stride));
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
///
/// # 契約
/// - 拒む: 頂点バッファでない、装置でない、読めない構造や頂点、書けない行き先なら `End`
/// - 後: 頂点を変換して書き DD_OK。頂点の数 0 も DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn process_vertices_strided(ctx: &mut Ctx<'_, '_, Ddraw>, (this, op, dst_idx, count, data, fvf, device, flags): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::ProcessVerticesStrided";
    let dst = vertex_buffer(ctx.dll(), API, this)?;
    let dst_fields = (dst.fvf, dst.memory, dst.numverts);
    let _ = device7(ctx.dll(), API, device)?;
    if count == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let (bytes, build_fvf) = super::strided::read_strided_vertices(ctx, API, data, count, fvf, true)?;
    process_vertices_core(ctx, API, &ProcessVerticesArgs { dst: dst_fields, op, dst_idx, device, flags, bytes: &bytes, src_fvf: build_fvf })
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
///
/// # 契約
/// - 拒む: 装置か頂点バッファの種類が違う、NULL のバッファ、D3DFVF_TLVERTEX でも
///   位置だけの FVF でもない、読めない頂点や索引、頂点の数を超える索引なら `End`
/// - 後: 未知の種類は E_FAIL、数 0 は DD_OK。範囲を外れた頂点は描かない。それ以外は描いて DD_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点か索引の読み書きの途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, u32, u32, VbTake) -> Result<Reply, End>)]
fn draw_vb(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, this: u32, vb: u32, primtype: u32, flags: u32, take: VbTake) -> Result<Reply, End> {
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    let _ = device7(ctx.dll(), api, this)?;
    if vb == 0 {
        return Err(unsupported(api, DdrawCase::NullVertexBuffer));
    }
    let buffer = vertex_buffer(ctx.dll(), api, vb)?;
    let (fvf, numverts, memory) = (buffer.fvf, buffer.numverts, buffer.memory);
    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        return Ok(Reply::Return(E_FAIL));
    }
    let (VbTake::Run { count: items, .. } | VbTake::Indexed { count: items, .. }) = take;
    if items == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    if fvf != D3DFVF_TLVERTEX && fvf & 0x0e != 0x02 {
        return Err(unsupported(api, DdrawCase::DrawVertexBufferOtherFvf));
    }
    // (最初の頂点の番地, 読む頂点の数, 索引)。
    let (first, vertices, indices) = match take {
        VbTake::Run { start, count } => {
            let drawing = count.min(numverts.saturating_sub(start));
            if drawing == 0 {
                return Ok(Reply::Return(DD_OK));
            }
            let stride = if fvf == D3DFVF_TLVERTEX { 32 } else { fvf_stride(fvf) };
            (memory.checked_add(start.checked_mul(stride).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?, drawing, None)
        }
        VbTake::Indexed { indices, count } => (memory, numverts, Some((indices, count))),
    };
    if fvf != D3DFVF_TLVERTEX {
        return draw_xyz_primitive(ctx, XyzDrawArgs { api, this, primtype, fvf, vertices: first, count: vertices, flags, indices });
    }
    let bytes = read_in(ctx, api, first, vertices.checked_mul(32).ok_or(state("頂点の大きさ"))?)?;
    let verts = remap_by_indices(ctx, api, indices, parse_vertices(&bytes, vertices)?)?;
    render(ctx, api, this, primtype, &verts, Some(vb))
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、頂点バッファでないポインタ、
///   D3DFVF_TLVERTEX でないバッファ (描くとき)、読めない頂点なら `End`。NULL のバッファは
///   実機でクラッシュするので `End`
/// - 後: バッファの開始から数えた頂点で描く — DrawPrimitive と同じ規則。未知の種類は
///   E_FAIL (DrawPrimitive の DD_OK とは違う — d3d7vb.golden の drawvb-badtype)。
///   頂点の数 0 や範囲の外れも DD_OK で、はみ出す分は描かない
///   (d3d7vb.golden の drawvb-zero・drawvb-overrun)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点の読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn draw_primitive_vb(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, vb, start, count, flags): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    draw_vb(ctx, "IDirect3DDevice7::DrawPrimitiveVB", this, vb, primtype, flags, VbTake::Run { start, count })
}

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、頂点バッファでないポインタ、
///   D3DFVF_TLVERTEX でないバッファ (描くとき)、頂点の数を超える索引なら `End`。
///   NULL のバッファは実機でクラッシュするので `End`
/// - 後: 索引の示すバッファの頂点で描く — 索引はバッファの先頭からの絶対の位置。
///   未知の種類は E_FAIL。索引の数 0 は DD_OK (d3d7vb.golden)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頂点か索引の読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn draw_indexed_primitive_vb(ctx: &mut Ctx<'_, '_, Ddraw>, (this, primtype, vb, start, count, indices, index_count, flags): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    // 実機は索引をバッファの先頭から数える: start と count は描く頂点を決めない (d3d7vb.golden)。
    let _ = (start, count);
    draw_vb(ctx, "IDirect3DDevice7::DrawIndexedPrimitiveVB", this, vb, primtype, flags, VbTake::Indexed { indices, count: index_count })
}
/// # 契約
/// - 拒む: 頂点バッファか装置のオブジェクトでないなら `End`
/// - 後: フラグ 0 なら DD_OK。装置が NULL なら DDERR_INVALIDOBJECT、フラグが 0 でなければ
///   E_INVALIDARG (実機: d3d7misc.golden の opt・opt-null・opt-flags)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::ddraw) fn optimize(ctx: &mut Ctx<'_, '_, Ddraw>, (this, device, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Optimize";
    const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;
    const E_INVALIDARG: u32 = 0x8007_0057;
    let _ = vertex_buffer(ctx.dll(), API, this)?;
    if device == 0 {
        return Ok(Reply::Return(DDERR_INVALIDOBJECT));
    }
    let _ = device7(ctx.dll(), API, device)?;
    if flags != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}
