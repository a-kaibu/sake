//! 頂点を、呼ばれたときの状態で目の座標と切り取りの座標にし、光を当てる。

use sake_save::Save;
use crate::context::Context;
use crate::enable::Cap;
use crate::frame::indexed;
use crate::light::{Lighting, Scales};
use crate::matrix::Matrix;
use crate::names::Primitive;
use crate::shape::corner::{Corner, inner};
use crate::shine::{Spot, unit};
use crate::texture::coords::Source;
use crate::stack::Stack;
use crate::state::{FIRST_COORDS, UNITS};
use sake_num::{Absent, OrAbsent};

/// 頂点。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Vertex {
    /// 表の色の角。
    pub corner: Corner,
    /// 裏の色 (両面を照らすときだけ)。
    pub back: Option<[f32; 4]>,
    /// プログラムの汎用の属性の値の番号 ([`crate::shape::Batch::generics`])。
    pub generic: u32,
}

#[cfg(test)]
impl Vertex {
    /// 試験の、画面に平らに置いた灰色の頂点。
    pub(crate) fn flat([x, y]: [f32; 2]) -> Self {
        let corner = Corner { clip: [x, y, 0.0, 1.0], color: [0.5; 4], eye: 0.0, fog: 1.0, coords: [[0.0; 4]; crate::state::UNITS], inner: [0.0; crate::shape::corner::PLANES], edge: true };
        Self { corner, back: None, generic: 0 }
    }
}

/// 頂点を動かす行列。glBegin と glEnd の間は変わらない。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Camera {
    /// 物の座標から目の座標へ。
    modelview: Matrix,
    /// 物の座標から切り取りの座標へ。
    through: Matrix,
    /// 法線を目の座標へ (光を計算するときだけ使う)。
    normals: Matrix,
    /// 単位ごとのテクスチャの座標の行列。
    texture: [Matrix; UNITS],
    /// 法線をそのまま使う (GL_NORMALIZE も掛けない)。
    raw: bool,
}

impl Camera {
    /// 動かさないもの。
    pub const START: Camera = Camera { modelview: Matrix::IDENTITY, through: Matrix::IDENTITY, normals: Matrix::IDENTITY, texture: [Matrix::IDENTITY; UNITS], raw: false };
}

impl Context {
    /// 今の行列で頂点を動かすもの。
    ///
    /// # 契約
    /// - 後: 投影と物の座標の行列の積と、光の計算か球の写像があるときに作る法線の行列 @test(vertices_take_the_current_values)
    #[must_use]
    pub(crate) fn camera(&mut self) -> Camera {
        let needed = self.groups.enables.has(Cap::Lighting) || self.sphere_mapped();
        self.woken |= needed;
        self.camera_with(needed, false)
    }

    /// glRasterPos の動かすもの。光の計算が無ければ法線の行列を作らないので、球の写像は、まだ一度も作っていなければ法線をそのまま使う。
    ///
    /// # 契約
    /// - 後: [`Context::camera`] と同じ行列か、法線をそのまま使うもの @test(sake::guests gltexenv::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn raster_camera(&mut self) -> Camera {
        if self.groups.enables.has(Cap::Lighting) || self.woken {
            self.camera()
        } else {
            self.camera_with(false, true)
        }
    }

    /// 単位 `unit` 番のテクスチャの行列。
    ///
    /// # 契約
    /// - 後: その単位の積み場の一番上 @test(sake-gl context::tests::units_keep_their_own_state)
    pub(crate) fn matrix_of(&self, unit: usize) -> Matrix {
        if usize::try_from(self.groups.units.active) == Ok(unit) { self.matrices.texture.top() } else { self.matrices.parked.get(unit).map(Stack::top).absent(Absent::PastEnd, Matrix::IDENTITY) }
    }

    /// 球の写像で座標を作るか。
    fn sphere_mapped(&self) -> bool {
        (0..UNITS).filter_map(|unit| self.groups.unit(unit)).any(|own| own.gens.spheres([Cap::TextureGenS, Cap::TextureGenT].map(|cap| own.enables.has(cap))))
    }

    fn camera_with(&mut self, turned: bool, raw: bool) -> Camera {
        let modelview = self.matrices.modelview.top();
        let normals = if turned { self.matrices.modelview.inverse_transposed(self.groups.exact) } else { Matrix::IDENTITY };
        Camera { modelview, through: self.matrices.projection.top().times(&modelview), normals, texture: core::array::from_fn(|unit| self.matrix_of(unit)), raw }
    }

    /// 頂点の色 (番号の形式では初めの値が番号)。
    ///
    /// # 契約
    /// - 後: 今の色か番号 @test(vertices_take_the_current_values)
    #[must_use]
    pub const fn color(&self) -> [f32; 4] {
        if indexed(self.format) { [self.groups.current.index, 0.0, 0.0, 0.0] } else { self.groups.current.color }
    }

    /// 今の法線を目の座標にしたもの。
    ///
    /// # 契約
    /// - 後: GL_NORMALIZE が入っていれば長さ 1 @test(vertices_take_the_current_values)
    fn turned(&self, camera: &Camera) -> [f32; 3] {
        let [x, y, z] = self.groups.current.normal;
        let [x, y, z, _] = camera.normals.apply([x, y, z, 0.0]);
        if self.groups.enables.has(Cap::Normalize) && !camera.raw { unit([x, y, z]).0 } else { [x, y, z] }
    }

    /// 目の座標 `eye` の点の、材質の面 `side` (0 が表、1 が裏) の色。
    ///
    /// # 契約
    /// - 後: 光の計算が切れていれば今の色。入っていれば、裏は法線を逆にした光の色。番号は面の番号のビットにする @test(vertices_take_the_current_values) @test(sake::guests glindex::the_default_host_matches_windows)
    fn lit(&self, camera: &Camera, eye: [f32; 4], back: bool) -> [f32; 4] {
        let groups = &self.groups;
        if !groups.enables.has(Cap::Lighting) {
            return self.color();
        }
        let normal = self.turned(camera);
        let spot = Spot { eye, normal: if back { normal.map(|part| -part) } else { normal } };
        let [front, rear] = &groups.lighting.materials;
        let material = if back { rear } else { front };
        if indexed(self.format) {
            return [self.format.wrapped_index(groups.lighting.shade_index(groups.enables, material, &spot)), 0.0, 0.0, 0.0];
        }
        // フィードバックの間の光の色は、成分の倍率を掛けたまま頂点に持つ。
        let feeding = self.selection.is_diverting() && !self.selection.is_selecting();
        let shade = if feeding { Lighting::shade_scaled } else { Lighting::shade };
        shade(&groups.lighting, groups.enables, material, &spot, Scales::new(self.format))
    }

    /// 物の座標 `place` の頂点。`drawing` はつなぎ方。
    ///
    /// # 契約
    /// - 後: 今の色・法線・辺の印・光の頂点。辺の印は、離れた三角形・四角形と多角形だけが見る @test(vertices_take_the_current_values)
    #[must_use]
    pub fn vertex(&self, camera: &Camera, place: [f32; 4], drawing: Primitive) -> Vertex {
        if self.program != 0 {
            return self.unshaded(place, drawing);
        }
        let groups = &self.groups;
        let eye = camera.modelview.apply(place);
        let [_, _, depth, _] = eye;
        let both = groups.lighting.two_sided && groups.enables.has(Cap::Lighting);
        let edge = groups.current.edge != 0 || !matches!(drawing, Primitive::Triangles | Primitive::Quads | Primitive::Polygon);
        let source = Source { place, eye, normal: self.turned(camera) };
        // 単位行列で座標を作らない単位は、今の座標がそのまま出る。
        let coords = core::array::from_fn(|unit| {
            let current = groups.current.coords.get(unit).copied().absent(Absent::PastEnd, FIRST_COORDS);
            let Some(own) = groups.unit(unit) else { return current };
            let on = [Cap::TextureGenS, Cap::TextureGenT, Cap::TextureGenR, Cap::TextureGenQ].map(|cap| own.enables.has(cap));
            let matrix = camera.texture.get(unit).copied().absent(Absent::PastEnd, Matrix::IDENTITY);
            if matrix == Matrix::IDENTITY && on == [false; 4] { current } else { matrix.apply(own.gens.made(current, on, &source)) }
        });
        let corner = Corner { clip: camera.through.project(place), color: self.lit(camera, eye, false), eye: depth, fog: if groups.enables.has(Cap::Fog) { groups.fog.factor(depth) } else { 1.0 }, coords, inner: inner(groups.enables, &groups.planes, eye), edge };
        Vertex { corner, back: both.then(|| self.lit(camera, eye, true)), generic: 0 }
    }

    /// 今の色で描いた。色を往復させるのは、頂点を渡す呼び出しの他の呼び出しが来てから (guest/glfeedback.golden の twice.*、Windows 実機)。
    ///
    /// # 契約
    /// - 後: 色の形式では [`Context::restore_color`] が色を往復させる。番号の形式では変わらない @test(drawing_rounds_the_current_color_once)
    pub(crate) const fn mark_drawn(&mut self) {
        self.groups.current.drawn = !indexed(self.format);
    }

    /// 描いた後の今の色を、成分の倍率を往復させた色にする。
    ///
    /// # 契約
    /// - 後: 描いた後の初めの一回だけ色が変わる @test(drawing_rounds_the_current_color_once)
    pub(crate) fn restore_color(&mut self) {
        if core::mem::take(&mut self.groups.current.drawn) {
            self.groups.current.color = Scales::drawn(self.format).round_trip(self.groups.current.color);
        }
    }
}

#[cfg(test)]
mod tests {
    use sake_geom::Size;
    use crate::shared::Shared;
    use crate::command::Command;
    use crate::context::Context;
    use crate::enable::Cap;
    use crate::format::Number;
    use crate::names::Primitive;
    use crate::command::Given;

    fn context(number: u32) -> Context {
        Context::new(Number::new(number).unwrap().format(), Size { width: 4, height: 4 })
    }

    #[test]
    fn vertices_take_the_current_values() {
        let mut context = context(1);
        for command in [Command::Scale([2.0; 3]), Command::Color([0.5; 4]), Command::Edge(0), Command::ClipPlane(0x3000, [1.0, 0.0, 0.0, 0.0]), Command::Enable(Cap::ClipPlane0.word(), true)] {
            context.apply(&mut Shared::default(), &command).unwrap();
        }
        let camera = context.camera();
        let vertex = context.vertex(&camera, [1.0, 2.0, 3.0, 1.0], Primitive::Triangles);
        assert_eq!((vertex.corner.clip, vertex.corner.color, vertex.corner.eye, vertex.corner.inner, vertex.corner.edge, vertex.back), ([2.0, 4.0, 6.0, 1.0], [0.5; 4], 6.0, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], false, None));
        assert!(context.vertex(&camera, [0.0; 4], Primitive::TriangleStrip).corner.edge);
        // 光: 倍率 2 の行列では法線は半分になり、GL_NORMALIZE で戻る。裏には拡散光が届かない。
        for cap in [Cap::Lighting, Cap::Light0] {
            context.groups.enables.switch(cap, true);
        }
        context.groups.lighting.two_sided = true;
        let camera = context.camera();
        let red = |context: &Context| {
            let vertex = context.vertex(&camera, [0.0, 0.0, 0.0, 1.0], Primitive::Points);
            [vertex.corner.color[0], vertex.back.unwrap()[0]].map(|red| (red * 100.0).round())
        };
        assert_eq!(red(&context), [44.0, 4.0]);
        context.groups.enables.switch(Cap::Normalize, true);
        assert_eq!(red(&context), [84.0, 4.0]);
    }

    #[test]
    fn drawing_rounds_the_current_color_once() {
        let mut context = context(1);
        let red = 0.2f32;
        context.groups.current.color = [red; 4];
        context.mark_drawn();
        context.mark_drawn();
        assert_eq!(context.groups.current.color, [red; 4]);
        context.restore_color();
        context.restore_color();
        assert_eq!(context.groups.current.color, [(red * 255.0) * (1.0 / 255.0); 4]);
        let mut indexes = self::context(29);
        indexes.groups.current.index = 3.0;
        indexes.mark_drawn();
        indexes.restore_color();
        assert_eq!((indexes.color(), indexes.groups.current.color), ([3.0, 0.0, 0.0, 0.0], [1.0; 4]));
    }

    #[test]
    fn raster_maps_the_raw_normal_until_a_normal_matrix_is_made() {
        let mut context = context(1);
        for command in [Command::Normal([0.3, -0.2, 0.9]), Command::Scale([2.0; 3]), Command::TexGen(0x2000, 0x2500, Given::One(9218.0)), Command::Enable(Cap::TextureGenS.word(), true)] {
            context.apply(&mut Shared::default(), &command).unwrap();
        }
        let across = |context: &mut Context| {
            let camera = context.raster_camera();
            context.vertex(&camera, [0.0, 0.0, 1.0, 1.0], Primitive::Points).corner.coords[0][0]
        };
        let raw = across(&mut context);
        assert_ne!(context.camera(), super::Camera::START);
        assert_ne!(across(&mut context).to_bits(), raw.to_bits());
    }
}
