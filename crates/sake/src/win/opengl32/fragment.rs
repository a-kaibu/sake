//! 画素を比べ、混ぜ、書く方法と、画像の画素の変え方の関数。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::pixel::Amount;

use crate::win::api::{Api, api};
use crate::win::args::{GlBits, GlEnum, GlInt};
use crate::win::ctx::FromArg;

use super::commands::Do;

/// 画素の書き方の関数。
pub static APIS: [Api; 34] = [
    api!(Opengl32, "glAlphaFunc", typed Do(|(compare, reference): (GlEnum, f32)| Command::AlphaFunc(compare.0, reference))),
    api!(Opengl32, "glBlendFunc", typed Do(|(source, dest): (GlEnum, GlEnum)| Command::BlendFunc(source.0, dest.0))),
    api!(Opengl32, "glClearAccum", typed Do(Command::ClearAccum)),
    api!(Opengl32, "glClearColor", typed Do(Command::ClearColor)),
    api!(Opengl32, "glClearDepth", typed Do(|[depth]: [f64; 1]| Command::ClearDepth(depth))),
    api!(Opengl32, "glClearIndex", typed Do(|[index]: [f32; 1]| Command::ClearIndex(index))),
    api!(Opengl32, "glClearStencil", typed Do(|[value]: [i32; 1]| Command::ClearStencil(value))),
    api!(Opengl32, "glColorMask", typed Do(Command::ColorMask)),
    api!(Opengl32, "glCullFace", typed Do(|(face,): (GlEnum,)| Command::CullFace(face.0))),
    api!(Opengl32, "glDepthFunc", typed Do(|(compare,): (GlEnum,)| Command::DepthFunc(compare.0))),
    api!(Opengl32, "glDepthMask", typed Do(|[write]: [u8; 1]| Command::DepthMask(write))),
    api!(Opengl32, "glDisable", typed Do(|(cap,): (GlEnum,)| Command::Enable(cap.0, false))),
    api!(Opengl32, "glDrawBuffer", typed Do(|(side,): (GlEnum,)| Command::DrawBuffer(side.0))),
    api!(Opengl32, "glEnable", typed Do(|(cap,): (GlEnum,)| Command::Enable(cap.0, true))),
    api!(Opengl32, "glFrontFace", typed Do(|(winding,): (GlEnum,)| Command::FrontFace(winding.0))),
    api!(Opengl32, "glHint", typed Do(|(target, mode): (GlEnum, GlEnum)| Command::Hint(target.0, mode.0))),
    api!(Opengl32, "glIndexMask", typed Do(|(mask,): (GlBits,)| Command::IndexMask(mask.0))),
    api!(Opengl32, "glLineStipple", typed Do(|(factor, pattern): (GlInt, GlBits)| Command::LineStipple(factor.0.cast_signed(), u16::from_arg(pattern.0)))),
    api!(Opengl32, "glLineWidth", typed Do(|[width]: [f32; 1]| Command::LineWidth(width))),
    api!(Opengl32, "glLogicOp", typed Do(|(operation,): (GlEnum,)| Command::LogicOp(operation.0))),
    api!(Opengl32, "glPixelStoref", typed Do(|(name, value): (GlEnum, f32)| Command::PixelStore(name.0, Amount::single(value)))),
    api!(Opengl32, "glPixelStorei", typed Do(|(name, value): (GlEnum, GlInt)| Command::PixelStore(name.0, Amount::integer(value.0.cast_signed())))),
    api!(Opengl32, "glPixelTransferf", typed Do(|(name, value): (GlEnum, f32)| Command::PixelTransfer(name.0, value))),
    api!(Opengl32, "glPixelTransferi", typed Do(|(name, value): (GlEnum, GlInt)| Command::PixelTransfer(name.0, value.0.cast_signed().number()))),
    api!(Opengl32, "glPixelZoom", typed Do(Command::PixelZoom)),
    api!(Opengl32, "glPointSize", typed Do(|[size]: [f32; 1]| Command::PointSize(size))),
    api!(Opengl32, "glPolygonMode", typed Do(|(face, mode): (GlEnum, GlEnum)| Command::PolygonMode(face.0, mode.0))),
    api!(Opengl32, "glPolygonOffset", typed Do(Command::PolygonOffset)),
    api!(Opengl32, "glReadBuffer", typed Do(|(side,): (GlEnum,)| Command::ReadBuffer(side.0))),
    api!(Opengl32, "glScissor", typed Do(Command::Scissor)),
    api!(Opengl32, "glShadeModel", typed Do(|(shade,): (GlEnum,)| Command::ShadeModel(shade.0))),
    api!(Opengl32, "glStencilFunc", typed Do(|(compare, reference, mask): (GlEnum, GlInt, GlBits)| Command::StencilFunc(compare.0, reference.0.cast_signed(), mask.0))),
    api!(Opengl32, "glStencilMask", typed Do(|(mask,): (GlBits,)| Command::StencilMask(mask.0))),
    api!(Opengl32, "glStencilOp", typed Do(|(fail, depth_fail, pass): (GlEnum, GlEnum, GlEnum)| Command::StencilOp([fail.0, depth_fail.0, pass.0]))),
];
