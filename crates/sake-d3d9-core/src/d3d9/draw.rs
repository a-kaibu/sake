//! 描画の組み立て: 状態と頂点のバイト列から三角形を組み、面に溜める命令 ([`Stroke`]) にする。
//!
//! 画素の規則は状態の組ごとに Windows 実機 (guest/d3d9draw.golden、guest/d3d9coord.golden、guest/d3d9state.golden、guest/d3d9frame.golden) で
//! 測ったものだけを持ち、他の組は [`Refusal`] で拒む。

use std::rc::Rc;

use super::bits::{A8R8G8B8, X8R8G8B8};
use super::state::{Key, STREAMS, State, Z_ENABLE};
use super::surface::{Shape, Viewport};
use sake_raster::drawing::{Corner, DrawWords, Filter, Mesh, Pipeline, Shade, Sheet, Stroke};
use sake_raster::geom::Rect;
use sake_raster::single::trunc_i32;
use smallvec::SmallVec;

/// 描かない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 点か線か、無い図形の種類。
    Primitive,
    /// 画素を測っていない状態の組。
    State,
    /// 画素を測っていない形か値の頂点。
    Vertex,
    /// 画素を測っていないテクスチャ。
    Texture,
    /// 描く先を覆わない深度の面。
    Depth,
    /// 覆う画素を数えている間のアルファの試験。
    CountedAlphaTest,
    /// 状態の表の語が、頂点の並びか視野の形でない。
    Broken,
}

/// 装置の深度の面が、描く先を覆うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Covering {
    /// 深度の面が無い。
    Absent,
    /// 描く先の全体を覆う。
    Whole,
    /// 描く先より小さいか、標本を重ねる。
    Short,
}

/// 描くときの装置。
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a> {
    /// 描画の状態。
    pub state: &'a State,
    /// 描く先の形。
    pub target: Shape,
    /// 深度の面。
    pub depth: Covering,
    /// 覆う画素を数えているか (開いている隠れた面のクエリが在るか)。
    pub counted: bool,
}

/// 三角形を組む図形の並び (D3DPRIMITIVETYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primitive {
    /// D3DPT_TRIANGLELIST。
    List,
    /// D3DPT_TRIANGLESTRIP。
    Strip,
    /// D3DPT_TRIANGLEFAN。
    Fan,
}

impl Primitive {
    /// D3DPRIMITIVETYPE の語 `kind` の並び。
    ///
    /// # 契約
    /// - 拒む: 点と線 (1 から 3) と 7 より大きい語なら [`Refusal::Primitive`]
    /// - 後: 三角形の並び。使われない 0 と 7 は何も描かない `None` @test(sake::guests d3d9copy::the_default_host_matches_windows)
    pub const fn from_word(kind: u32) -> Result<Option<Self>, Refusal> {
        match kind {
            0 | 7 => Ok(None),
            4 => Ok(Some(Primitive::List)),
            5 => Ok(Some(Primitive::Strip)),
            6 => Ok(Some(Primitive::Fan)),
            _ => Err(Refusal::Primitive),
        }
    }

    /// `count` 個の図形の頂点の数。
    ///
    /// # 契約
    /// - 拒む: 数が 32 ビットに収まらなければ `None`
    /// - 後: 並びなら三つずつ、帯と扇なら二つと一つずつ @kani(d3d9_vertex_counts)
    #[must_use]
    pub const fn vertices(self, count: u32) -> Option<u32> {
        match self {
            Primitive::List => count.checked_mul(3),
            Primitive::Strip | Primitive::Fan => count.checked_add(2),
        }
    }

    /// `index` 番の三角形の、頂点の番号。
    ///
    /// # 契約
    /// - 後: 並びは続く三つずつ。帯は一つずつずらした三つで、奇数番は向きが揃うよう初めの二頂点を入れ替える。扇はどれも最初の頂点から始める @kani(d3d9_primitive_corners) @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
    #[must_use]
    pub const fn numbers(self, index: usize) -> [usize; 3] {
        let (next, last) = (index.saturating_add(1), index.saturating_add(2));
        match self {
            Primitive::List => {
                let first = index.saturating_mul(3);
                [first, first.saturating_add(1), first.saturating_add(2)]
            }
            Primitive::Strip if index.is_multiple_of(2) => [index, next, last],
            Primitive::Strip => [next, index, last],
            Primitive::Fan => [0, next, last],
        }
    }
}

/// 頂点の番号の並び `order` を `kind` の並びで三角形に分けた、頂点の番号。
///
/// # 契約
/// - 後: 並びの足りる限りの、描く順の三角形 @test(sake::guests d3d9pal::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9copy::the_default_host_matches_windows)
fn triangles(kind: Primitive, count: usize, number: impl Fn(usize) -> Option<usize>) -> Triangles {
    let mut made = Triangles::new();
    for index in 0..count {
        let [a, b, c] = kind.numbers(index);
        let (Some(a), Some(b), Some(c)) = (number(a), number(b), number(c)) else { break };
        made.push([a, b, c]);
    }
    made
}

/// 描く順の三角形の頂点の番号。小さな描画では確保しない。
type Triangles = SmallVec<[[usize; 3]; 4]>;

/// 状態と頂点を確かめて組んだ三角形。テクスチャの画素を渡せば、溜める命令になる ([`Plan::strokes`])。
#[derive(Clone, Debug)]
pub struct Plan {
    /// 描き方。
    pipeline: Pipeline,
    /// 頂点。
    corners: SmallVec<[Corner; 6]>,
    /// 描く順の三角形の、頂点の番号。
    triangles: Triangles,
    /// 描いてよい画素の範囲。
    clip: Rect<u32>,
}

/// 溜める命令と、覆う画素の数。
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    /// 描く順の命令。
    pub strokes: SmallVec<[Stroke; 2]>,
    /// 三角形ごとの、覆う画素の数の和。
    pub covered: u64,
}

impl Plan {
    /// `scene` の装置で、頂点の並び `vertices` (頂点一つは `stride` バイト) の `kind` を描く組み立て。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない状態・描く先・頂点か、描く先を覆わない深度の面か、数えている間のアルファの試験なら、その [`Refusal`]
    /// - 後: 頂点の足りる限りの三角形で、描く範囲は視野の中 @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
    pub fn new(scene: Scene<'_>, kind: Primitive, vertices: &[u8], stride: usize) -> Result<Self, Refusal> {
        let Scene { state, target, depth, counted } = scene;
        let pipeline = pipeline_of(state, depth != Covering::Absent).ok_or(Refusal::State)?;
        let viewport = Viewport::of(state).ok_or(Refusal::Broken)?;
        let form = state.layout().ok_or(Refusal::Broken)?.form();
        let vertex = Vertex::from_fvf(form).filter(|vertex| stride >= vertex.bytes()).ok_or(Refusal::Vertex)?;
        let corners: SmallVec<[Corner; 6]> = vertices.chunks_exact(stride).map(|bytes| corner(bytes, vertex)).collect::<Option<_>>().ok_or(Refusal::Vertex)?;
        if depth == Covering::Short {
            return Err(Refusal::Depth);
        }
        // アルファの無い描く先のアルファの試験は測っていない。
        if !matches!((target.format, pipeline.floor), (X8R8G8B8, None) | (A8R8G8B8, _)) {
            return Err(Refusal::State);
        }
        // 左上から始まらない視野は、テクスチャの座標の端数を変える。その値は測っていない。
        if state.bound(Key::Texture(0)).is_some() && !viewport.cornered(target) {
            return Err(Refusal::State);
        }
        if pipeline.floor.is_some() && counted {
            return Err(Refusal::CountedAlphaTest);
        }
        let count = corners.len();
        let triangles = triangles(kind, count, |at| (at < count).then_some(at));
        Ok(Plan { pipeline, corners, triangles, clip: viewport.drawn(target) })
    }

    /// 同じ頂点を分け持つ描画: 並びの順の `index` 番が頂点の `order[index]` 番の `kind`。
    ///
    /// 端で切った三角形が替える頂点の位置は、同じ番号の頂点を使う後の三角形にも効く (guest/d3d9turn.golden)。
    ///
    /// # 契約
    /// - 後: 並びの足りる限りの三角形で、頂点は番号で分け持つ @test(sake::guests d3d9turn::the_default_host_matches_windows)
    #[must_use]
    pub fn indexed(mut self, kind: Primitive, order: &[usize]) -> Self {
        self.triangles = triangles(kind, order.len(), |at| order.get(at).copied());
        self
    }

    /// 据えたテクスチャ `texture` (形と画素。無ければ頂点の色) で描く命令。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない大きさのテクスチャか、頂点の色の組なら、その [`Refusal`]
    /// - 後: 画素を覆いうる三角形の命令と、覆う画素の数 @test(sake::guests d3d9query::the_default_host_matches_windows) @test(the_count_is_the_number_of_painted_pixels)
    pub fn strokes(self, texture: Option<(Shape, Rc<Vec<u8>>)>) -> Result<Drawn, Refusal> {
        let Plan { pipeline, corners, triangles, clip } = self;
        let sheet = match texture {
            Some((shape, texels)) => Some(sampled(shape, texels, pipeline).ok_or(Refusal::Texture)?),
            None => None,
        };
        let shade = |[a, b, c]: &[usize; 3]| pipeline.shade(&[*corners.get(*a)?, *corners.get(*b)?, *corners.get(*c)?], sheet.as_ref());
        let shades: SmallVec<[Shade; 4]> = triangles.iter().map(shade).collect::<Option<_>>().ok_or(Refusal::Vertex)?;
        let mut drawn = Drawn::default();
        let Some(mut mesh) = Mesh::new(&corners, clip) else { return Ok(drawn) };
        for (numbers, shade) in triangles.into_iter().zip(shades) {
            if let Some(triangle) = mesh.triangle(numbers, pipeline.back) {
                drawn.covered = drawn.covered.wrapping_add(triangle.pixels(clip));
                drawn.strokes.push(Stroke::Triangle { triangle, shade, blend: pipeline.blend, floor: pipeline.floor, clip });
            }
        }
        Ok(drawn)
    }
}

#[cfg(test)]
mod tests;

pub mod calls;
mod vertices;

use vertices::*;
