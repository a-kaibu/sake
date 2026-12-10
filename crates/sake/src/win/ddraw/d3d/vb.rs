//! IDirect3DVertexBuffer7 の生成・ロックと、頂点バッファからの描画。

use super::super::api::{DD_OK, adopt, new_object, read_in, retain, write_out};
use super::super::Kind;
use super::render::{parse_vertices, remap_by_indices, render};
use super::xyz::{XyzDrawArgs, draw_xyz_primitive, xyz_transform};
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

/// 頂点バッファの中で、色とテクスチャ座標の始まる DWORD の位置。
///
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: (diffuse, specular, uv) の位置。無いものは `None`
fn vertex_slots(fvf: u32) -> (Option<usize>, Option<usize>, usize) {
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
/// - 前: なし
/// - 拒む: 頂点バッファでない、装置でない、読めない頂点、書けない行き先、対応しない位置の形なら `End`
/// - 後: 読めた範囲の頂点を変換して書き DD_OK。頂点の数 0 も DD_OK
/// - 変える: env
/// - 失敗: 変えうる env — 読み書きの途中で止まる
pub(in crate::win::ddraw) fn process_vertices(win: &mut Windows, env: &mut Env<'_>, _: At, [this, op, dst_idx, count, src, src_idx, device, flags]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::ProcessVertices";
    let dst = vertex_buffer(win, API, this)?;
    let source = vertex_buffer(win, API, src)?;
    let _ = device7(win, API, device)?;
    if count == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let dst_stride = fvf_stride(dst.fvf);
    let dst_fields = (dst.fvf, dst.memory, dst.numverts);
    let (src_fvf, src_memory, src_numverts, src_stride) = (source.fvf, source.memory, source.numverts, fvf_stride(source.fvf));
    if src_fvf & 0x0e != 0x02 {
        return Err(unsupported(API, "XYZ でない源の頂点バッファ"));
    }
    if dst_stride == 0 || src_stride == 0 {
        return Err(unsupported(API, "位置の形のない頂点バッファ"));
    }
    let available = src_numverts.saturating_sub(src_idx).min(count);
    if available == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    let src_first = src_memory.checked_add(src_idx.checked_mul(src_stride).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?;
    let bytes_len = available.checked_mul(src_stride).ok_or(state("頂点の大きさ"))?;
    let bytes = read_in(win, env, API, src_first, bytes_len)?;
    process_vertices_core(win, env, API, &ProcessVerticesArgs { dst: dst_fields, op, dst_idx, device, flags, bytes: &bytes, src_fvf })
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
/// - 変える: env
/// - 失敗: 変えうる env — 読み書きの途中で止まる
fn process_vertices_core(win: &mut Windows, env: &mut Env<'_>, api: &'static str, args: &ProcessVerticesArgs<'_>) -> Result<Reply, End> {
    const D3DVOP_LIGHT: u32 = 1u32 << 10;
    let ProcessVerticesArgs { dst, op, dst_idx, device, flags, bytes, src_fvf } = *args;
    let (dst_fvf, dst_memory, dst_numverts) = dst;
    let dst_stride = fvf_stride(dst_fvf);
    let src_stride = fvf_stride(src_fvf);
    if dst_stride == 0 || src_stride == 0 {
        return Err(unsupported(api, "位置の形のない頂点バッファ"));
    }
    let transformed = xyz_transform(win, api, device, bytes, src_fvf, op & D3DVOP_LIGHT != 0)?;
    let dev = device7(win, api, device)?;
    let viewport = dev.viewport;
    let vpx = u16::try_from(viewport.first().copied().unwrap_or(0)).map(f32::from).unwrap_or(0.0);
    let vpy = u16::try_from(viewport.get(1).copied().unwrap_or(0)).map(f32::from).unwrap_or(0.0);
    let vpw = u16::try_from(viewport.get(2).copied().unwrap_or(0)).map(f32::from).unwrap_or(0.0);
    let vph = u16::try_from(viewport.get(3).copied().unwrap_or(0)).map(f32::from).unwrap_or(0.0);
    let minz = f32::from_bits(viewport.get(4).copied().unwrap_or(0));
    let maxz = f32::from_bits(viewport.get(5).copied().unwrap_or(0x3f80_0000));
    // 実機の出力は 2^-20 だけ上へずれる (d3d7pv.golden — 8→8+2^-20、0→2^-20、-2→-2+2^-20)。
    let subpixel = f32::from_bits(0x3580_0000);
    let mut processed = Vec::new();
    for vertex in &transformed {
        if !vertex.w.is_finite() || vertex.w == 0.0 {
            continue;
        }
        let rhw = 1.0 / vertex.w;
        let ndc_x = vertex.x / vertex.w;
        let ndc_y = vertex.y / vertex.w;
        let ndc_z = vertex.z / vertex.w;
        processed.push(ProcessedVertex {
            x: vpx + (ndc_x + 1.0) * vpw / 2.0 + subpixel,
            y: vpy + (1.0 - ndc_y) * vph / 2.0 + subpixel,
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
    let tex_pairs = usize::try_from(dst_fvf.checked_shr(8).unwrap_or(0) & 0x0f).unwrap_or(0);
    for (index, vertex) in processed.iter().enumerate() {
        let at = dst_idx.checked_add(u32::try_from(index).map_err(|_| state("頂点の番号"))?).ok_or(state("頂点の番号"))?;
        if at >= dst_numverts {
            break;
        }
        let address = dst_memory.checked_add(at.checked_mul(dst_stride).ok_or(state("頂点の番地"))?).ok_or(state("頂点の番地"))?;
        let mut words = vec![0u32; dst_stride_words];
        if flags & 1 != 0 {
            // D3DPV_DONOTCOPYDATA: 変換で決まる位置だけを書き、色や uv は行き先にあった値を残す。
            let old = read_in(win, env, api, address, dst_stride)?;
            for (slot, word) in words.iter_mut().zip(old.as_chunks::<4>().0.iter()) {
                *slot = u32::from_le_bytes(*word);
            }
        }
        let position = [vertex.x.to_bits(), vertex.y.to_bits(), vertex.z.to_bits(), vertex.rhw.to_bits()];
        let length = match dst_fvf & 0x0e {
            0x04 => 4,
            0x02 => 3,
            _ => return Err(unsupported(api, "XYZ か XYZRHW でない行き先の頂点バッファ")),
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
        let mut bytes = Vec::with_capacity(usize::try_from(dst_stride).unwrap_or(0));
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        write_out(win, env, api, address, &bytes)?;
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
/// - 前: なし
/// - 拒む: 頂点バッファでない、装置でない、読めない構造や頂点、書けない行き先なら `End`
/// - 後: 頂点を変換して書き DD_OK。頂点の数 0 も DD_OK
/// - 変える: env, win
/// - 失敗: 変えうる env — 読み書きの途中で止まる
pub(in crate::win::ddraw) fn process_vertices_strided(win: &mut Windows, env: &mut Env<'_>, _: At, [this, op, dst_idx, count, data, fvf, device, flags]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::ProcessVerticesStrided";
    let dst = vertex_buffer(win, API, this)?;
    let dst_fields = (dst.fvf, dst.memory, dst.numverts);
    let _ = device7(win, API, device)?;
    if count == 0 {
        return Ok(Reply::Return(DD_OK));
    }
    // 構造を読む — 12 対の {指し先, ストライド}
    let desc = read_in(win, env, API, data, 96)?;
    let pair = |index: usize| {
        let at = index.saturating_mul(8);
        let ptr = u32::from_le_bytes(desc.get(at..at.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
        let stride = u32::from_le_bytes(desc.get(at.saturating_add(4)..at.saturating_add(8)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
        (ptr, stride)
    };
    // 源の FVF の並びに平らなバイト列を組み立てる — 位置は FVF に無関係に XYZ として読む
    let build_fvf = if fvf & 0x0e == 0 { fvf | 0x02 } else { fvf };
    let stride = fvf_stride(build_fvf);
    if stride == 0 {
        return Err(unsupported(API, "位置の形のない源の頂点"));
    }
    let (diffuse_slot, specular_slot, uv_slot) = vertex_slots(build_fvf);
    let tex_pairs = build_fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    let has_normal = build_fvf & 0x10 != 0;
    let mut bytes = Vec::new();
    for index in 0..count {
        let mut words = vec![0u32; usize::try_from(stride.checked_div(4).unwrap_or(1)).unwrap_or(1)];
        // 配列を読む小さな閉じかた — pair の番号・要素の大きさ・ずらしから
        let read_element = |win: &mut Windows, env: &mut Env<'_>, array: usize, length: u32| -> Result<Vec<u8>, End> {
            let (ptr, elem_stride) = pair(array);
            let at = ptr.checked_add(index.checked_mul(elem_stride).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?;
            read_in(win, env, API, at, length)
        };
        // 位置 — 3 個の float
        let pos = read_element(win, env, 0, 12)?;
        for (slot, chunk) in pos.as_chunks::<4>().0.iter().enumerate() {
            if let Some(word) = words.get_mut(slot) {
                *word = u32::from_le_bytes(*chunk);
            }
        }
        // 法線 — 位置の直後
        if has_normal {
            let normal = read_element(win, env, 1, 12)?;
            for (at, chunk) in normal.as_chunks::<4>().0.iter().enumerate() {
                if let Some(word) = words.get_mut(3usize.saturating_add(at)) {
                    *word = u32::from_le_bytes(*chunk);
                }
            }
        }
        if let Some(slot) = diffuse_slot {
            let diffuse = read_element(win, env, 2, 4)?;
            if let Some(word) = words.get_mut(slot) {
                *word = u32::from_le_bytes(diffuse.as_chunks::<4>().0.first().copied().unwrap_or([0; 4]));
            }
        }
        if let Some(slot) = specular_slot {
            let specular = read_element(win, env, 3, 4)?;
            if let Some(word) = words.get_mut(slot) {
                *word = u32::from_le_bytes(specular.as_chunks::<4>().0.first().copied().unwrap_or([0; 4]));
            }
        }
        for tex in 0..tex_pairs {
            let uv = read_element(win, env, usize::try_from(tex.saturating_add(4)).unwrap_or(4), 8)?;
            let base = uv_slot.saturating_add(usize::try_from(tex).unwrap_or(0).saturating_mul(2));
            for (at, chunk) in uv.as_chunks::<4>().0.iter().enumerate() {
                if let Some(word) = words.get_mut(base.saturating_add(at)) {
                    *word = u32::from_le_bytes(*chunk);
                }
            }
        }
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    process_vertices_core(win, env, API, &ProcessVerticesArgs { dst: dst_fields, op, dst_idx, device, flags, bytes: &bytes, src_fvf: build_fvf })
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
/// # 契約
/// - 前: なし
/// - 拒む: 頂点バッファか装置のオブジェクトでないなら `End`
/// - 後: フラグ 0 なら DD_OK。装置が NULL なら DDERR_INVALIDOBJECT、フラグが 0 でなければ
///   E_INVALIDARG (実機: d3d7misc.golden の opt・opt-null・opt-flags)
/// - 変える: なし
pub(in crate::win::ddraw) fn optimize(win: &mut Windows, _: &mut Env<'_>, _: At, [this, device, flags]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "IDirect3DVertexBuffer7::Optimize";
    const DDERR_INVALIDOBJECT: u32 = 0x8876_0082;
    const E_INVALIDARG: u32 = 0x8007_0057;
    let _ = vertex_buffer(win, API, this)?;
    if device == 0 {
        return Ok(Reply::Return(DDERR_INVALIDOBJECT));
    }
    let _ = device7(win, API, device)?;
    if flags != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    Ok(Reply::Return(DD_OK))
}
