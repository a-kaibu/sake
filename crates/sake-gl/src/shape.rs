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
pub(crate) mod pieces;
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

    /// 形 `primitive` を、頂点 `vertices` で面 `frame` に描く。
    ///
    /// # 契約
    /// - 後: 仕様の並びでつないだ点・線・多角形が描かれ、今の色は [`Context::restore_color`] を待つ @test(shapes_join_their_vertices)
    #[flux_rs::spec(fn(&mut Self, &Shared, &mut Frame, Primitive, &[Vertex]))]
    pub fn draw(&mut self, shared: &Shared, frame: &mut Frame, primitive: Primitive, vertices: &[Vertex]) {
        let groups = self.groups;
        self.painted(shared, frame, &groups, primitive, vertices);
    }

    /// 形を状態 `groups` で描いて、今の色を落ち着かせる。命令を持たないプログラムを使うときは何も描かない。
    fn painted(&mut self, shared: &Shared, frame: &mut Frame, groups: &Groups, primitive: Primitive, vertices: &[Vertex]) {
        if self.program == 0 {
            let cloths = Context::woven(self.format, &self.groups, &self.textures, shared, self.framebuffers.current(Way::Draw).is_some());
            let offscreen = self.framebuffers.current(Way::Draw).is_some();
            Painter::new(frame, self.format, groups, cloths, &mut self.slopes).onto(offscreen).draw(primitive, vertices);
        } else if let Some((built, values)) = shared.shaders.built(self.program) {
            self.run_program((built, values), shared, frame, groups, primitive, vertices);
        }
        self.latch.drawn(Setting::of(groups));
        self.mark_drawn();
    }

    /// 向かい合う角が `from` と `to` の矩形を面 `frame` に描く (glRect)。
    ///
    /// # 契約
    /// - 後: 四つの角の四角形。奥行きの比べ方が GL_NEVER なら、窓の中の矩形を描いた後の、窓からはみ出す矩形だけが、奥行きを書くときに、奥行きを変えずに描かれる @test(rectangles_have_a_way_through_never)
    #[flux_rs::spec(fn(&mut Self, &mut Shared, &mut Frame, [f32; 2], [f32; 2]))]
    pub fn rectangle(&mut self, shared: &mut Shared, frame: &mut Frame, from: [f32; 2], to: [f32; 2]) {
        let corners = self.rectangle_corners(shared, from, to);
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

    /// 向かい合う角が `from` と `to` の矩形の、四つの頂点。
    ///
    /// # 契約
    /// - 後: 今の状態で動かした四つの角 @test(sake-gl shape::tests::rectangles_cover_their_area)
    pub(crate) fn rectangle_corners(&mut self, shared: &mut Shared, [left, bottom]: [f32; 2], [right, top]: [f32; 2]) -> [Vertex; 4] {
        self.settle(shared);
        let camera = self.camera();
        self.batch.generics = vec![self.held()];
        [[left, bottom], [right, bottom], [right, top], [left, top]].map(|[x, y]| self.vertex(&camera, [x, y, 0.0, 1.0], Primitive::Quads))
    }

    /// 選択の間の glRect。
    ///
    /// # 契約
    /// - 後: 四つの角の四角形の [`Context::pick_shape`] @test(sake::guests glselect::the_default_host_matches_windows)
    pub(crate) fn pick_rectangle(&mut self, shared: &mut Shared, from: [f32; 2], to: [f32; 2]) {
        let corners = self.rectangle_corners(shared, from, to);
        self.pick_shape(Primitive::Quads, &corners);
    }

    /// 選択の間の形。
    ///
    /// # 契約
    /// - 後: 形の当たりを覚え、描いたときと同じに今の色を落ち着かせる @test(sake::guests glselect::the_default_host_matches_windows)
    pub(crate) fn pick_shape(&mut self, primitive: Primitive, vertices: &[Vertex]) {
        if let Some(picking) = self.selection.picking() {
            crate::select::shapes::hits(&self.groups, primitive, vertices, |depth| picking.touch(depth));
        }
        self.latch.drawn(Setting::of(&self.groups));
        self.mark_drawn();
    }

    /// 選択の間の glRasterPos。
    ///
    /// # 契約
    /// - 後: 位置を動かし、使える位置なら奥行きが当たる @test(sake-gl render::picked::tests::picked_jobs_leave_the_surface)
    pub(crate) fn pick_raster(&mut self, place: [f32; 4], height: u32) {
        self.move_raster(place, height);
        let raster = self.groups.current.raster;
        if let Some(picking) = self.selection.picking().filter(|_| raster.valid) {
            let [_, _, depth, _] = raster.shown(height);
            picking.touch(crate::select::recorded(depth));
        }
    }

    /// ラスタの位置を、高さ `height` の面の、物の座標 `place` にする (glRasterPos)。
    ///
    /// # 契約
    /// - 後: 見える範囲と切り取る面の内側なら、窓の座標と、0 から 1 に止めた頂点の色 (光の無い色は成分の倍率を往復したもの、番号は面の番号のビットにしたもの) と、テクスチャの行列を掛けた座標と、目の座標の奥行きが変わる。外なら使えない位置に
    ///   なるだけで、他は変わらない。今の色はどちらでも [`Context::restore_color`] を待つ @test(raster_positions_go_through_the_matrices) @test(sake::guests gldraw::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, [f32; 4], u32))]
    pub fn move_raster(&mut self, place: [f32; 4], height: u32) {
        let camera = self.raster_camera();
        let corner = self.vertex(&camera, place, Primitive::Points).corner;
        // ラスタの位置の呼び出しは、描いてすぐに色を往復させる。
        self.mark_drawn();
        self.restore_color();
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
            raster.eye = corner.eye;
        } else {
            raster.valid = false;
        }
        self.groups.current.raster = raster;
    }
}
