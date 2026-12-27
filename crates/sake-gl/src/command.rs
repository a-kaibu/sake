//! 文脈の状態を変える呼び出し。引数はゲストの渡した語と数のまま持ち、確かめるのは [`Context::run`] が行うとき
//! (リストに記録した呼び出しは、記録したときでなく呼んだときに誤りになるため)。
//! 規則は kikizake の opengl の goldens (Windows 実機)。

use sake_geom::Size;
use sake_geom::Point;
use crate::query::Ask;
use sake_save::Save;
use crate::context::Context;
use crate::enable::{Cap, Mask};
use crate::error::GlError;
use crate::fog::FogScalar;
use crate::format::STENCIL_BITS;
use crate::light::{Glow, LightScalar, MaterialValue, Shininess, Tracked};
use crate::matrix::{Matrix, Planes};
use crate::blending::{Equation, Weights};
use crate::state::{FIRST_COORDS, TEXTURE0, UNITS};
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
    #[save(1)]
    Begin(#[save(1)] u32),
    /// glVertex。
    #[save(2)]
    Vertex(#[save(1)] [f32; 4]),
    /// glFlush・glFinish。
    #[save(3)]
    Flush,
    /// glEnable・glDisable。
    #[save(4)]
    Enable(#[save(1)] u32, #[save(2)] bool),
    /// glHint。
    #[save(5)]
    Hint(#[save(1)] u32, #[save(2)] u32),
    /// glMatrixMode。
    #[save(6)]
    MatrixMode(#[save(1)] u32),
    /// glLoadIdentity。
    #[save(7)]
    LoadIdentity,
    /// glLoadMatrix・glLoadIdentity。
    #[save(8)]
    LoadMatrix(#[save(1)] Matrix),
    /// glMultMatrix・glTranslate・glRotate。
    #[save(9)]
    MultMatrix(#[save(1)] Matrix),
    /// glScale。
    #[save(10)]
    Scale(#[save(1)] [f32; 3]),
    /// glOrtho。
    #[save(11)]
    Ortho(#[save(1)] Planes),
    /// glFrustum。
    #[save(12)]
    Frustum(#[save(1)] Planes),
    /// glPushMatrix。
    #[save(13)]
    PushMatrix,
    /// glPopMatrix。
    #[save(14)]
    PopMatrix,
    /// glViewport。
    #[save(15)]
    Viewport(#[save(1)] [i32; 4]),
    /// glScissor。
    #[save(16)]
    Scissor(#[save(1)] [i32; 4]),
    /// glDepthRange。
    #[save(17)]
    DepthRange(#[save(1)] [f64; 2]),
    /// glCullFace。
    #[save(18)]
    CullFace(#[save(1)] u32),
    /// glFrontFace。
    #[save(19)]
    FrontFace(#[save(1)] u32),
    /// glPolygonMode。
    #[save(20)]
    PolygonMode(#[save(1)] u32, #[save(2)] u32),
    /// glPolygonOffset。
    #[save(21)]
    PolygonOffset(#[save(1)] [f32; 2]),
    /// glLineWidth。
    #[save(22)]
    LineWidth(#[save(1)] f32),
    /// glLineStipple。
    #[save(23)]
    LineStipple(#[save(1)] i32, #[save(2)] u16),
    /// glPointSize。
    #[save(24)]
    PointSize(#[save(1)] f32),
    /// glShadeModel。
    #[save(25)]
    ShadeModel(#[save(1)] u32),
    /// glAlphaFunc。
    #[save(26)]
    AlphaFunc(#[save(1)] u32, #[save(2)] f32),
    /// glBlendFunc。
    #[save(27)]
    BlendFunc(#[save(1)] u32, #[save(2)] u32),
    /// glActiveTexture。
    #[save(66)]
    ActiveTexture(#[save(1)] u32),
    /// glMultiTexCoord (単位の語と座標)。
    #[save(67)]
    MultiTexCoord(#[save(1)] u32, #[save(2)] [f32; 4]),
    /// glBlendEquation と glBlendEquationSeparate (色とアルファ)。
    #[save(63)]
    BlendEquation(#[save(1)] u32, #[save(2)] u32),
    /// glBlendFuncSeparate (色の描く側と面の側、アルファの描く側と面の側)。
    #[save(64)]
    BlendFuncSeparate(#[save(1)] [u32; 4]),
    /// glBlendColor。
    #[save(65)]
    BlendColor(#[save(1)] [f32; 4]),
    /// glLogicOp。
    #[save(28)]
    LogicOp(#[save(1)] u32),
    /// glColorMask。
    #[save(29)]
    ColorMask(#[save(1)] [u8; 4]),
    /// glIndexMask。
    #[save(30)]
    IndexMask(#[save(1)] u32),
    /// glClearColor。
    #[save(31)]
    ClearColor(#[save(1)] [f32; 4]),
    /// glClearIndex。
    #[save(32)]
    ClearIndex(#[save(1)] f32),
    /// glClearDepth。
    #[save(33)]
    ClearDepth(#[save(1)] f64),
    /// glClearStencil。
    #[save(34)]
    ClearStencil(#[save(1)] i32),
    /// glClearAccum。
    #[save(35)]
    ClearAccum(#[save(1)] [f32; 4]),
    /// glDepthFunc。
    #[save(36)]
    DepthFunc(#[save(1)] u32),
    /// glDepthMask。
    #[save(37)]
    DepthMask(#[save(1)] u8),
    /// glStencilFunc。
    #[save(38)]
    StencilFunc(#[save(1)] u32, #[save(2)] i32, #[save(3)] u32),
    /// glStencilOp。
    #[save(39)]
    StencilOp(#[save(1)] [u32; 3]),
    /// glStencilMask。
    #[save(40)]
    StencilMask(#[save(1)] u32),
    /// glColor。
    #[save(41)]
    Color(#[save(1)] [f32; 4]),
    /// glTexCoord。
    #[save(42)]
    TexCoord(#[save(1)] [f32; 4]),
    /// glNormal。
    #[save(43)]
    Normal(#[save(1)] [f32; 3]),
    /// glIndex。
    #[save(44)]
    Index(#[save(1)] f32),
    /// glEdgeFlag。
    #[save(45)]
    Edge(#[save(1)] u8),
    /// glLight (光、名前、値)。
    #[save(46)]
    Light(#[save(1)] u32, #[save(2)] u32, #[save(3)] Given),
    /// glLightModel (名前、値)。
    #[save(47)]
    LightModel(#[save(1)] u32, #[save(2)] Given),
    /// glMaterial (面、名前、値)。
    #[save(48)]
    Material(#[save(1)] u32, #[save(2)] u32, #[save(3)] Given),
    /// glColorMaterial (面、色)。
    #[save(49)]
    ColorMaterial(#[save(1)] u32, #[save(2)] u32),
    /// glFog (名前、値)。
    #[save(50)]
    Fog(#[save(1)] u32, #[save(2)] Given),
    /// glPixelStore (名前、整数にした値)。
    #[save(51)]
    PixelStore(#[save(1)] u32, #[save(2)] Amount),
    /// glPixelTransfer (名前、値)。
    #[save(52)]
    PixelTransfer(#[save(1)] u32, #[save(2)] f32),
    /// glClipPlane (面、式の四つの係数)。
    #[save(53)]
    ClipPlane(#[save(1)] u32, #[save(2)] [f64; 4]),
    /// glDrawBuffer。
    #[save(54)]
    DrawBuffer(#[save(1)] u32),
    /// glReadBuffer。
    #[save(55)]
    ReadBuffer(#[save(1)] u32),
    /// glPixelZoom。
    #[save(56)]
    PixelZoom(#[save(1)] [f32; 2]),
    /// glBindTexture (種類、名前)。
    #[save(57)]
    BindTexture(#[save(1)] u32, #[save(2)] u32),
    /// glTexParameter (種類、名前、値)。
    #[save(58)]
    TexParameter(#[save(1)] u32, #[save(2)] u32, #[save(3)] Given),
    /// glTexEnv (先、名前、値)。
    #[save(59)]
    TexEnv(#[save(1)] u32, #[save(2)] u32, #[save(3)] Given),
    /// glTexGen (座標、名前、値)。
    #[save(60)]
    TexGen(#[save(1)] u32, #[save(2)] u32, #[save(3)] Given),
    /// glPushAttrib。
    #[save(61)]
    PushAttrib(#[save(1)] u32),
    /// glPopAttrib。
    #[save(62)]
    PopAttrib,
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod shape_tests;
