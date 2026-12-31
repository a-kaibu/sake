//! 描く頂点の列: 索引の並べ替えと、画面座標の頂点と、strided の配列の読み。

use sake_num::Clamped as _;
use sake_raster::fixed3d::fvf_stride;
use sake_raster::soft3d::vertex::Vertex;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::borrow::Surfaces;
use crate::buffers::{Part, Row, Run, place, strided_fvf, strided_parts, words_of};
use crate::cases::DdrawCase;
use crate::device7::broken;
use crate::vertices::{picked, unpicked, vertices};

/// ゲストの番地の 16 ビットの索引の列。
#[derive(Clone, Copy)]
pub(super) struct Indices {
    pub(super) at: u32,
    pub(super) count: u32,
}

/// `run` の頂点の列を読む。
pub(super) fn read_run(state: &mut Surfaces<'_>, at: u32, run: Run) -> Result<Vec<u8>, Halt> {
    let length = run.bytes().ok_or(broken("頂点の大きさ"))?;
    state.read(Va::new(at), usize::clamped(length))
}

/// 索引で頂点を並べ替える。実機は範囲外の索引で落ちるので、超える索引は扱えない使い方とする。
/// 索引が無ければ頂点をそのまま返す。二つ目は索引が一度も指さない頂点。
pub(super) fn remap<T: Copy>(state: &mut Surfaces<'_>, indices: Option<Indices>, verts: Vec<T>) -> Result<(Vec<T>, Vec<T>), Halt> {
    let Some(Indices { at, count }) = indices else { return Ok((verts, Vec::new())) };
    let words = read_run(state, at, Run { count, stride: 2 })?;
    let ordered = picked(&verts, &words).ok_or(Halt::Refused(DdrawCase::IndexBeyondVertices.into()))?;
    Ok((ordered, unpicked(&verts, &words)))
}

/// 頂点のバイト列を count 個の TLVERTEX として読む。
pub(super) fn screen_vertices(bytes: &[u8], count: u32) -> Result<Vec<Vertex>, Halt> {
    vertices(bytes, usize::clamped(count)).ok_or(broken("頂点の読み"))
}

/// strided の頂点を読んで平らにする。返り値は (バイト列, 位置を XYZ に直した FVF)。
///
/// 構造は position・normal・diffuse・specular・texture[8] の {指し先, ストライド} の対の並び
/// (96 バイト)。位置は DrawPrimitiveStrided でも ProcessVerticesStrided でも 3 個の float で、
/// FVF に位置の形が無ければ XYZ を足したものとして並べる。`read_normal` が偽なら法線の配列は
/// 読まず 0 のままにする (ライティングの切れた描画では実機も NULL を読まない)。
pub(super) fn strided_vertices(state: &mut Surfaces<'_>, data: u32, (count, fvf, read_normal): (u32, u32, bool)) -> Result<(Vec<u8>, u32), Halt> {
    let desc: [u32; 24] = state.words(Va::new(data))?;
    let pair = |index: usize| match desc.as_chunks::<2>().0.get(index) {
        Some(&[ptr, stride]) => Ok((ptr, stride)),
        None => Err(broken("strided の配列の番号")),
    };
    let build = strided_fvf(fvf);
    let stride = fvf_stride(build);
    if stride == 0 {
        return Err(Halt::Refused(DdrawCase::SourceVertexWithoutPosition.into()));
    }
    let parts = strided_parts(build, read_normal);
    let mut bytes = Vec::new();
    for index in 0..count {
        let mut words = vec![0u32; words_of(stride)];
        for &Part { array, length, word } in &parts {
            let (ptr, step) = pair(array)?;
            let at = Row { base: ptr, stride: step }.at(index).ok_or(broken("頂点の番地"))?;
            place(&mut words, word, &state.read(Va::new(at), usize::clamped(length))?);
        }
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    Ok((bytes, build))
}
