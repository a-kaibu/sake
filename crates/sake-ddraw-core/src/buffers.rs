//! 頂点バッファの計算: FVF の中の語の位置、strided の配列の組み立て、ProcessVertices の書く頂点。

use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_raster::soft3d::clip::{ClipVertex, Screen};

/// D3DFVF_XYZ。
const XYZ: u32 = 0x02;
/// D3DFVF_XYZRHW。
const XYZRHW: u32 = 0x04;
/// D3DFVF の位置の形のビット。
const POSITION: u32 = 0x0e;

/// FVF の頂点の中で、色とテクスチャ座標の始まる DWORD の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots {
    /// 拡散色。
    pub diffuse: Option<usize>,
    /// 鏡面色。
    pub specular: Option<usize>,
    /// 最初のテクスチャ座標の組。
    pub uv: usize,
}

/// `fvf` の頂点の中の位置。
///
/// # 契約
/// - 後: 位置・法線・予約の語の後に、ある色だけを詰めて、その後にテクスチャ座標 @test(sake_ddraw_core::buffers::tests::the_slots_follow_one_another)
///
/// 篩型で絞らない: FVF はどの値でも (ビットを見るだけ)
#[must_use]
pub fn slots(fvf: u32) -> Slots {
    let position = match fvf & POSITION {
        XYZ => 3usize,
        XYZRHW => 4,
        _ => 0,
    };
    let normal = if fvf & 0x10 != 0 { 3usize } else { 0 };
    // D3DFVF_RESERVED1 は位置と法線の後の 1 語。
    let reserved = usize::from(fvf & 0x20 != 0);
    let diffuse_at = position.saturating_add(normal).saturating_add(reserved);
    let diffuse = if fvf & 0x40 != 0 { Some(diffuse_at) } else { None };
    let specular_at = diffuse_at.saturating_add(usize::from(diffuse.is_some()));
    let specular = if fvf & 0x80 != 0 { Some(specular_at) } else { None };
    Slots { diffuse, specular, uv: specular_at.saturating_add(usize::from(specular.is_some())) }
}

/// strided の頂点を並べる FVF: 位置の形が無ければ XYZ を足したもの。
///
/// # 契約
/// - 後: 位置の形があるので、刻みは 0 でない @test(sake_ddraw_core::buffers::tests::strided_parts_stay_in_the_vertex)
///
/// 篩型で絞らない: FVF はどの値でも (ビットを見るだけ)
#[must_use]
pub const fn strided_fvf(fvf: u32) -> u32 {
    if fvf & POSITION == 0 { fvf | XYZ } else { fvf }
}

/// D3DDRAWPRIMITIVESTRIDEDDATA の一つの配列の、頂点の中の置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 配列の番号: 位置 0、法線 1、拡散色 2、鏡面色 3、テクスチャ座標は 4 から。
    pub array: usize,
    /// 一つの頂点あたりのバイト数。
    pub length: u32,
    /// 頂点の中の語の位置。
    pub word: usize,
}

/// `fvf` ([`strided_fvf`] を通したもの) の頂点を組み立てるのに読む配列。`read_normal` が偽なら法線の配列は読まない。
///
/// # 契約
/// - 後: 位置は FVF に無関係に必ず読み、どの部分も頂点の中に収まる @test(sake_ddraw_core::buffers::tests::strided_parts_stay_in_the_vertex)
///
/// 篩型で絞らない: FVF はどの値でも (ビットを見るだけ)
#[must_use]
pub fn strided_parts(fvf: u32, read_normal: bool) -> Vec<Part> {
    let at = slots(fvf);
    let mut parts = vec![Part { array: 0, length: 12, word: 0 }];
    if fvf & 0x10 != 0 && read_normal {
        parts.push(Part { array: 1, length: 12, word: 3 });
    }
    if let Some(word) = at.diffuse {
        parts.push(Part { array: 2, length: 4, word });
    }
    if let Some(word) = at.specular {
        parts.push(Part { array: 3, length: 4, word });
    }
    let mut word = at.uv;
    for tex in 0..(fvf >> 8 & 0x0f) {
        parts.push(Part { array: usize::clamped(tex.saturating_add(4)), length: 8, word });
        word = word.saturating_add(2);
    }
    parts
}

/// 配列の要素のバイト列 `element` を、頂点の語 `vertex` の `word` 番目から置く。頂点の外へ出る語は置かない。
///
/// 篩型で絞らない: 位置はどの値でも (外へは置かない)
pub fn place(vertex: &mut [u32], word: usize, element: &[u8]) {
    for (to, from) in vertex.iter_mut().skip(word).zip(element.as_chunks::<4>().0) {
        *to = u32::from_le_bytes(*from);
    }
}

/// ProcessVertices で画面へ写した頂点。色はライティングを通した後の値。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Processed {
    /// 画面の x。
    pub x: f32,
    /// 画面の y。
    pub y: f32,
    /// ビューポートの深度の範囲へ写した z。
    pub z: f32,
    /// w の逆数。
    pub rhw: f32,
    /// 色。
    pub color: u32,
}

/// 変換した頂点を画面へ写す。`depth` はビューポートの dvMinZ と dvMaxZ。
///
/// # 契約
/// - 後: w が有限でないか 0 なら `None`。ほかは画面の位置と、深度の範囲へ写した z @test(sake_ddraw_core::buffers::tests::a_vertex_needs_a_depth) @test(sake::guests d3d7pv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 浮動小数点はどの値でも (割れないものは `None`)
#[must_use]
pub fn processed(vertex: &ClipVertex, screen: &Screen, depth: [f32; 2]) -> Option<Processed> {
    if !vertex.w.is_finite() || vertex.w == 0.0 {
        return None;
    }
    let rhw = 1.0 / vertex.w;
    let [x, y] = screen.placed([vertex.x, vertex.y], rhw);
    let [nearest, farthest] = depth;
    Some(Processed { x, y, z: nearest + vertex.z * rhw * (farthest - nearest), rhw, color: vertex.color })
}

/// ProcessVertices の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Writing {
    /// 源の FVF。
    pub source: u32,
    /// 行き先の FVF。
    pub target: u32,
    /// D3DVOP_LIGHT。
    pub lit: bool,
    /// D3DPV_DONOTCOPYDATA が無い。
    pub copy: bool,
}

/// 行き先の頂点の語 `words` (元の値か 0) に、写した頂点と源の頂点の語 `source` を書く。
/// 行き先の FVF に位置の形が無ければ偽で、何も書かない。
///
/// # 契約
/// - 後: 位置は写した値 (XYZ なら 3 語、XYZRHW なら 4 語)。写すときは、色は源の色かライティングの色、鏡面色は源の値 (無ければ 0)、
///   テクスチャ座標は行き先の組の数だけ源から。写さないときは位置の外を変えない @test(sake_ddraw_core::buffers::tests::without_copying_only_the_position_changes) @test(sake::guests d3d7pv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語と FVF はどの値でも (外へは書かない)
#[must_use]
pub fn written(words: &mut [u32], vertex: &Processed, source: &[u32], writing: Writing) -> bool {
    let length = match writing.target & POSITION {
        XYZRHW => 4,
        XYZ => 3,
        _ => return false,
    };
    let position = [vertex.x.to_bits(), vertex.y.to_bits(), vertex.z.to_bits(), vertex.rhw.to_bits()];
    for (word, value) in words.iter_mut().zip(position.iter().take(length)) {
        *word = *value;
    }
    if !writing.copy {
        return true;
    }
    let (from, to) = (slots(writing.source), slots(writing.target));
    let kept = |slot: Option<usize>| slot.and_then(|at| source.get(at)).copied().absent(Absent::NotFound, 0);
    if let Some(word) = to.diffuse.and_then(|slot| words.get_mut(slot)) {
        *word = if writing.lit || from.diffuse.is_none() { vertex.color } else { kept(from.diffuse) };
    }
    if let Some(word) = to.specular.and_then(|slot| words.get_mut(slot)) {
        *word = kept(from.specular);
    }
    let (mut at, mut out) = (from.uv, to.uv);
    for _ in 0..(writing.target >> 8 & 0x0f) {
        if out.saturating_add(1) < words.len() {
            let u = source.get(at).copied().absent(Absent::PastEnd, 0);
            let v = source.get(at.saturating_add(1)).copied().absent(Absent::PastEnd, 0);
            if let Some(word) = words.get_mut(out) {
                *word = u;
            }
            if let Some(word) = words.get_mut(out.saturating_add(1)) {
                *word = v;
            }
        }
        at = at.saturating_add(2);
        out = out.saturating_add(2);
    }
    true
}

/// 頂点の並びの中の `index` 番目の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 先頭の番地。
    pub base: u32,
    /// 一つの頂点から次までのバイト数。
    pub stride: u32,
}

impl Row {
    /// `index` 番目の番地。32 ビットの番地の外なら `None`。
    ///
    /// # 契約
    /// - 後: 先頭から刻みの `index` 倍の番地 @test(sake_ddraw_core::buffers::tests::a_row_never_wraps)
    ///
    /// 篩型で絞らない: どの値でも (あふれは `None`)
    #[must_use]
    pub fn at(self, index: u32) -> Option<u32> {
        index.checked_mul(self.stride).and_then(|offset| self.base.checked_add(offset))
    }
}

/// 同じ大きさの要素の並びの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 要素の数。
    pub count: u32,
    /// 一つのバイト数。
    pub stride: u32,
}

impl Run {
    /// 並びのバイト数。32 ビットの外なら `None`。
    ///
    /// # 契約
    /// - 後: 数と一つの大きさの積 @test(sake_ddraw_core::buffers::tests::a_run_never_wraps)
    ///
    /// 篩型で絞らない: どの値でも (あふれは `None`)
    #[must_use]
    pub const fn bytes(self) -> Option<u32> {
        self.count.checked_mul(self.stride)
    }
}

/// 並びから `from` 番目より後の、`wanted` 個までに読める数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// 並びの要素の数。
    pub total: u32,
    /// 読み始める番号。
    pub from: u32,
    /// 読みたい数。
    pub wanted: u32,
}

impl Window {
    /// 読める数。始まりが並びの外なら 0。
    ///
    /// # 契約
    /// - 後: 読みたい数と、始まりより後に残る数の小さい方 @test(sake_ddraw_core::buffers::tests::a_window_stays_in_the_run)
    ///
    /// 篩型で絞らない: どの値でも (飽和して引くだけ)
    #[must_use]
    pub fn available(self) -> u32 {
        self.total.saturating_sub(self.from).min(self.wanted)
    }
}

/// 索引 `picks` の指す、刻み `stride` バイトの頂点を順に並べる。並びの外を指す索引があれば `None`。
///
/// # 契約
/// - 後: 索引の数と刻みの積の長さで、どの部分も指した頂点のバイト @test(sake_ddraw_core::buffers::tests::gathered_vertices_are_the_picked_ones)
///
/// 篩型で絞らない: 索引はどの値でも (外は `None`)
#[must_use]
pub fn gathered((bytes, picks): (&[u8], &[u16]), stride: usize) -> Option<Vec<u8>> {
    let mut flat = Vec::new();
    for &pick in picks {
        let at = usize::from(pick).checked_mul(stride)?;
        flat.extend_from_slice(bytes.get(at..at.checked_add(stride)?)?);
    }
    Some(flat)
}

/// 刻み `stride` バイトの頂点の DWORD の数。
///
/// # 契約
/// - 後: 4 で割って切り捨てた数 @test(sake_ddraw_core::buffers::tests::a_stride_holds_its_words)
///
/// 篩型で絞らない: どの値でも (割るだけ)
#[must_use]
pub fn words_of(stride: u32) -> usize {
    usize::clamped(stride / 4)
}

#[cfg(test)]
mod tests;
