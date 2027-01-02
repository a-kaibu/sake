//! プログラム (GL 2.0 のシェーダー) で形を描く。頂点の段を通した頂点を三角形・線・点に分け、画素の段の値は
//! 角の重みの平面から作る。画素を拾う規則は固定の描き方と同じ。測ったことは guest/gl2draw.golden。

use crate::texture::Cloths;
use crate::state::unit_coords;
use crate::state::UNITS;
use crate::shape::two_side::Setting;
use sake_glsl::Built;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::shading::paint::Linkage;

use crate::context::Context;
use crate::enable::Cap;
use crate::frame::Frame;
use crate::frame::pen::programmed::{Programmed, Rows};
use crate::framebuffer::Way;
use crate::matrix::Matrix;
use crate::names::{PolygonMode, Primitive, Shade};
use crate::shared::Shared;
use crate::shape::camera::Vertex;
use crate::shape::corner::Corner;
use crate::shape::painter::Painter;
use crate::state::Groups;
use super::Held;
use crate::state::FIRST_COORDS;

pub(super) mod parts;
mod pictures;

use self::parts::{Part, parts};

/// 段の間の色の、画素の段の入力のレジスタ。位置の次の一番初めに置く (`sake_glsl::link`)。
const FRONT: usize = 1;

/// 持っている値 `values` の固定の行列の所に、`fixed` ([`sake_glsl::MATRICES`] の順) の列を入れた定数のレジスタ。
fn constants(built: &Built, values: &[[u32; 4]], (fixed, textures): (&[Matrix; 4], [Matrix; UNITS])) -> Vec<[u32; 4]> {
    let mut made = values.to_vec();
    let mut start = 0_usize;
    for uniform in &built.uniforms {
        if let Some((_, matrix)) = sake_glsl::MATRICES.iter().zip(fixed).find(|((name, _), _)| name.as_bytes() == uniform.name.as_slice()) {
            for (held, column) in made.iter_mut().skip(start).zip(matrix.0).take(uniform.registers()) {
                *held = column.map(f32::to_bits);
            }
        }
        if uniform.name.as_slice() == sake_glsl::TEXTURE_MATRIX.0.as_bytes() {
            let every = textures.into_iter().flat_map(|matrix| matrix.0);
            for (held, column) in made.iter_mut().skip(start).zip(every).take(uniform.registers()) {
                *held = column.map(f32::to_bits);
            }
        }
        start = start.saturating_add(uniform.registers());
    }
    made
}

/// 頂点の段の入力。番号 0 の属性は頂点の位置と同じもの。
fn inputs(built: &Built, locations: &[Option<u32>], vertex: &Vertex, generics: &[Held]) -> Vec<[f32; 4]> {
    let generic = generics.get(crate::number::index(vertex.generic));
    let input = |(name, location): (&Vec<u8>, &Option<u32>)| match (name.as_slice(), *location) {
        (b"gl_Vertex", _) | (_, Some(0)) => vertex.corner.clip,
        (b"gl_Color", _) => vertex.corner.color,
        (b"gl_Normal", _) => generic.map(|held| held.normal).map(|[x, y, z]| [x, y, z, 1.0]).absent(Absent::PastEnd, FIRST_COORDS),
        (&[b'g', b'l', b'_', b'M', b'u', b'l', b't', b'i', b'T', b'e', b'x', b'C', b'o', b'o', b'r', b'd', unit], _) => unit_coords(&vertex.corner.coords, usize::from(unit.saturating_sub(b'0'))),
        (_, Some(location)) => generic.and_then(|held| held.attributes.get(crate::number::index(location))).copied().absent(Absent::PastEnd, FIRST_COORDS),
        (_, None) => FIRST_COORDS,
    };
    built.attributes.iter().zip(locations).map(input).collect()
}

/// 固定の描き方の機能のうち、プログラムが代わりをするものを切った状態。
fn unfixed(groups: &Groups) -> Groups {
    let mut made = *groups;
    for cap in [Cap::Lighting, Cap::Fog] {
        made.enables.switch(cap, false);
    }
    made.shade = Shade::Smooth;
    made
}

impl Context {
    /// 形を描けるか。プログラムを使うなら、頂点と画素の両方の段を命令にできたプログラムだけ。
    ///
    /// # 契約
    /// - 拒む: 逆の無いモデルビューの行列で `gl_NormalMatrix` を読むプログラムは偽 (実機の値を測っていない) @test(singular_normal_matrices_are_not_drawn)
    /// - 後: プログラムを使わないか、命令を持つプログラムなら真 @test(programs_without_both_stages_do_not_draw)
    #[must_use]
    pub fn draws_shapes(&self, shared: &crate::shared::Shared, primitive: Option<Primitive>) -> bool {
        // 画面の差は面の形だけで測った。点と線は断る。
        let filled = || self.groups.polygon.modes == [PolygonMode::Fill; 2] && !matches!(primitive, Some(Primitive::Points | Primitive::Lines | Primitive::LineStrip | Primitive::LineLoop));
        self.program == 0 || shared.shaders.built(self.program).is_some_and(|(built, values)| (built.turned.is_none() || filled()) && self.sides_ready(built) && self.normal_ready(built) && self.pictures(shared, built, values).is_some())
    }

    /// 表と裏の色を別に書くプログラムは、どちらの面の色を使うかが分かるときだけ描ける。裏の色を使う塗らない多角形は測っていない。
    fn sides_ready(&self, built: &Built) -> bool {
        let filled = self.groups.polygon.modes == [PolygonMode::Fill; 2];
        built.backed.is_none() || self.latch.settled(Setting::of(&self.groups)).is_some_and(|two| !two || filled)
    }

    /// 法線の行列を読むなら、それが作れるか。
    fn normal_ready(&self, built: &Built) -> bool {
        let [(normal, _), ..] = sake_glsl::MATRICES;
        let read = built.uniforms.iter().any(|uniform| uniform.name.as_slice() == normal.as_bytes());
        !read || self.matrices.modelview.normal_matrix().is_some()
    }

    /// 頂点を段に渡す前の形で持つ (glVertex)。位置は物の座標、色は今の色。
    ///
    /// # 契約
    /// - 後: 固定の変換も光も掛けない @test(programs_without_both_stages_do_not_draw)
    pub(crate) const fn unshaded(&self, place: [f32; 4], drawing: Primitive) -> Vertex {
        let current = &self.groups.current;
        let edge = current.edge != 0 || !matches!(drawing, Primitive::Triangles | Primitive::Quads | Primitive::Polygon);
        let corner = Corner { clip: place, color: current.color, eye: 0.0, fog: 1.0, coords: current.coords, inner: [0.0; crate::shape::corner::PLANES], edge };
        Vertex { corner, back: None, generic: 0 }
    }

    /// 命令 `built` で形 `primitive` を面 `frame` に描く。
    ///
    /// # 契約
    /// - 後: 頂点の段の位置の形を、画素の段の色で描く。奥行き・混ぜなどの画素の検査は状態 `groups` のもの @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn run_program(&mut self, (built, values): (&Built, &[[u32; 4]]), shared: &Shared, frame: &mut Frame, groups: &Groups, primitive: Primitive, vertices: &[Vertex]) {
        let (projection, modelview) = (self.matrices.projection.top(), self.matrices.modelview.top());
        // 逆の無い行列で法線の行列を読むプログラムは、描く前に断る ([`Context::draws_shapes`])。
        let normals = self.matrices.modelview.normal_matrix().absent(Absent::DividedByZero, Matrix::IDENTITY);
        let textures = core::array::from_fn(|unit| self.matrix_of(unit));
        let constants = vec![constants(built, values, (&[normals, projection.times(&modelview), projection, modelview], textures))];
        let Some(pictures) = self.pictures(shared, built, values) else { return };
        let linkage = Linkage { vertex: &built.vertex, pixel: &built.pixel, constants: &constants, pictures: &pictures };
        let locations = shared.shaders.locations(self.program);
        let shaded = linkage.vertices(&vertices.iter().map(|vertex| inputs(built, locations, vertex, &self.batch.generics)).collect::<Vec<_>>());
        let mut moved = Vec::with_capacity(shaded.len());
        let mut varyings = Vec::with_capacity(shaded.len());
        for (vertex, made) in vertices.iter().zip(shaded) {
            moved.push(Vertex { corner: Corner { clip: made.position, ..vertex.corner }, back: None, generic: vertex.generic });
            varyings.push(made.varyings);
        }
        // `glShadeModel(GL_FLAT)` が平らにするのは固定の名前の色だけ。画素の段の入力のレジスタ 1 が、その色。
        let filled = |register: Option<usize>| register.map(|register| linkage.read_from(register)).absent(Absent::Unset, Vec::new());
        // 裏の面の色を選ぶ値の位置。両面の色が入っているときだけ、裏の面の画素に 1 を入れる。
        let two = self.latch.settled(Setting::of(&self.groups)) == Some(true);
        let picks: Vec<usize> = filled(built.backed.filter(|_| two).map(|backed| backed.flag)).into_iter().map(|(at, _)| at).collect();
        let back = filled(built.backed.map(|backed| backed.color));
        let level = if built.fronted && groups.shade == Shade::Flat { linkage.read_from(FRONT).iter().chain(&back).map(|&(at, _)| at).collect() } else { Vec::new() };
        let groups = unfixed(groups);
        let offscreen = self.framebuffers.current(Way::Draw).is_some();
        let mut painter = Painter::new(frame, self.format, &groups, Cloths::new(), &mut self.slopes).onto(offscreen);
        let (located, sided, turned) = (filled(built.located), filled(built.sided), filled(built.turned));
        let rows = if offscreen { Rows::Ascending } else { Rows::Flipped { height: painter.pen.height() } };
        painter.pen.program(Programmed::new(built, constants, pictures, varyings).flattened(level).backed(picks).windowed(located, sided).sloped(turned, rows));
        painter.draw_parts(primitive, &moved);
        painter.pen.flush();
    }
}

impl Painter<'_> {
    /// 形 `primitive` を三角形・線・点に分けて、角の重みを色の欄に入れて描く。
    fn draw_parts(&mut self, primitive: Primitive, vertices: &[Vertex]) {
        if self.pen.bounds().is_empty() {
            return;
        }
        let at = |index: usize| vertices.get(index).map(|vertex| vertex.corner);
        // 角 `slot` の重み。最後の角の重みは残りなので、0 にする。アルファは図形の掛かる割合を掛ける 1。
        let weighted = |corner: Corner, slot: usize, count: usize| {
            let one = |wanted: usize| if slot == wanted && slot.saturating_add(1) < count { 1.0 } else { 0.0 };
            Corner { color: [one(0), one(1), 0.0, 1.0], ..corner }
        };
        for part in parts(primitive, vertices.len()) {
            self.pen.provoke(part.provoking(primitive));
            match part {
                Part::Point(index) => {
                    let Some(corner) = at(index).filter(Corner::seen) else { continue };
                    self.pen.hold(&[index]);
                    // 大きさ 1 までの点は表。大きい点は、互換パックが四角形に直して描き、裏になる (guest/gl2coord)。
                    self.pen.turned(self.groups.point_size <= 1.0);
                    self.point(&weighted(corner, 0, 1), 0.0);
                }
                Part::Line { ends: [from, to], fresh } => {
                    let (Some(first), Some(second)) = (at(from), at(to)) else { continue };
                    if fresh {
                        self.counted = 0;
                    }
                    self.pen.hold(&[from, to]);
                    // 線は表。
                    self.pen.turned(true);
                    self.segment([weighted(first, 0, 2), weighted(second, 1, 2)], fresh, 0.0);
                }
                Part::Triangle { corners, boundary } => {
                    let [a, b, c] = corners.map(at);
                    let (Some(a), Some(b), Some(c)) = (a, b, c) else { continue };
                    let [first, second, third] = boundary;
                    let held = |corner: Corner, slot: usize, outer: bool| Vertex { corner: Corner { edge: outer && corner.edge, ..weighted(corner, slot, 3) }, back: None, generic: 0 };
                    self.pen.hold(&corners);
                    self.polygon(&[held(a, 0, first), held(b, 1, second), held(c, 2, third)], 0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_geom::Size;

    use crate::context::Context;
    use crate::format::Number;
    use crate::names::Primitive;
    use crate::shared::Shared;

    #[test]
    fn singular_normal_matrices_are_not_drawn() {
        let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        let vertex = sake_glsl::read(sake_glsl::Stage::Vertex, b"void main() { gl_Position = vec4(gl_NormalMatrix * gl_Normal, 1.0); }").unwrap();
        let fragment = sake_glsl::read(sake_glsl::Stage::Fragment, b"void main() { gl_FragColor = vec4(1.0); }").unwrap();
        let built = sake_glsl::link(&vertex, &fragment).unwrap().build().unwrap();
        assert!(context.normal_ready(&built));
        context.matrices.modelview.load(crate::matrix::Matrix([[0.0; 4]; 4]));
        context.matrices.modelview.forget();
        context.matrices.modelview.analyse();
        assert!(!context.normal_ready(&built));
    }

    proptest! {
        #[test]
        fn programs_without_both_stages_do_not_draw(program in 0u32..8, place in [-4i8..4, -4i8..4]) {
            let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
            context.program = program;
            prop_assert_eq!(context.draws_shapes(&Shared::default(), None), program == 0);
            let [x, y] = place.map(f32::from);
            let vertex = context.unshaded([x, y, 0.0, 1.0], Primitive::Triangles);
            prop_assert_eq!((vertex.corner.clip, vertex.corner.color, vertex.back), ([x, y, 0.0, 1.0], context.color(), None));
        }
    }
}
