//! 画素を比べ、混ぜ、書く方法と、画像の画素の変え方の関数。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::pixel::Amount;

use sake::end::End;
use sake::run::OpenGl;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::args::{GlBits, GlEnum, GlInt};
use sake::win::args::Scalar;

use super::commands::Do;
use super::orders::submit;
use super::Opengl32;

/// 画素の書き方の関数。
pub static APIS: [Api; 34] = [
    api!(Opengl32, "glAlphaFunc", Do(|(compare, reference): (GlEnum, f32)| Command::AlphaFunc(compare.0, reference))),
    api!(Opengl32, "glBlendFunc", gl_blend_func),
    api!(Opengl32, "glClearAccum", Do(Command::ClearAccum)),
    api!(Opengl32, "glClearColor", Do(Command::ClearColor)),
    api!(Opengl32, "glClearDepth", Do(|[depth]: [f64; 1]| Command::ClearDepth(depth))),
    api!(Opengl32, "glClearIndex", Do(|[index]: [f32; 1]| Command::ClearIndex(index))),
    api!(Opengl32, "glClearStencil", Do(|[value]: [i32; 1]| Command::ClearStencil(value))),
    api!(Opengl32, "glColorMask", Do(Command::ColorMask)),
    api!(Opengl32, "glCullFace", Do(|(face,): (GlEnum,)| Command::CullFace(face.0))),
    api!(Opengl32, "glDepthFunc", Do(|(compare,): (GlEnum,)| Command::DepthFunc(compare.0))),
    api!(Opengl32, "glDepthMask", Do(|[write]: [u8; 1]| Command::DepthMask(write))),
    api!(Opengl32, "glDisable", Do(|(cap,): (GlEnum,)| Command::Enable(cap.0, false))),
    api!(Opengl32, "glDrawBuffer", Do(|(side,): (GlEnum,)| Command::DrawBuffer(side.0))),
    api!(Opengl32, "glEnable", Do(|(cap,): (GlEnum,)| Command::Enable(cap.0, true))),
    api!(Opengl32, "glFrontFace", Do(|(winding,): (GlEnum,)| Command::FrontFace(winding.0))),
    api!(Opengl32, "glHint", Do(|(target, mode): (GlEnum, GlEnum)| Command::Hint(target.0, mode.0))),
    api!(Opengl32, "glIndexMask", Do(|(mask,): (GlBits,)| Command::IndexMask(mask.0))),
    api!(Opengl32, "glLineStipple", Do(|(factor, pattern): (GlInt, GlBits)| Command::LineStipple(factor.0, u16::from_scalar(pattern.0)))),
    api!(Opengl32, "glLineWidth", Do(|[width]: [f32; 1]| Command::LineWidth(width))),
    api!(Opengl32, "glLogicOp", Do(|(operation,): (GlEnum,)| Command::LogicOp(operation.0))),
    api!(Opengl32, "glPixelStoref", Do(|(name, value): (GlEnum, f32)| Command::PixelStore(name.0, Amount::single(value)))),
    api!(Opengl32, "glPixelStorei", Do(|(name, value): (GlEnum, GlInt)| Command::PixelStore(name.0, Amount::integer(value.0)))),
    api!(Opengl32, "glPixelTransferf", Do(|(name, value): (GlEnum, f32)| Command::PixelTransfer(name.0, value))),
    api!(Opengl32, "glPixelTransferi", Do(|(name, value): (GlEnum, GlInt)| Command::PixelTransfer(name.0, value.0.number()))),
    api!(Opengl32, "glPixelZoom", Do(Command::PixelZoom)),
    api!(Opengl32, "glPointSize", Do(|[size]: [f32; 1]| Command::PointSize(size))),
    api!(Opengl32, "glPolygonMode", Do(|(face, mode): (GlEnum, GlEnum)| Command::PolygonMode(face.0, mode.0))),
    api!(Opengl32, "glPolygonOffset", Do(Command::PolygonOffset)),
    api!(Opengl32, "glReadBuffer", Do(|(side,): (GlEnum,)| Command::ReadBuffer(side.0))),
    api!(Opengl32, "glScissor", Do(Command::Scissor)),
    api!(Opengl32, "glShadeModel", Do(|(shade,): (GlEnum,)| Command::ShadeModel(shade.0))),
    api!(Opengl32, "glStencilFunc", Do(|(compare, reference, mask): (GlEnum, GlInt, GlBits)| Command::StencilFunc(compare.0, reference.0, mask.0))),
    api!(Opengl32, "glStencilMask", Do(|(mask,): (GlBits,)| Command::StencilMask(mask.0))),
    api!(Opengl32, "glStencilOp", Do(|(fail, depth_fail, pass): (GlEnum, GlEnum, GlEnum)| Command::StencilOp([fail.0, depth_fail.0, pass.0]))),
];

/// glBlendFunc。ドライバーのある機械の OpenGL は、両側で色の係数と定数の色の係数も使える。
///
/// # 契約
/// - 後: 係数を覚える。GDI Generic が知らない係数は GL_INVALID_ENUM @test(sake::guests gl2blend::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 呼び出しを列に足す
#[flux_rs::spec(fn(&mut Ctx<Opengl32>, (GlEnum, GlEnum)) -> Result<Reply, End>)]
fn gl_blend_func(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(source), GlEnum(dest)): (GlEnum, GlEnum)) -> Result<Reply, End> {
    let command = match ctx.core().opengl {
        OpenGl::Generic => Command::BlendFunc(source, dest),
        OpenGl::Driver => Command::BlendFuncSeparate([source, dest, source, dest]),
    };
    submit(ctx, command.into())
}
