//! 描画の組み立て: 状態と頂点のバイト列から三角形を組み、面に溜める命令 ([`Stroke`]) にする。
//!
//! 画素の規則は状態の組ごとに Windows 実機 (guest/d3d9draw.golden、guest/d3d9coord.golden、guest/d3d9state.golden、guest/d3d9frame.golden) で
//! 測ったものだけを持ち、他の組は [`Refusal`] で拒む。

use std::rc::Rc;

use super::bits::{A8R8G8B8, X8R8G8B8};
use super::state::{Key, STREAMS, State, Z_ENABLE};
use super::surface::{Shape, Viewport};
use sake_raster::drawing::{Corner, Dot, DrawWords, Filter, Mesh, Pipeline, Shade, Sheet, Stroke, Trace};
use sake_raster::fixed3d::{Camera, View};
use sake_raster::geom::{Rect, Size};
use sake_raster::single::trunc_i32;
use smallvec::SmallVec;

/// 描かない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 無い図形の種類か、インデックスで選ぶ点。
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

/// 状態と頂点を確かめて組んだ図形。テクスチャの画素を渡せば、溜める命令になる ([`Plan::strokes`])。
#[derive(Clone, Debug)]
pub struct Plan {
    /// 描き方。
    pipeline: Pipeline,
    /// 頂点。
    corners: SmallVec<[Corner; 6]>,
    /// 描く順の図形の、頂点の番号。
    shapes: Shapes,
    /// 描いてよい画素の範囲。
    clip: Rect<u32>,
    /// 描く先の大きさ。
    size: Size<u16>,
    /// 点の大きさ (点を描くとき)。
    point: Option<Dot>,
}

/// 溜める命令と、覆う画素の数。
#[derive(Clone, Debug, Default)]
pub struct Drawn {
    /// 描く順の命令。
    pub strokes: SmallVec<[Stroke; 2]>,
    /// 三角形ごとの、覆う画素の数の和。線は数えない (数えている間の線は拒む)。
    pub covered: u64,
}

impl Plan {
    /// `scene` の装置で、頂点の並び `vertices` (頂点一つは `stride` バイト) の `kind` を描く組み立て。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない状態・描く先・頂点か、描く先を覆わない深度の面か、数えている間のアルファの試験なら、その [`Refusal`]
    /// - 後: 頂点の足りる限りの図形で、描く範囲は視野の中 @test(sake::guests d3d9draw::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
    pub fn new(scene: Scene<'_>, kind: Figure, vertices: &[u8], stride: usize) -> Result<Self, Refusal> {
        let Scene { state, target, depth, counted } = scene;
        let pipeline = pipeline_of(state, depth != Covering::Absent).ok_or(Refusal::State)?;
        let viewport = Viewport::of(state).ok_or(Refusal::Broken)?;
        let form = state.layout().ok_or(Refusal::Broken)?.form();
        let vertex = Vertex::from_fvf(form).filter(|vertex| stride >= vertex.bytes()).ok_or(Refusal::Vertex)?;
        let camera = if vertex.moved { Some(camera(state, target).ok_or(Refusal::State)?) } else { None };
        let mut corners = SmallVec::<[Corner; 6]>::new();
        let mut depths = SmallVec::<[f32; 6]>::new();
        for bytes in vertices.chunks_exact(stride) {
            let (corner, rhw) = corner(bytes, vertex, camera.as_ref()).ok_or(Refusal::Vertex)?;
            corners.push(corner);
            depths.push(rhw);
        }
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
        let clip = viewport.drawn(target);
        // 点と線は、描く先の全体の視野で、アルファの無い描く先に、テクスチャも二つ目の色も無い頂点で描いた画素だけを測った。
        if matches!(kind, Figure::Lines(_) | Figure::Points) {
            if state.bound(Key::Texture(0)).is_some() {
                return Err(Refusal::Texture);
            }
            // 線と点は、同次座標の逆数が 1 の頂点だけを測った。
            if vertex != Vertex::PLAIN || depths.iter().any(|rhw| *rhw != 1.0) {
                return Err(Refusal::Vertex);
            }
            let whole = clip == Rect { left: 0, top: 0, right: target.width, bottom: target.height };
            if target.format != X8R8G8B8 || !whole || counted || state.word(Key::Render(ANTIALIASEDLINEENABLE)) != Some(0) {
                return Err(Refusal::State);
            }
        }
        // 点の大きさの縮小と、点に貼る絵は測っていない。
        let point = if kind == Figure::Points {
            let real = |index: u32| state.word(Key::Render(index)).map(f32::from_bits).ok_or(Refusal::Broken);
            if [POINTSPRITEENABLE, POINTSCALEENABLE].iter().any(|index| state.word(Key::Render(*index)) != Some(0)) {
                return Err(Refusal::State);
            }
            Some(Dot::new(real(POINTSIZE)?, [real(POINTSIZE_MIN)?, real(POINTSIZE_MAX)?]).ok_or(Refusal::State)?)
        } else {
            None
        };
        let shapes = Shapes::new(kind, count, |at| (at < count).then_some(at));
        let shapes = shapes.flat(&corners, &depths, state.bound(Key::Texture(0)).is_some())?;
        Ok(Plan { point, pipeline, corners, shapes, clip, size: Size { width: u16::try_from(target.width).map_err(|_| Refusal::State)?, height: u16::try_from(target.height).map_err(|_| Refusal::State)? } })
    }

    /// 同じ頂点を分け持つ描画: 並びの順の `index` 番が頂点の `order[index]` 番の `kind`。
    ///
    /// 端で切った三角形が替える頂点の位置は、同じ番号の頂点を使う後の三角形にも効く (guest/d3d9turn.golden)。
    ///
    /// # 契約
    /// - 拒む: 点は測っていないので [`Refusal::Primitive`]
    /// - 後: 並びの足りる限りの図形で、頂点は番号で分け持つ @test(sake::guests d3d9turn::the_default_host_matches_windows) @test(sake::guests d3d9line::the_default_host_matches_windows)
    pub fn indexed(mut self, kind: Figure, order: &[usize]) -> Result<Self, Refusal> {
        if kind == Figure::Points {
            return Err(Refusal::Primitive);
        }
        self.shapes = Shapes::new(kind, order.len(), |at| order.get(at).copied());
        Ok(self)
    }

    /// 据えたテクスチャ `texture` (形と画素。無ければ頂点の色) で描く命令。
    ///
    /// # 契約
    /// - 拒む: 画素を測っていない大きさのテクスチャか、頂点の色の組なら、その [`Refusal`]
    /// - 後: 画素を覆いうる図形の命令と、覆う画素の数 @test(sake::guests d3d9query::the_default_host_matches_windows) @test(the_count_is_the_number_of_painted_pixels)
    pub fn strokes(self, texture: Option<(Shape, Rc<Vec<u8>>)>) -> Result<Drawn, Refusal> {
        let Plan { pipeline, corners, shapes, clip, size, point } = self;
        let sheet = match texture {
            Some((shape, texels)) => Some(sampled(shape, texels, pipeline).ok_or(Refusal::Texture)?),
            None => None,
        };
        let triangles = match shapes {
            Shapes::Points(points) => return dotted(pipeline, point, &corners, &points, size),
            Shapes::Lines(lines) => return traced(pipeline, &corners, &lines, size),
            Shapes::Triangles(triangles) => triangles,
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

/// 頂点 `corners` の番号の組 `lines` の線の命令。
fn traced(pipeline: Pipeline, corners: &[Corner], lines: &[[usize; 2]], size: Size<u16>) -> Result<Drawn, Refusal> {
    let mut drawn = Drawn::default();
    for [a, b] in lines {
        let (Some(a), Some(b)) = (corners.get(*a), corners.get(*b)) else { return Err(Refusal::Vertex) };
        if !pipeline.traces(&[*a, *b]) {
            return Err(Refusal::State);
        }
        if let Some(trace) = Trace::new(a, b, size) {
            drawn.strokes.push(Stroke::Line { trace });
        }
    }
    Ok(drawn)
}

/// 頂点 `corners` の番号 `points` の点の命令。
fn dotted(pipeline: Pipeline, point: Option<Dot>, corners: &[Corner], points: &[[usize; 1]], size: Size<u16>) -> Result<Drawn, Refusal> {
    let dot = point.ok_or(Refusal::Broken)?;
    let mut drawn = Drawn::default();
    for [at] in points {
        let corner = corners.get(*at).ok_or(Refusal::Vertex)?;
        if !pipeline.traces(&[*corner; 2]) {
            return Err(Refusal::State);
        }
        if let Some(part) = dot.covers(corner.place, size) {
            let [blue, green, red, _] = corner.color;
            drawn.strokes.push(Stroke::Fill { part, color: u32::from_le_bytes([blue, green, red, 0]) });
        }
    }
    Ok(drawn)
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;

/// D3DRS_ANTIALIASEDLINEENABLE。
const ANTIALIASEDLINEENABLE: u32 = 176;
/// D3DRS_POINTSIZE。
const POINTSIZE: u32 = 154;
/// D3DRS_POINTSIZE_MIN。
const POINTSIZE_MIN: u32 = 155;
/// D3DRS_POINTSPRITEENABLE。
const POINTSPRITEENABLE: u32 = 156;
/// D3DRS_POINTSCALEENABLE。
const POINTSCALEENABLE: u32 = 157;
/// D3DRS_POINTSIZE_MAX。
const POINTSIZE_MAX: u32 = 166;

pub mod calls;
mod figure;
mod vertices;

pub use figure::{Figure, Lines, Primitive};
use figure::Shapes;

use vertices::*;
