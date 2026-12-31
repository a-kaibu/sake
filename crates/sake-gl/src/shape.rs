//! 形 (点・線・多角形) を描く: 頂点を受け取り、画素にして [`crate::frame::pen::Pen`] に渡す。
//!
//! 規則は kikizake の spec と cases (GL.RASTER.*・GL.POLYGON.*・GL.POINT.*) と Windows 実機の測定。

pub mod camera;
pub mod corner;
pub mod dot;
mod generic;
pub mod fill;
pub mod grid;
pub mod line;
pub mod loom;
pub mod painter;
pub mod polygon;
mod programmed;
pub mod seam;
pub mod smooth;
pub mod stroke;
pub mod thread;
pub(crate) mod two_side;

#[cfg(test)]
mod tests;

use crate::shape::two_side::Setting;
use crate::framebuffer::Way;
use sake_save::Save;
use crate::texture::cloth::Cloth;
use std::borrow::Cow;
use crate::shape::corner::Corner;
use crate::context::Context;
pub use self::generic::Held;
use crate::enable::Cap;
use crate::error::GlError;
use crate::frame::{Frame, indexed};
use crate::light::Scales;
use crate::names::{Compare, Primitive};
use crate::shape::camera::{Camera, Vertex};
use crate::shape::painter::Painter;
use crate::state::Groups;
use crate::shared::Shared;

/// glBegin から後の頂点。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Batch {
    /// 頂点を動かすもの。
    pub camera: Camera,
    /// 頂点。
    pub vertices: Vec<Vertex>,
    /// プログラムを使う形の、頂点の指す属性の値と法線 ([`Vertex::generic`])。
    pub generics: Vec<Held>,
}

impl Batch {
    /// 頂点の無いもの。
    pub const START: Batch = Batch { camera: Camera::START, vertices: Vec::new(), generics: Vec::new() };
}

impl Context {
    /// glEnd: 描く形を取り出す。
    ///
    /// # 契約
    /// - 拒む: glBegin の後でなければ [`GlError::InvalidOperation`]
    /// - 後: つなぎ方と、渡された頂点 @test(shapes_are_taken_at_the_end)
    /// - 失敗: 何も変えない @test(shapes_are_taken_at_the_end)
    pub fn end(&mut self) -> Result<(Primitive, Vec<Vertex>), GlError> {
        let primitive = self.drawing.take().ok_or(GlError::InvalidOperation)?;
        Ok((primitive, core::mem::take(&mut self.batch.vertices)))
    }

    /// 単位 1 のテクスチャだけを貼るなら、単位 1 の座標を単位 0 の座標の欄に移した頂点。
    ///
    /// # 契約
    /// - 後: 他の組み合わせでは同じ頂点 @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    fn moved<'v>(cloths: &[Option<Cloth<'_>>; 2], vertices: &'v [Vertex]) -> Cow<'v, [Vertex]> {
        if matches!(cloths.each_ref().map(Option::is_some), [false, true]) {
            Cow::Owned(vertices.iter().map(|vertex| Vertex { corner: Corner { coords: vertex.corner.second, ..vertex.corner }, ..*vertex }).collect())
        } else {
            Cow::Borrowed(vertices)
        }
    }

    /// 単位ごとの貼るものを、先に貼るものと重ねるものの順にする。
    ///
    /// # 契約
    /// - 後: 貼るものが一つなら先の欄 @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn layered(cloths: [Option<Cloth<'_>>; 2]) -> [Option<Cloth<'_>>; 2] {
        let [first, second] = cloths;
        if first.is_none() { [second, first] } else { [first, second] }
    }

    /// 形 `primitive` を、頂点 `vertices` で面 `frame` に描く。
    ///
    /// # 契約
    /// - 後: 仕様の並びでつないだ点・線・多角形が描かれ、今の色は [`Context::settle_color`] の値になる @test(shapes_join_their_vertices)
    #[flux_rs::spec(fn(&mut Self, &Shared, &mut Frame, Primitive, &[Vertex]))]
    pub fn draw(&mut self, shared: &Shared, frame: &mut Frame, primitive: Primitive, vertices: &[Vertex]) {
        let groups = self.groups;
        self.painted(shared, frame, &groups, primitive, vertices);
    }

    /// 形を状態 `groups` で描いて、今の色を落ち着かせる。命令を持たないプログラムを使うときは何も描かない。
    fn painted(&mut self, shared: &Shared, frame: &mut Frame, groups: &Groups, primitive: Primitive, vertices: &[Vertex]) {
        if self.program == 0 {
            let cloths = Context::woven(self.format, &self.groups, &self.textures, shared, self.framebuffers.current(Way::Draw).is_some());
            let vertices = Context::moved(&cloths, vertices);
            let offscreen = self.framebuffers.current(Way::Draw).is_some();
            Painter::new(frame, self.format, groups, Context::layered(cloths), &mut self.slopes).onto(offscreen).draw(primitive, &vertices);
        } else if let Some((built, values)) = shared.shaders.built(self.program) {
            self.run_program((built, values), shared, frame, groups, primitive, vertices);
        }
        self.latch.drawn(Setting::of(groups));
        self.settle_color();
    }

    /// 向かい合う角が `from` と `to` の矩形を面 `frame` に描く (glRect)。
    ///
    /// # 契約
    /// - 後: 四つの角の四角形。奥行きの比べ方が GL_NEVER なら、窓の中の矩形を描いた後の、窓からはみ出す矩形だけが、奥行きを書くときに、奥行きを変えずに描かれる @test(rectangles_have_a_way_through_never)
    #[flux_rs::spec(fn(&mut Self, &mut Shared, &mut Frame, [f32; 2], [f32; 2]))]
    pub fn rectangle(&mut self, shared: &mut Shared, frame: &mut Frame, [left, bottom]: [f32; 2], [right, top]: [f32; 2]) {
        self.settle(shared);
        let camera = self.camera();
        self.batch.generics = vec![self.held()];
        let corners = [[left, bottom], [right, bottom], [right, top], [left, top]].map(|[x, y]| self.vertex(&camera, [x, y, 0.0, 1.0], Primitive::Quads));
        let mut groups = self.groups;
        if groups.enables.has(Cap::DepthTest) && groups.depth.compare == Compare::Never {
            if corners.iter().all(|vertex| vertex.corner.seen()) {
                self.primed = true;
            } else if self.primed && groups.depth.write != 0 {
                groups.depth.compare = Compare::Always;
                groups.depth.write = 0;
            }
        }
        self.painted(shared, frame, &groups, Primitive::Quads, &corners);
    }

    /// ラスタの位置を、高さ `height` の面の、物の座標 `place` にする (glRasterPos)。
    ///
    /// # 契約
    /// - 後: 見える範囲と切り取る面の内側なら、窓の座標と、0 から 1 に止めた頂点の色 (光の無い色は成分の倍率を往復したもの、番号は面の番号のビットにしたもの) と、テクスチャの行列を掛けた座標と、目の座標の奥行きが変わる。外なら使えない位置に
    ///   なるだけで、他は変わらない。今の色はどちらでも [`Context::settle_color`] の値になる @test(raster_positions_go_through_the_matrices) @test(sake::guests gldraw::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [f32; 4], u32))]
    pub fn move_raster(&mut self, place: [f32; 4], height: u32) {
        let camera = self.raster_camera();
        let corner = self.vertex(&camera, place, Primitive::Points).corner;
        self.settle_color();
        let mut raster = self.groups.current.raster;
        if corner.seen() {
            raster = raster.moved(corner.clip, &self.groups.viewport, height);
            // 光の色と番号は、もう直してある。
            raster.given = (!self.groups.enables.has(Cap::Lighting) && !indexed(self.format)).then(|| corner.color.map(|part| part.clamp(0.0, 1.0)));
            raster.color = if self.groups.enables.has(Cap::Lighting) {
                corner.color
            } else if indexed(self.format) {
                corner.color.map(|index| self.format.wrapped_index(index))
            } else {
                Scales::new(self.format).round_trip(corner.color.map(|part| part.clamp(0.0, 1.0)))
            };
            raster.coords = corner.coords;
            raster.second = corner.second;
            raster.eye = corner.eye;
        } else {
            raster.valid = false;
        }
        self.groups.current.raster = raster;
    }
}
