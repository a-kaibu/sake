//! IDirect3DVertexBuffer7 の生成・ロックと、頂点バッファからの描画。

use super::super::api::{DD_OK, adopt, new_object, read_in, retain, write_out};
use super::super::Kind;
use super::render::{parse_vertices, remap_by_indices, render};
use super::xyz::{XyzDrawArgs, draw_xyz_primitive};
use super::{d3d7_device, device7, fvf_stride, vertex_buffer};
use crate::end::End;
use crate::guest::{PAGE, align_up};
use crate::win::api::{At, unsupported};
use crate::win::{Env, Reply, Windows, state};

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3D7 のオブジェクトでない、読めない desc、作れないメモリなら `End`
/// - 後: 頂点バッファを参照の数 2 で作って番地を書く。頂点の数 0 は E_INVALIDARG、FVF 0・大きすぎる desc も
///   通る (実機: d3d7vb.golden)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 作る途中で止まる。オブジェクトは覚えない
/// - 順序: メモリを用意してからオブジェクトを覚える
pub(in crate::win::ddraw) fn create_vertex_buffer(win: &mut Windows, env: &mut Env<'_>, _: At, [this, desc, out, unused]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3D7::CreateVertexBuffer";
    let device = d3d7_device(win, API, this)?;
    let bytes = read_in(win, env, API, desc, 16)?;
    let numverts = crate::win::api::le_i32_at(&bytes, 3).cast_unsigned();
    let fvf = crate::win::api::le_i32_at(&bytes, 2).cast_unsigned();
    if numverts == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VB));
    }
    let stride = fvf_stride(fvf);
    let size = stride.checked_mul(numverts).ok_or(unsupported(API, "大きすぎる頂点バッファ"))?;
    let reserved = align_up(size.max(1), PAGE).ok_or(unsupported(API, "大きすぎる頂点バッファ"))?;
    let base = win.allocate(env, reserved, crate::win::vm::Origin::Surface)?.map_err(End::Limit)?;
    let kind = Kind::VertexBuffer7(super::super::VertexBuffer7 { device, fvf, numverts, memory: base.get() });
    let addr = new_object(win, env, &super::super::vtables::IDIRECT3DVERTEXBUFFER7, kind)?;
    // 実機: 頂点バッファは作られた時点で参照の数が 2 (d3d7vb.golden — AddRef は 3 を返す)。
    retain(win, API, addr)?;
    adopt(win, API, device)?;
    write_out(win, env, API, out, &addr.to_le_bytes())?;
    let _ = unused;
    Ok(Reply::Return(DD_OK))
}

const E_INVALIDARG_VB: u32 = 0x8007_0057;

/// # 契約
/// - 前: なし
/// - 拒む: 頂点バッファでない、書けない出力なら `End`
/// - 後: バッファのメモリの番地と大きさ (頂点の数×大きさ) を書く。実機は重ねてロックしても
///   DD_OK (d3d7vb.golden の lock-twice) — 状態は持たない
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(in crate::win::ddraw) fn vb_lock(win: &mut Windows, env: &mut Env<'_>, _: At, [this, flags, data, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Lock";
    let vb = vertex_buffer(win, API, this)?;
    let memory = vb.memory;
    let total = fvf_stride(vb.fvf).saturating_mul(vb.numverts);
    write_out(win, env, API, data, &memory.to_le_bytes())?;
    write_out(win, env, API, size, &total.to_le_bytes())?;
    let _ = flags;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 頂点バッファでなければ `End`
/// - 後: なし — 実機はロックしていなくても DD_OK (d3d7vb.golden の unlock-bare)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win::ddraw) fn vb_unlock(win: &mut Windows, _env: &mut Env<'_>, _: At, [this]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Unlock";
    vertex_buffer(win, API, this)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 前: なし
/// - 拒む: 頂点バッファでない、書けない desc なら `End`
/// - 後: caps・fvf・頂点の数を書く — size は書かない (実機: d3d7vb.golden の getdesc、
///   0 のまま残る)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(in crate::win::ddraw) fn vb_get_desc(win: &mut Windows, env: &mut Env<'_>, _: At, [this, desc]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::GetVertexBufferDesc";
    let vb = vertex_buffer(win, API, this)?;
    let mut bytes = [0u8; 12];
    let fields = [0u32, vb.fvf, vb.numverts];
    for (chunk, value) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(fields.iter()) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    let addr = desc.checked_add(4).ok_or(state("desc の番地"))?;
    write_out(win, env, API, addr, &bytes)?;
    Ok(Reply::Return(DD_OK))
}

/// 頂点バッファの描画に入る前の検査の結果。
enum VbDraw {
    /// 描ける: (頂点の数, メモリの番地, FVF)。
    Ready(u32, u32, u32),
    /// すぐ返す HRESULT。
    Reply(u32),
}

/// 頂点バッファの描画に共通の検査。`items` は頂点か索引の数。
///
/// # 契約
/// - 前: なし
/// - 拒む: 装置か頂点バッファの種類が違う、NULL のバッファ、D3DFVF_TLVERTEX でないなら `End`
/// - 後: 描けるならバッファの値。未知の種類は E_FAIL、数 0 は DD_OK
/// - 変える: なし
/// - 失敗: 何も変えない
fn vb_draw_parts(win: &Windows, api: &'static str, this: u32, vb: u32, primtype: u32, items: u32) -> Result<VbDraw, End> {
    const D3DPT_LINELIST: u32 = 2;
    const D3DPT_LINESTRIP: u32 = 3;
    const D3DPT_TRIANGLELIST: u32 = 4;
    const D3DPT_TRIANGLESTRIP: u32 = 5;
    const D3DFVF_TLVERTEX: u32 = 0x1c4;
    const E_FAIL: u32 = 0x8000_4005;
    let _ = device7(win, api, this)?;
    if vb == 0 {
        return Err(unsupported(api, "NULL の頂点バッファ (実機はクラッシュする)"));
    }
    let buffer = vertex_buffer(win, api, vb)?;
    let (fvf, numverts, memory) = (buffer.fvf, buffer.numverts, buffer.memory);
    if primtype != D3DPT_TRIANGLELIST && primtype != D3DPT_TRIANGLESTRIP && primtype != D3DPT_LINELIST && primtype != D3DPT_LINESTRIP {
        return Ok(VbDraw::Reply(E_FAIL));
    }
    if items == 0 {
        return Ok(VbDraw::Reply(DD_OK));
    }
    if fvf != D3DFVF_TLVERTEX && fvf & 0x0e != 0x02 {
        return Err(unsupported(api, "D3DFVF_TLVERTEX でも XYZ 系でもない頂点バッファの描画"));
    }
    Ok(VbDraw::Ready(numverts, memory, fvf))
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、頂点バッファでないポインタ、
///   D3DFVF_TLVERTEX でないバッファ (描くとき)、読めない頂点なら `End`。NULL のバッファは
///   実機でクラッシュするので `End`
/// - 後: バッファの開始から数えた頂点で描く — DrawPrimitive と同じ規則。未知の種類は
///   E_FAIL (DrawPrimitive の DD_OK とは違う — d3d7vb.golden の drawvb-badtype)。
///   頂点の数 0 や範囲の外れも DD_OK で、はみ出す分は描かない
///   (d3d7vb.golden の drawvb-zero・drawvb-overrun)
/// - 変える: env, win
/// - 失敗: 変えうる env — 頂点の読み書きの途中で止まる
pub(in crate::win::ddraw) fn draw_primitive_vb(win: &mut Windows, env: &mut Env<'_>, _: At, [this, primtype, vb, start, count, flags]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawPrimitiveVB";
    let (numverts, memory, fvf) = match vb_draw_parts(win, API, this, vb, primtype, count)? {
        VbDraw::Ready(numverts, memory, fvf) => (numverts, memory, fvf),
        VbDraw::Reply(code) => return Ok(Reply::Return(code)),
    };
    let available = numverts.saturating_sub(start);
    let drawing = count.min(available);
    if drawing == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let stride = if fvf == 0x1c4 { 32 } else { fvf_stride(fvf) };
    let first = memory.checked_add(start.checked_mul(stride).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?;
    if fvf != 0x1c4 {
        return draw_xyz_primitive(win, env, XyzDrawArgs { api: API, this, primtype, fvf, vertices: first, count: drawing, flags, indices: None });
    }
    let bytes_len = drawing.checked_mul(32).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, first, bytes_len)?;
    let verts = parse_vertices(&bytes, drawing)?;
    let _ = flags;
    render(win, env, API, this, primtype, &verts)
}

/// # 契約
/// - 前: なし
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、頂点バッファでないポインタ、
///   D3DFVF_TLVERTEX でないバッファ (描くとき)、頂点の数を超える索引なら `End`。
///   NULL のバッファは実機でクラッシュするので `End`
/// - 後: 索引の示すバッファの頂点で描く — 索引はバッファの先頭からの絶対の位置。
///   未知の種類は E_FAIL。索引の数 0 は DD_OK (d3d7vb.golden)
/// - 変える: env, win
/// - 失敗: 変えうる env — 頂点か索引の読み書きの途中で止まる
pub(in crate::win::ddraw) fn draw_indexed_primitive_vb(win: &mut Windows, env: &mut Env<'_>, _: At, [this, primtype, vb, start, count, indices, index_count, flags]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::DrawIndexedPrimitiveVB";
    let (numverts, memory, fvf) = match vb_draw_parts(win, API, this, vb, primtype, index_count)? {
        VbDraw::Ready(numverts, memory, fvf) => (numverts, memory, fvf),
        VbDraw::Reply(code) => return Ok(Reply::Return(code)),
    };
    if fvf != 0x1c4 {
        return draw_xyz_primitive(win, env, XyzDrawArgs { api: API, this, primtype, fvf, vertices: memory, count: numverts, flags, indices: Some((indices, index_count)) });
    }
    let bytes_len = numverts.checked_mul(32).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, memory, bytes_len)?;
    let idx_len = index_count.checked_mul(2).ok_or(state("索引の大きさ"))?;
    let idx_bytes = read_in(win, env, API, indices, idx_len)?;
    let verts = parse_vertices(&bytes, numverts)?;
    let remapped = remap_by_indices(API, &idx_bytes, index_count, &verts)?;
    let _ = (start, count, flags);
    render(win, env, API, this, primtype, &remapped)
}
