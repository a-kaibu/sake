//! D3DDRAWPRIMITIVESTRIDEDDATA から、FVF の並びにした平らな頂点のバイト列を組み立てる。

use crate::win::cases::DdrawCase;
use super::super::api::read_in;
use super::vb::vertex_slots;
use super::fvf_stride;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::api::unsupported;
use crate::win::state;

/// strided の頂点を読んで平らにする。返り値は (バイト列, 位置を XYZ に直した FVF)。
///
/// 構造は position・normal・diffuse・specular・texture[8] の {指し先, ストライド} の対の並び
/// (96 バイト)。位置は DrawPrimitiveStrided でも ProcessVerticesStrided でも 3 個の float で、
/// FVF に位置の形が無ければ XYZ を足したものとして並べる。`read_normal` が偽なら法線の配列は
/// 読まず 0 のままにする (ライティングの切れた描画では実機も NULL を読まない)。
///
/// # 契約
/// - 拒む: 読めない構造や頂点なら `End`
/// - 後: count 個の頂点を FVF の平らな並びにしたバイト列
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, u32, bool) -> Result<(Vec<u8>, u32), End>)]
pub(super) fn read_strided_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, data: u32, count: u32, fvf: u32, read_normal: bool) -> Result<(Vec<u8>, u32), End> {
    let desc = read_in(ctx, api, data, 96)?;
    let pair = |index: usize| {
        let at = index.saturating_mul(8);
        let ptr = u32::from_le_bytes(desc.get(at..at.saturating_add(4)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
        let stride = u32::from_le_bytes(desc.get(at.saturating_add(4)..at.saturating_add(8)).unwrap_or(&[0; 4]).try_into().unwrap_or([0; 4]));
        (ptr, stride)
    };
    let build_fvf = if fvf & 0x0e == 0 { fvf | 0x02 } else { fvf };
    let stride = fvf_stride(build_fvf);
    if stride == 0 {
        return Err(unsupported(api, DdrawCase::SourceVertexWithoutPosition));
    }
    let (diffuse_slot, specular_slot, uv_slot) = vertex_slots(build_fvf);
    let tex_pairs = build_fvf.checked_shr(8).unwrap_or(0) & 0x0f;
    let has_normal = build_fvf & 0x10 != 0;
    let mut bytes = Vec::new();
    for index in 0..count {
        let mut words = vec![0u32; usize::try_from(stride.checked_div(4).unwrap_or(1)).unwrap_or(1)];
        let read_element = |ctx: &mut Ctx<'_, '_, Ddraw>, array: usize, length: u32| -> Result<Vec<u8>, End> {
            let (ptr, elem_stride) = pair(array);
            let at = ptr.checked_add(index.checked_mul(elem_stride).ok_or(state("頂点の番号"))?).ok_or(state("頂点の番地"))?;
            read_in(ctx, api, at, length)
        };
        // (配列, バイト数, 頂点の中の語の位置): 位置、法線、拡散色、鏡面色、テクスチャ座標の順。
        let parts = [Some((0, 12, 0)), (has_normal && read_normal).then_some((1, 12, 3)), diffuse_slot.map(|slot| (2, 4, slot)), specular_slot.map(|slot| (3, 4, slot))]
            .into_iter()
            .flatten()
            .chain((0..tex_pairs).map(|tex| (usize::try_from(tex.saturating_add(4)).unwrap_or(4), 8, uv_slot.saturating_add(crate::guest::host_len(tex).saturating_mul(2)))));
        for (array, length, base) in parts {
            let element = read_element(ctx, array, length)?;
            for (at, chunk) in element.as_chunks::<4>().0.iter().enumerate() {
                if let Some(word) = words.get_mut(base.saturating_add(at)) {
                    *word = u32::from_le_bytes(*chunk);
                }
            }
        }
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    Ok((bytes, build_fvf))
}
