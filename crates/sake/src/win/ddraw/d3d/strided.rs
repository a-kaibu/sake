//! D3DDRAWPRIMITIVESTRIDEDDATA から、FVF の並びにした平らな頂点のバイト列を組み立てる。

use super::super::api::read_in;
use super::vb::vertex_slots;
use super::fvf_stride;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::{Env, Reply, Windows, state};
use crate::win::api::At;

/// strided の頂点の入力 — 構造の番地・頂点の数・FVF・法線を読むか。
pub(super) struct StridedSource {
    pub(super) data: u32,
    pub(super) count: u32,
    pub(super) fvf: u32,
    pub(super) read_normal: bool,
}

/// strided の頂点を読んで平らにする。返り値は (バイト列, 位置を XYZ に直した FVF)。
///
/// 構造は position・normal・diffuse・specular・texture[8] の {指し先, ストライド} の対の並び
/// (96 バイト)。位置は DrawPrimitiveStrided でも ProcessVerticesStrided でも 3 個の float で、
/// FVF に位置の形が無ければ XYZ を足したものとして並べる。`read_normal` が偽なら法線の配列は
/// 読まず 0 のままにする (ライティングの切れた描画では実機も NULL を読まない)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない構造や頂点なら `End`
/// - 後: count 個の頂点を FVF の平らな並びにしたバイト列
/// - 変える: env, win
/// - 失敗: 変えうる env — 読む途中で止まる
pub(super) fn read_strided_vertices(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, source: StridedSource) -> Result<Result<(Vec<u8>, u32), Reply>, End> {
    let StridedSource { data, count, fvf, read_normal } = source;
    let desc = match read_in(win, env, at, api, data, 96)? {
        Ok(desc) => desc,
        Err(reply) => return Ok(Err(reply)),
    };
    let pair = |index: usize| {
        let at = index.saturating_mul(8);
        let ptr = u32::from_le_bytes(desc.get(at..at.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
        let stride = u32::from_le_bytes(desc.get(at.saturating_add(4)..at.saturating_add(8)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
        (ptr, stride)
    };
    let build_fvf = if fvf & 0x0e == 0 { fvf | 0x02 } else { fvf };
    let stride = fvf_stride(build_fvf);
    if stride == 0 {
        return Err(unsupported(api, "位置の形のない源の頂点"));
    }
    let (diffuse_slot, specular_slot, uv_slot) = vertex_slots(build_fvf);
    let tex_pairs = build_fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    let has_normal = build_fvf & 0x10 != 0;
    let mut bytes = Vec::new();
    for index in 0..count {
        let mut words = vec![0u32; crate::guest::host_len(stride.checked_div(4).unwrap_or(1))];
        let read_element = |win: &mut Windows, env: &mut Env<'_>, array: usize, length: u32| -> Result<Result<Vec<u8>, Reply>, End> {
            let (ptr, elem_stride) = pair(array);
            let addr = ptr.checked_add(index.checked_mul(elem_stride).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?;
            read_in(win, env, at, api, addr, length)
        };
        let pos = match read_element(win, env, 0, 12)? {
            Ok(pos) => pos,
            Err(reply) => return Ok(Err(reply)),
        };
        for (slot, chunk) in pos.as_chunks::<4>().0.iter().enumerate() {
            if let Some(word) = words.get_mut(slot) {
                *word = u32::from_le_bytes(*chunk);
            }
        }
        if has_normal && read_normal {
            let normal = match read_element(win, env, 1, 12)? {
                Ok(normal) => normal,
                Err(reply) => return Ok(Err(reply)),
            };
            for (at, chunk) in normal.as_chunks::<4>().0.iter().enumerate() {
                if let Some(word) = words.get_mut(3usize.saturating_add(at)) {
                    *word = u32::from_le_bytes(*chunk);
                }
            }
        }
        if let Some(slot) = diffuse_slot {
            let diffuse = match read_element(win, env, 2, 4)? {
                Ok(diffuse) => diffuse,
                Err(reply) => return Ok(Err(reply)),
            };
            if let Some(word) = words.get_mut(slot) {
                *word = u32::from_le_bytes(diffuse.as_chunks::<4>().0.first().copied().unwrap_or([0; 4]));
            }
        }
        if let Some(slot) = specular_slot {
            let specular = match read_element(win, env, 3, 4)? {
                Ok(specular) => specular,
                Err(reply) => return Ok(Err(reply)),
            };
            if let Some(word) = words.get_mut(slot) {
                *word = u32::from_le_bytes(specular.as_chunks::<4>().0.first().copied().unwrap_or([0; 4]));
            }
        }
        for tex in 0..tex_pairs {
            let uv = match read_element(win, env, crate::guest::host_len(tex.saturating_add(4)), 8)? {
                Ok(uv) => uv,
                Err(reply) => return Ok(Err(reply)),
            };
            let base = uv_slot.saturating_add(crate::guest::host_len(tex).saturating_mul(2));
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
    Ok(Ok((bytes, build_fvf)))
}
