//! 文脈の状態を変える呼び出し。引数はゲストの渡した語と数のまま持ち、確かめるのは [`Context::run`] が行うとき
//! (リストに記録した呼び出しは、記録したときでなく呼んだときに誤りになるため)。
//! 規則は kikizake の opengl の goldens (Windows 実機)。

use sake_geom::Size;
use sake_geom::Point;
use crate::query::Ask;
use crate::select::NameOp;
use sake_save::Save;
use crate::context::Context;
use crate::enable::{Cap, Mask};
use crate::error::GlError;
use crate::fog::FogScalar;
use crate::format::STENCIL_BITS;
use crate::light::{Glow, LightScalar, MaterialValue, Shininess, Tracked};
use crate::matrix::{Made, Matrix, Planes};
use crate::blending::{Equation, Weights};
use crate::state::{FIRST_COORDS, IMAGE_UNITS, TEXTURE0};
use crate::enable::Enables;
use crate::texture::blend::adds;
use crate::names::{Compare, DestFactor, Face, HintMode, HintTarget, LogicOp, MatrixMode, PolygonMode, Primitive, Shade, Side, SourceFactor, StencilOp, Winding, gl_enum};
use crate::number::narrow;
use crate::pixel::{Amount, StoreValue, TransferValue};
use crate::shape::Batch;
use crate::shared::Shared;
use crate::texture::Target;
use crate::texture::coords::GenChange;
use crate::state::{Area, Current};

pub mod layout;

use self::layout::Shape;

pub mod calls;
mod given;
mod kinds;
mod words;
mod apply;
mod setters;

pub use given::{Given, LightVector};
use words::{held, index_from, known, stencil, thick, unit};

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
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub enum Command {
    /// glBegin。
    Begin(u32),
    /// glVertex。
    Vertex([f32; 4]),
    /// glFlush・glFinish。
    Flush,
    /// glInitNames・glLoadName・glPushName・glPopName。
    Name(NameOp),
    /// glPassThrough。
    PassThrough(f32),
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
    /// glMultMatrix。
    MultMatrix(Matrix),
    /// glTranslate の移動量。
    Translate([f32; 3]),
    /// glRotate の度と軸。
    Rotate([f32; 4]),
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
    /// glActiveTexture。
    ActiveTexture(u32),
    /// glMultiTexCoord (単位の語と座標)。
    MultiTexCoord(u32, [f32; 4]),
    /// glBlendEquation と glBlendEquationSeparate (色とアルファ)。
    BlendEquation(u32, u32),
    /// glBlendFuncSeparate (色の描く側と面の側、アルファの描く側と面の側)。
    BlendFuncSeparate([u32; 4]),
    /// glBlendColor。
    BlendColor([f32; 4]),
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
    /// glVertexAttrib (番号、値)。番号 0 は頂点も渡す。
    VertexAttrib(u32, [f32; 4]),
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

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod shape_tests;
