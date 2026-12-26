//! D3DDRAWPRIMITIVESTRIDEDDATA から、FVF の並びにした平らな頂点のバイト列を組み立てる。

use sake_raster::fixed3d::fvf_stride;
use crate::ddraw::api::read_words;
use crate::ddraw::cases::DdrawCase;
use super::super::api::read_in;
use sake_ddraw_core::buffers::{Part, Row, place, strided_fvf, strided_parts};
use sake_ddraw_core::buffers::words_of;
use sake::end::End;
use sake::win::ctx::Ctx;
use crate::ddraw::Ddraw;
use sake::win::api::unsupported;
use sake::win::state;

/// strided の頂点を読んで平らにする。返り値は (バイト列, 位置を XYZ に直した FVF)。
///
/// 構造は position・normal・diffuse・specular・texture[8] の {指し先, ストライド} の対の並び
/// (96 バイト)。位置は DrawPrimitiveStrided でも ProcessVerticesStrided でも 3 個の float で、
/// FVF に位置の形が無ければ XYZ を足したものとして並べる。`read_normal` が偽なら法線の配列は
/// 読まず 0 のままにする (ライティングの切れた描画では実機も NULL を読まない)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32, u32, bool) -> Result<(Vec<u8>, u32), End>)]
pub(super) fn read_strided_vertices(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, data: u32, count: u32, fvf: u32, read_normal: bool) -> Result<(Vec<u8>, u32), End> {
    let desc: [u32; 24] = read_words(ctx, api, data)?;
    let pair = |index: usize| match desc.as_chunks::<2>().0.get(index) {
        Some(&[ptr, stride]) => Ok((ptr, stride)),
        None => Err(state("strided の配列の番号")),
    };
    let build_fvf = strided_fvf(fvf);
    let stride = fvf_stride(build_fvf);
    if stride == 0 {
        return Err(unsupported(api, DdrawCase::SourceVertexWithoutPosition));
    }
    let parts = strided_parts(build_fvf, read_normal);
    let mut bytes = Vec::new();
    for index in 0..count {
        let mut words = vec![0u32; words_of(stride)];
        for &Part { array, length, word } in &parts {
            let (ptr, elem_stride) = pair(array)?;
            let at = Row { base: ptr, stride: elem_stride }.at(index).ok_or(state("頂点の番地"))?;
            place(&mut words, word, &read_in(ctx, api, at, length)?);
        }
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    Ok((bytes, build_fvf))
}
