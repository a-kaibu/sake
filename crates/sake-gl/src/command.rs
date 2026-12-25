//! 文脈の状態を変える呼び出し。引数はゲストの渡した語と数のまま持ち、確かめるのは [`Context::run`] が行うとき
//! (リストに記録した呼び出しは、記録したときでなく呼んだときに誤りになるため)。
//! 規則は kikizake の opengl の goldens (Windows 実機)。

use crate::context::Context;
use crate::enable::{Cap, Mask};
use crate::error::GlError;
use crate::fog::FogScalar;
use crate::format::STENCIL_BITS;
use crate::light::{Glow, LightScalar, MaterialValue, Shininess, Tracked};
use crate::matrix::{Matrix, Planes};
use crate::names::{Compare, DestFactor, Face, HintMode, HintTarget, LogicOp, MatrixMode, PolygonMode, Primitive, Shade, Side, SourceFactor, StencilOp, Winding, gl_enum};
use crate::number::narrow;
use crate::pixel::{Amount, StoreValue, TransferValue};
use crate::shape::Batch;
use crate::shared::Shared;
use crate::texture::Target;
use crate::texture::coords::GenChange;
use crate::state::{Area, Current};

pub mod layout;

/// 数の渡し方。値が四つの名前 (色・位置・向き) は、番地で渡す呼び出しだけが受け付ける。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Given {
    /// 一つの数 (glLightf など)。
    One(f32),
    /// 番地の先の数 (glLightfv など)。名前の読まない分は 0。
    Many([f32; 4]),
}

impl Given {
    /// 最初の数。
    ///
    /// # 契約
    /// - 後: 渡された一つの数か、並びの最初の数 @test(vector_names_need_a_vector)
    #[must_use]
    pub const fn first(self) -> f32 {
        match self {
            Given::One(value) | Given::Many([value, _, _, _]) => value,
        }
    }

    /// 四つの数。
    ///
    /// # 契約
    /// - 拒む: 一つの数で渡されたら [`GlError::InvalidEnum`]
    /// - 後: 並びの四つの数 @test(vector_names_need_a_vector)
    pub(crate) const fn many(self) -> Result<[f32; 4], GlError> {
        match self {
            Given::Many(values) => Ok(values),
            Given::One(_) => Err(GlError::InvalidEnum),
        }
    }
}

gl_enum! {
    /// 光の、並びで渡す値 (glLightfv)。
    LightVector {
        /// 環境光。
        Ambient = 0x1200,
        /// 拡散光。
        Diffuse = 0x1201,
        /// 鏡面光。
        Specular = 0x1202,
        /// 位置。
        Position = 0x1203,
        /// 円錐の向き。
        SpotDirection = 0x1204,
    }
}

/// GL_PACK_SWAP_BYTES。
const PACK_SWAP_BYTES: u32 = 0xd00;
/// GL_SHININESS。
const SHININESS: u32 = 0x1601;
/// GL_COLOR_INDEXES。
const COLOR_INDEXES: u32 = 0x1603;
/// GL_FOG_COLOR。
const FOG_COLOR: u32 = 0xb66;
/// GL_LIGHT_MODEL_LOCAL_VIEWER。
const LOCAL_VIEWER: u32 = 0xb51;
/// GL_LIGHT_MODEL_TWO_SIDE。
const TWO_SIDE: u32 = 0xb52;
/// GL_LIGHT_MODEL_AMBIENT。
const SCENE_AMBIENT: u32 = 0xb53;

/// 状態を変える呼び出し。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// glBegin。
    Begin(u32),
    /// glVertex。
    Vertex([f32; 4]),
    /// glFlush・glFinish。
    Flush,
    /// glEnable・glDisable。
    Enable(u32, bool),
    /// glHint。
    Hint(u32, u32),
    /// glMatrixMode。
    MatrixMode(u32),
    /// glLoadIdentity。
    LoadIdentity,
    /// glLoadMatrix・glLoadIdentity。
    LoadMatrix(Matrix),
    /// glMultMatrix・glTranslate・glRotate。
    MultMatrix(Matrix),
    /// glScale。
    Scale([f32; 3]),
    /// glOrtho。
    Ortho(Planes),
    /// glFrustum。
    Frustum(Planes),
    /// glPushMatrix。
    PushMatrix,
    /// glPopMatrix。
    PopMatrix,
    /// glViewport。
    Viewport([i32; 4]),
    /// glScissor。
    Scissor([i32; 4]),
    /// glDepthRange。
    DepthRange([f64; 2]),
    /// glCullFace。
    CullFace(u32),
    /// glFrontFace。
    FrontFace(u32),
    /// glPolygonMode。
    PolygonMode(u32, u32),
    /// glPolygonOffset。
    PolygonOffset([f32; 2]),
    /// glLineWidth。
    LineWidth(f32),
    /// glLineStipple。
    LineStipple(i32, u16),
    /// glPointSize。
    PointSize(f32),
    /// glShadeModel。
    ShadeModel(u32),
    /// glAlphaFunc。
    AlphaFunc(u32, f32),
    /// glBlendFunc。
    BlendFunc(u32, u32),
    /// glLogicOp。
    LogicOp(u32),
    /// glColorMask。
    ColorMask([u8; 4]),
    /// glIndexMask。
    IndexMask(u32),
    /// glClearColor。
    ClearColor([f32; 4]),
    /// glClearIndex。
    ClearIndex(f32),
    /// glClearDepth。
    ClearDepth(f64),
    /// glClearStencil。
    ClearStencil(i32),
    /// glClearAccum。
    ClearAccum([f32; 4]),
    /// glDepthFunc。
    DepthFunc(u32),
    /// glDepthMask。
    DepthMask(u8),
    /// glStencilFunc。
    StencilFunc(u32, i32, u32),
    /// glStencilOp。
    StencilOp([u32; 3]),
    /// glStencilMask。
    StencilMask(u32),
    /// glColor。
    Color([f32; 4]),
    /// glTexCoord。
    TexCoord([f32; 4]),
    /// glNormal。
    Normal([f32; 3]),
    /// glIndex。
    Index(f32),
    /// glEdgeFlag。
    Edge(u8),
    /// glLight (光、名前、値)。
    Light(u32, u32, Given),
    /// glLightModel (名前、値)。
    LightModel(u32, Given),
    /// glMaterial (面、名前、値)。
    Material(u32, u32, Given),
    /// glColorMaterial (面、色)。
    ColorMaterial(u32, u32),
    /// glFog (名前、値)。
    Fog(u32, Given),
    /// glPixelStore (名前、整数にした値)。
    PixelStore(u32, Amount),
    /// glPixelTransfer (名前、値)。
    PixelTransfer(u32, f32),
    /// glClipPlane (面、式の四つの係数)。
    ClipPlane(u32, [f64; 4]),
    /// glDrawBuffer。
    DrawBuffer(u32),
    /// glReadBuffer。
    ReadBuffer(u32),
    /// glPixelZoom。
    PixelZoom([f32; 2]),
    /// glBindTexture (種類、名前)。
    BindTexture(u32, u32),
    /// glTexParameter (種類、名前、値)。
    TexParameter(u32, u32, Given),
    /// glTexEnv (先、名前、値)。
    TexEnv(u32, u32, Given),
    /// glTexGen (座標、名前、値)。
    TexGen(u32, u32, Given),
    /// glPushAttrib。
    PushAttrib(u32),
    /// glPopAttrib。
    PopAttrib,
}

impl Command {
    /// glBegin と glEnd の間で呼べるか。
    ///
    /// # 契約
    /// - 後: 頂点を渡すもの、今の値と材質を変えるもの、glFlush、glFinish だけが真 @test(only_vertex_values_change_between_begin_and_end)
    #[must_use]
    pub const fn inside(&self) -> bool {
        matches!(self, Command::Vertex(_) | Command::Flush | Command::Color(_) | Command::TexCoord(_) | Command::Normal(_) | Command::Index(_) | Command::Edge(_) | Command::Material(..))
    }
}

/// 語 `word` を型 `T` にする。
///
/// # 契約
/// - 拒む: 型の語でなければ [`GlError::InvalidEnum`]
/// - 後: 語の値 @test(unknown_words_change_nothing)
fn known<T>(value: Option<T>) -> Result<T, GlError> {
    value.ok_or(GlError::InvalidEnum)
}

/// 0 から 1 にした値。
///
/// # 契約
/// - 後: 0 から 1 @test(values_are_held_to_their_ranges)
const fn unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

/// `first` から続く `count` 個の語の中の、`word` の位置。
///
/// # 契約
/// - 拒む: 続きの外の語は `None`
/// - 後: `word - first` @test(unknown_words_change_nothing)
///
/// 篩型で絞らない: ゲストの渡すどの語でも (続きの外は拒む)
fn index_from(word: u32, first: u32, count: usize) -> Option<usize> {
    usize::try_from(word.checked_sub(first)?).ok().filter(|index| *index < count)
}

/// 一つのバイトの範囲にした値。
///
/// # 契約
/// - 後: 負なら 0、255 を超えれば 255 @test(values_are_held_to_their_ranges)
///
/// 篩型で絞らない: ゲストの渡すどの値でも
fn held(value: i32) -> u8 {
    let [low, _, _, _] = value.clamp(0, 255).to_le_bytes();
    low
}

/// ステンシルの値のうち、面が持つビット。
///
/// # 契約
/// - 後: 下の [`STENCIL_BITS`] ビット @test(values_are_held_to_their_ranges)
///
/// 篩型で絞らない: どの値でも (受け取って写すだけ)
const fn stencil(value: u32) -> u8 {
    const { assert!(STENCIL_BITS == 8, "ステンシルの一つの値は 1 バイト") };
    let [low, _, _, _] = value.to_le_bytes();
    low
}

/// 太さと大きさ。
///
/// # 契約
/// - 拒む: 0 以下なら [`GlError::InvalidValue`]
/// - 後: 渡された値 @test(values_are_held_to_their_ranges)
fn thick(value: f32) -> Result<f32, GlError> {
    if value <= 0.0 { Err(GlError::InvalidValue) } else { Ok(value) }
}

impl Context {
    /// 呼び出し `command` を行う。誤りは記録する。
    ///
    /// # 契約
    /// - 後: [`Context::apply`] の通り。最初の誤りだけを覚える @test(unknown_words_change_nothing)
    /// - 変える: self, shared
    pub fn run(&mut self, shared: &mut Shared, command: &Command) {
        if let Err(error) = self.apply(shared, command) {
            self.record(error);
        }
    }

    /// 呼び出し `command` を行う。
    ///
    /// # 契約
    /// - 拒む: glBegin と glEnd の間で呼べないものは [`GlError::InvalidOperation`]、知らない語は [`GlError::InvalidEnum`]、範囲の外は [`GlError::InvalidValue`]、積み場の端は [`GlError::StackOverflow`] と [`GlError::StackUnderflow`]
    /// - 後: 呼び出しの変える状態だけが変わる @test(values_are_held_to_their_ranges) @test(vector_names_need_a_vector)
    /// - 変える: self, shared
    /// - 失敗: 変えうる self, shared — [`Context::pop_attributes`] だけが変え、他の呼び出しは何も変えない @test(unknown_words_change_nothing) @test(sake-gl texture::tests::popped_attributes_bind_again)
    pub fn apply(&mut self, shared: &mut Shared, command: &Command) -> Result<(), GlError> {
        if self.drawing.is_some() && !command.inside() {
            return Err(GlError::InvalidOperation);
        }
        let groups = &mut self.groups;
        match *command {
            Command::Begin(primitive) => {
                self.drawing = Some(known(Primitive::new(primitive))?);
                self.batch = Batch { camera: self.camera(), vertices: Vec::new() };
                self.settle_transfer();
            }
            Command::Vertex(place) => {
                if let Some(drawing) = self.drawing {
                    let vertex = self.vertex(&self.batch.camera, place, drawing);
                    self.batch.vertices.push(vertex);
                }
            }
            Command::Flush => {}
            Command::Enable(cap, on) => {
                let cap = known(Cap::new(cap))?;
                groups.enables.switch(cap, on);
                if cap == Cap::ColorMaterial {
                    self.track_color();
                }
            }
            Command::Hint(target, mode) => self.set_hint(target, mode)?,
            Command::MatrixMode(mode) => groups.matrix = known(MatrixMode::new(mode))?,
            Command::LoadIdentity => self.reset_matrix(),
            Command::LoadMatrix(matrix) => self.step(|_| matrix),
            Command::MultMatrix(matrix) => self.step(|top| top.times(&matrix)),
            Command::Scale([x, y, z]) => self.step(|top| top.scaled(x, y, z)),
            Command::Ortho(planes) => {
                let matrix = Matrix::ortho(&planes)?;
                self.step(|top| top.times(&matrix));
            }
            Command::Frustum(planes) => {
                let matrix = Matrix::frustum(&planes)?;
                self.step(|top| top.times(&matrix));
            }
            Command::PushMatrix => self.push_matrix()?,
            Command::PopMatrix => self.pop_matrix()?,
            Command::Viewport([x, y, width, height]) => groups.viewport.area = Area::new(x, y, width, height)?.held(),
            Command::Scissor([x, y, width, height]) => groups.scissor = Area::new(x, y, width, height)?,
            Command::DepthRange(range) => groups.viewport.depth = range.map(|end| narrow(end.clamp(0.0, 1.0))),
            Command::CullFace(face) => groups.polygon.cull = known(Face::new(face))?,
            Command::FrontFace(winding) => groups.polygon.front = known(Winding::new(winding))?,
            Command::PolygonMode(face, mode) => {
                let (face, mode) = (known(Face::new(face))?, known(PolygonMode::new(mode))?);
                let [front, back] = groups.polygon.modes;
                groups.polygon.modes = match face {
                    Face::Front => [mode, back],
                    Face::Back => [front, mode],
                    Face::FrontAndBack => [mode, mode],
                };
            }
            Command::PolygonOffset([factor, units]) => {
                groups.polygon.offset_factor = factor;
                groups.polygon.offset_units = units;
            }
            Command::LineWidth(width) => groups.line.width = thick(width)?,
            Command::LineStipple(factor, pattern) => {
                groups.line.factor = held(factor.max(1));
                groups.line.pattern = pattern;
            }
            Command::PointSize(size) => groups.point_size = thick(size)?,
            Command::ShadeModel(shade) => groups.shade = known(Shade::new(shade))?,
            Command::AlphaFunc(compare, reference) => groups.color.alpha = (known(Compare::new(compare))?, unit(reference)),
            Command::BlendFunc(source, dest) => groups.color.blend = (known(SourceFactor::new(source))?, known(DestFactor::new(dest))?),
            Command::LogicOp(logic) => groups.color.logic = known(LogicOp::new(logic))?,
            Command::ColorMask(mask) => groups.color.mask = mask,
            Command::IndexMask(mask) => groups.color.index_mask = mask & self.format.index_mask(),
            Command::ClearColor(color) => groups.color.clear = color.map(unit),
            Command::ClearIndex(index) => groups.color.clear_index = self.format.held_index(index),
            Command::ClearDepth(depth) => groups.depth.clear = depth.clamp(0.0, 1.0),
            Command::ClearStencil(value) => groups.stencil.clear = stencil(value.cast_unsigned()),
            Command::ClearAccum(color) => groups.clear_accum = color.map(|part| part.clamp(-1.0, 1.0)),
            Command::DepthFunc(compare) => groups.depth.compare = known(Compare::new(compare))?,
            Command::DepthMask(write) => groups.depth.write = write,
            Command::StencilFunc(compare, reference, mask) => {
                groups.stencil.compare = known(Compare::new(compare))?;
                groups.stencil.reference = held(reference);
                groups.stencil.mask = stencil(mask);
            }
            Command::StencilOp([fail, depth_fail, pass]) => groups.stencil.operations = [known(StencilOp::new(fail))?, known(StencilOp::new(depth_fail))?, known(StencilOp::new(pass))?],
            Command::StencilMask(mask) => groups.stencil.write = stencil(mask),
            Command::Color(color) => {
                groups.current.color = color;
                self.track_color();
            }
            Command::TexCoord(coords) => groups.current.coords = coords,
            Command::Normal(normal) => groups.current.normal = normal,
            Command::Index(index) => groups.current.index = index,
            Command::Edge(edge) => groups.current.edge = edge,
            Command::Light(light, name, value) => self.set_light(light, name, value)?,
            Command::LightModel(name, value) => self.set_scene(name, value)?,
            Command::Material(face, name, value) => self.set_material(face, name, value)?,
            Command::ColorMaterial(face, color) => {
                groups.lighting.tracking = (known(Face::new(face))?, known(Tracked::new(color))?);
                self.track_color();
            }
            Command::Fog(FOG_COLOR, value) => groups.fog.set_color(value.many()?),
            Command::Fog(name, value) => groups.fog.set(known(FogScalar::new(name))?, value.first())?,
            Command::PixelStore(name, value) => self.set_store(name, value)?,
            Command::PixelTransfer(name, value) => groups.transfer.set(known(TransferValue::new(name))?, value),
            Command::ClipPlane(plane, equation) => self.set_plane(plane, equation)?,
            Command::DrawBuffer(side) => groups.color.draw = self.format.drawn(known(Side::new(side))?)?,
            Command::ReadBuffer(side) => groups.read = self.format.read(known(Side::new(side))?)?,
            Command::PixelZoom(zoom) => groups.transfer.zoom = zoom,
            Command::PushAttrib(mask) => self.push_attributes(Mask(mask))?,
            Command::PopAttrib => self.pop_attributes(shared)?,
            Command::BindTexture(target, name) => self.textures.bind(shared, known(Target::new(target))?, name)?,
            Command::TexParameter(target, name, value) => self.textures.held.get_mut(known(Target::new(target))?).params.set(name, value)?,
            Command::TexEnv(target, name, value) => groups.env.set(target, name, value)?,
            Command::TexGen(axis, name, value) => self.set_gen(GenChange::new(axis, name, value)?),
        }
        Ok(())
    }

    /// テクスチャの座標の作り方を変える (glTexGen)。目の座標の面は今の行列の逆行列の転置で写す。
    ///
    /// # 契約
    /// - 後: その座標のその値だけが変わる。逆行列は目の座標の面でだけ作る @test(sake::guests gltexenv::the_default_host_matches_windows)
    fn set_gen(&mut self, change: GenChange) {
        let change = change.seen(|| self.matrices.modelview.inverse_transposed());
        self.groups.gens.set(change);
    }

    /// 望みを変える (glHint)。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]
    /// - 後: `target` の望みだけが変わる @test(sake::guests glset::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    ///
    /// 篩型で絞らない: ゲストの渡すどの語でも (知らない語は拒む)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<(), GlError>)]
    fn set_hint(&mut self, target: u32, mode: u32) -> Result<(), GlError> {
        let (target, mode) = (known(HintTarget::new(target))?, known(HintMode::new(mode))?);
        self.groups.hints.set(target, mode);
        Ok(())
    }

    /// 画像の並びを変える (glPixelStore)。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は [`GlError::InvalidEnum`]、[`crate::pixel::Store::set`] の拒む値は [`GlError::InvalidValue`]
    /// - 後: 渡す画像か受け取る画像の、その値だけが変わる @test(sake::guests glset::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::guests glset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも (知らない名前は拒む)
    #[flux_rs::spec(fn(&mut Self, u32, Amount) -> Result<(), GlError>)]
    fn set_store(&mut self, name: u32, value: Amount) -> Result<(), GlError> {
        let which = |base: u32| StoreValue::new(name.checked_sub(base)?.checked_add(StoreValue::SwapBytes.word())?);
        match (which(StoreValue::SwapBytes.word()), which(PACK_SWAP_BYTES)) {
            (Some(which), _) => self.unpack.set(which, value),
            (None, Some(which)) => self.pack.set(which, value),
            (None, None) => Err(GlError::InvalidEnum),
        }
    }

    /// 切り取る面を、今の行列で目の座標の式にして覚える (glClipPlane)。
    ///
    /// # 契約
    /// - 拒む: 面でない語は [`GlError::InvalidEnum`]
    /// - 後: その面の式だけが変わる @test(sake::guests glcalc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::guests glset::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡すどの値でも (知らない面は拒む)
    #[flux_rs::spec(fn(&mut Self, u32, [f64; 4]) -> Result<(), GlError>)]
    fn set_plane(&mut self, plane: u32, equation: [f64; 4]) -> Result<(), GlError> {
        let index = known(index_from(plane, Cap::ClipPlane0.word(), self.groups.planes.len()))?;
        let equation = equation.map(narrow);
        let seen = self.matrices.modelview.inverse_transposed().apply(equation);
        if let Some(slot) = self.groups.planes.get_mut(index) {
            *slot = seen;
        }
        Ok(())
    }

    /// 光の全体の値を変える (glLightModel)。
    ///
    /// # 契約
    /// - 拒む: 知らない名前と、一つの数で渡した環境光は [`GlError::InvalidEnum`]
    /// - 後: その値だけが変わる @test(vector_names_need_a_vector)
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    #[flux_rs::spec(fn(&mut Self, u32, Given) -> Result<(), GlError>)]
    fn set_scene(&mut self, name: u32, value: Given) -> Result<(), GlError> {
        let lighting = &mut self.groups.lighting;
        match name {
            LOCAL_VIEWER => lighting.local_viewer = value.first() != 0.0,
            TWO_SIDE => lighting.two_sided = value.first() != 0.0,
            SCENE_AMBIENT => lighting.scene = Glow::new(value.many()?),
            _ => return Err(GlError::InvalidEnum),
        }
        Ok(())
    }

    /// 光の値を変える (glLight)。
    ///
    /// # 契約
    /// - 拒む: 光か名前でない語と、一つの数で渡した並びの値は [`GlError::InvalidEnum`]、範囲の外の数は [`GlError::InvalidValue`]
    /// - 後: その光のその値だけが変わる。位置と向きは今の行列で目の座標にする @test(vector_names_need_a_vector)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Given) -> Result<(), GlError>)]
    fn set_light(&mut self, light: u32, name: u32, value: Given) -> Result<(), GlError> {
        let (index, mut next) = known(self.groups.lighting.numbered(light))?;
        if let Some(vector) = LightVector::new(name) {
            let values = value.many()?;
            let [x, y, z, _] = values;
            match vector {
                LightVector::Ambient => next.ambient = Glow::new(values),
                LightVector::Diffuse => next.diffuse = Glow::new(values),
                LightVector::Specular => next.specular = Glow::new(values),
                LightVector::Position => next.place(values, &self.matrices.modelview.top()),
                LightVector::SpotDirection => next.aim([x, y, z], &self.matrices.modelview.inverse_transposed()),
            }
        } else {
            next.set(known(LightScalar::new(name))?, value.first())?;
        }
        if let Some(slot) = self.groups.lighting.lights.get_mut(index) {
            *slot = next;
        }
        Ok(())
    }

    /// 材質の値を変える (glMaterial)。
    ///
    /// # 契約
    /// - 拒む: 面か名前でない語と、一つの数で渡した並びの値は [`GlError::InvalidEnum`]、範囲の外の鋭さは [`GlError::InvalidValue`]
    /// - 後: その面のその値だけが変わる。今の色が追う色は変えない @test(vector_names_need_a_vector)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(unknown_words_change_nothing)
    ///
    /// 篩型で絞らない: どの値でも (受け取って写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, u32, Given) -> Result<(), GlError>)]
    fn set_material(&mut self, face: u32, name: u32, value: Given) -> Result<(), GlError> {
        // 値を面の語より先に確かめる (知らない面でも、範囲の外の鋭さは GL_INVALID_VALUE)。
        let value = match name {
            SHININESS => MaterialValue::Shininess(Shininess::new(value.first())?),
            COLOR_INDEXES => {
                let [ambient, diffuse, specular, _] = value.many()?;
                MaterialValue::Indexes([ambient, diffuse, specular])
            }
            _ => MaterialValue::Color(known(Tracked::new(name))?, value.many()?),
        };
        let face = known(Face::new(face))?;
        let tracking = self.groups.enables.has(Cap::ColorMaterial);
        self.groups.lighting.set_material(face, value, tracking);
        Ok(())
    }

    /// GL_COLOR_MATERIAL が入っていれば、今の色を追う材質の色に写す。
    ///
    /// # 契約
    /// - 後: 入っていれば追う色が今の色。切れていれば何も変えない @test(the_current_color_drives_the_material)
    /// - 変える: self
    fn track_color(&mut self) {
        let Current { color, .. } = self.groups.current;
        if self.groups.enables.has(Cap::ColorMaterial) {
            self.groups.lighting.track(color);
        }
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use crate::component::Component;
    use crate::shared::Shared;
    use crate::light::Glow;
    use super::layout::Shape;
    use super::{Command, Given};
    use crate::context::Context;
    use crate::error::GlError;
    use crate::format::Number;
    use crate::matrix::{Matrix, Planes};
    use crate::names::{Compare, Face, PolygonMode, Primitive};

    fn context() -> Context {
        Context::new(Number::new(1).unwrap().format(), 16, 16)
    }

    const NOTHING: Planes = Planes { left: 0.0, right: 0.0, bottom: 0.0, top: 1.0, near: 1.0, far: 2.0 };

    #[test]
    fn unknown_words_change_nothing() {
        const FOUR: Given = Given::Many([1.0; 4]);
        let enums = [
            Command::Begin(10), Command::Enable(0x8074, true), Command::Hint(0xc55, 0x1100), Command::Hint(0xc50, 0x1103), Command::MatrixMode(0x1703),
            Command::CullFace(0x406), Command::FrontFace(0x902), Command::PolygonMode(0x404, 0x1b03), Command::PolygonMode(0x407, 0x1b00), Command::ShadeModel(0),
            Command::AlphaFunc(0x208, 0.5), Command::BlendFunc(0x300, 1), Command::BlendFunc(1, 0x308), Command::LogicOp(0x1510), Command::DepthFunc(0),
            Command::StencilFunc(0x1ff, 3, 3), Command::StencilOp([0, 0, 1]), Command::Light(0x4008, 0x1200, FOUR), Command::Light(0x3fff, 0x1200, FOUR), Command::Light(0x4000, 0x120a, FOUR),
            Command::LightModel(0xb54, FOUR), Command::Material(0x406, 0x1200, FOUR), Command::Material(0x404, 0x1604, FOUR), Command::ColorMaterial(0x404, 0x1601), Command::Fog(0xb67, FOUR),
            Command::PixelTransfer(0xd16, 1.0),
        ];
        let values = [
            Command::Ortho(NOTHING), Command::Frustum(NOTHING), Command::Viewport([0, 0, -1, 1]), Command::Scissor([0, 0, 1, -1]), Command::LineWidth(0.0), Command::PointSize(-1.0),
            Command::Light(0x4000, 0x1205, Given::One(129.0)), Command::Material(0x404, 0x1601, Given::One(-1.0)), Command::Fog(0xb62, Given::One(-1.0)),
        ];
        let others = [(Command::PopMatrix, GlError::StackUnderflow), (Command::PopAttrib, GlError::StackUnderflow)];
        let all = enums.map(|command| (command, GlError::InvalidEnum)).into_iter().chain(values.map(|command| (command, GlError::InvalidValue))).chain(others);
        for (command, error) in all {
            let mut now = context();
            assert_eq!(now.apply(&mut Shared::default(), &command), Err(error), "{command:?}");
            assert_eq!(now, context(), "{command:?}");
            now.run(&mut Shared::default(), &command);
            assert_eq!(now.ask_error(), Some(error));
        }
    }

    #[test]
    fn vectors_have_the_length_of_their_name() {
        let shapes = |of: fn(u32) -> Shape, names: core::ops::RangeInclusive<u32>| names.map(of).collect::<Vec<_>>();
        assert_eq!(shapes(Shape::of_light, 0x1200..=0x120a), [&[Shape::Color; 3][..], &[Shape::Four, Shape::Three], &[Shape::One; 5], &[Shape::Unknown]].concat());
        assert_eq!(shapes(Shape::of_material, 0x1600..=0x1604), [Shape::Color, Shape::One, Shape::Color, Shape::Three, Shape::Unknown]);
        assert_eq!(shapes(Shape::of_scene, 0xb51..=0xb54), [Shape::One, Shape::One, Shape::Color, Shape::Unknown]);
        assert_eq!(shapes(Shape::of_env, 0x21ff..=0x2202), [Shape::Unknown, Shape::One, Shape::Color, Shape::Unknown]);
        assert_eq!(shapes(Shape::of_gen, 0x24ff..=0x2503), [Shape::Unknown, Shape::One, Shape::Four, Shape::Four, Shape::Unknown]);
        assert_eq!([0x1004, 0x2800, 0x2801, 0x2802, 0x2803, 0x8066, 0x8067].map(Shape::of_texture), [Shape::Color, Shape::One, Shape::One, Shape::One, Shape::One, Shape::Part, Shape::Unknown]);
        assert_eq!([Shape::Part, Shape::One].map(|shape| shape.number(i32::MAX)), [i32::MAX.color(), 2_147_483_648.0]);
        assert_eq!(shapes(Shape::of_fog, 0xb61..=0xb67), [&[Shape::One; 5][..], &[Shape::Color, Shape::Unknown]].concat());
    }

    #[test]
    fn vector_names_need_a_vector() {
        let mut now = context();
        for name in 0x1200..=0x1204 {
            assert_eq!(now.apply(&mut Shared::default(), &Command::Light(0x4001, name, Given::One(1.0))), Err(GlError::InvalidEnum));
            now.apply(&mut Shared::default(), &Command::Light(0x4001, name, Given::Many([0.0, 0.0, 2.0, 1.0]))).unwrap();
        }
        now.apply(&mut Shared::default(), &Command::Light(0x4001, 0x1206, Given::Many([45.0, 9.0, 9.0, 9.0]))).unwrap();
        let light = now.groups.lighting.lights[1];
        assert_eq!((light.ambient, light.diffuse, light.specular, light.position), (Glow::new([0.0, 0.0, 2.0, 1.0]), Glow::new([0.0, 0.0, 2.0, 1.0]), Glow::new([0.0, 0.0, 2.0, 1.0]), [0.0, 0.0, 2.0, 1.0]));
        assert_eq!((light.direction, light.cutoff), ([0.0, 0.0, 2.0], 45.0));
        for name in [0x1200, 0x1602, 0x1603] {
            assert_eq!(now.apply(&mut Shared::default(), &Command::Material(0x405, name, Given::One(1.0))), Err(GlError::InvalidEnum));
            now.apply(&mut Shared::default(), &Command::Material(0x405, name, Given::Many([4.0, 3.0, 2.0, 1.0]))).unwrap();
        }
        let [front, back] = now.groups.lighting.materials;
        assert_eq!(front, context().groups.lighting.materials[0]);
        assert_eq!((back.ambient, back.diffuse, back.indexes), ([4.0, 3.0, 2.0, 1.0], [4.0, 3.0, 2.0, 1.0], [4.0, 3.0, 2.0]));
        assert_eq!([Command::Fog(0xb66, Given::One(1.0)), Command::LightModel(0xb53, Given::One(1.0))].map(|command| now.apply(&mut Shared::default(), &command)), [Err(GlError::InvalidEnum); 2]);
        now.apply(&mut Shared::default(), &Command::LightModel(0xb52, Given::One(1.0))).unwrap();
        assert!(now.groups.lighting.two_sided && !now.groups.lighting.local_viewer);
    }

    #[test]
    fn values_are_held_to_their_ranges() {
        let mut now = context();
        for command in [
            Command::ClearColor([2.0, -1.0, 0.5, 1.0]), Command::ClearAccum([2.0, -2.0, 0.5, 0.0]), Command::ClearDepth(3.0), Command::DepthRange([-1.0, 0.25]), Command::ClearStencil(-1),
            Command::StencilFunc(0x203, 300, 0x1ff), Command::StencilMask(0x10f), Command::AlphaFunc(0x204, 7.0), Command::LineStipple(0, 0xAAAA), Command::LineWidth(0.25), Command::Viewport([-5, 6, 20000, 7]),
            Command::PolygonMode(0x405, 0x1b01), Command::Scale([2.0, 1.0, 1.0]),
        ] {
            now.apply(&mut Shared::default(), &command).unwrap();
        }
        let groups = &now.groups;
        assert_eq!((groups.color.clear, groups.clear_accum), ([1.0, 0.0, 0.5, 1.0], [1.0, -1.0, 0.5, 0.0]));
        assert_eq!((groups.depth.clear, groups.viewport.depth, groups.stencil.clear), (1.0, [0.0, 0.25], 0xff));
        assert_eq!((groups.stencil.compare, groups.stencil.reference, groups.stencil.mask, groups.stencil.write), (Compare::Lequal, 255, 0xff, 0xf));
        assert_eq!((groups.color.alpha, groups.line.factor, groups.line.pattern, groups.line.width), ((Compare::Greater, 1.0), 1, 0xAAAA, 0.25));
        assert_eq!((groups.viewport.area.x, groups.viewport.area.width, groups.viewport.area.height), (-5, 16384, 7));
        assert_eq!(groups.polygon.modes, [PolygonMode::Fill, PolygonMode::Line]);
        assert_eq!(now.matrices.modelview.top(), Matrix::IDENTITY.scaled(2.0, 1.0, 1.0));
        now.apply(&mut Shared::default(), &Command::LineStipple(999, 1)).unwrap();
        assert_eq!(now.groups.line.factor, 255);
    }

    #[test]
    fn only_vertex_values_change_between_begin_and_end() {
        let mut now = context();
        now.apply(&mut Shared::default(), &Command::Begin(9)).unwrap();
        assert_eq!(now.drawing, Some(Primitive::Polygon));
        for command in [Command::Begin(0), Command::PushMatrix, Command::PushAttrib(0), Command::Light(0x4000, 0x1205, Given::One(1.0))] {
            assert_eq!(now.apply(&mut Shared::default(), &command), Err(GlError::InvalidOperation));
        }
        for command in [Command::Flush, Command::Color([0.5; 4]), Command::Normal([0.0; 3]), Command::Index(4.0), Command::Edge(0), Command::Material(0x404, 0x1601, Given::One(3.0))] {
            now.apply(&mut Shared::default(), &command).unwrap();
        }
        now.end().unwrap();
        assert_eq!((now.drawing, now.groups.current.index, now.groups.current.edge), (None, 4.0, 0));
    }

    #[test]
    fn the_current_color_drives_the_material() {
        let mut now = context();
        now.apply(&mut Shared::default(), &Command::ColorMaterial(0x404, 0x1202)).unwrap();
        now.apply(&mut Shared::default(), &Command::Color([0.5, 0.25, 0.125, 1.0])).unwrap();
        assert_eq!(now.groups.lighting.materials, context().groups.lighting.materials);
        now.apply(&mut Shared::default(), &Command::Enable(0xb57, true)).unwrap();
        assert_eq!(now.groups.lighting.tracking.0, Face::Front);
        assert_eq!(now.groups.lighting.materials[0].specular, [0.5, 0.25, 0.125, 1.0]);
        now.apply(&mut Shared::default(), &Command::Color([1.0; 4])).unwrap();
        assert_eq!(now.groups.lighting.materials.map(|material| material.specular), [[1.0; 4], [0.0, 0.0, 0.0, 1.0]]);
    }
}
