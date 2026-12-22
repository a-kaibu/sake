//! 画素を比べ、混ぜ、書く方法と、画像の画素の変え方の関数。

use sake_gl::command::Command;
use sake_gl::component::Component;
use sake_gl::pixel::Amount;

use crate::win::api::{Api, api};

use super::commands::Do;

/// 画素の書き方の関数。
pub static APIS: [Api; 34] = [
    api!(Opengl32, "glAlphaFunc", Do(|(compare, reference): (u32, f32)| Command::AlphaFunc(compare, reference))),
    api!(Opengl32, "glBlendFunc", Do(|(source, dest): (u32, u32)| Command::BlendFunc(source, dest))),
    api!(Opengl32, "glClearAccum", Do(|(red, green, blue, alpha): (f32, f32, f32, f32)| Command::ClearAccum([red, green, blue, alpha]))),
    api!(Opengl32, "glClearColor", Do(|(red, green, blue, alpha): (f32, f32, f32, f32)| Command::ClearColor([red, green, blue, alpha]))),
    api!(Opengl32, "glClearDepth", Do(|[depth]: [f64; 1]| Command::ClearDepth(depth))),
    api!(Opengl32, "glClearIndex", Do(|(index,): (f32,)| Command::ClearIndex(index))),
    api!(Opengl32, "glClearStencil", Do(|(value,): (i32,)| Command::ClearStencil(value))),
    api!(Opengl32, "glColorMask", Do(|(red, green, blue, alpha): (u8, u8, u8, u8)| Command::ColorMask([red, green, blue, alpha]))),
    api!(Opengl32, "glCullFace", Do(|(face,): (u32,)| Command::CullFace(face))),
    api!(Opengl32, "glDepthFunc", Do(|(compare,): (u32,)| Command::DepthFunc(compare))),
    api!(Opengl32, "glDepthMask", Do(|(write,): (u8,)| Command::DepthMask(write))),
    api!(Opengl32, "glDisable", Do(|(cap,): (u32,)| Command::Enable(cap, false))),
    api!(Opengl32, "glDrawBuffer", Do(|(side,): (u32,)| Command::DrawBuffer(side))),
    api!(Opengl32, "glEnable", Do(|(cap,): (u32,)| Command::Enable(cap, true))),
    api!(Opengl32, "glFrontFace", Do(|(winding,): (u32,)| Command::FrontFace(winding))),
    api!(Opengl32, "glHint", Do(|(target, mode): (u32, u32)| Command::Hint(target, mode))),
    api!(Opengl32, "glIndexMask", Do(|(mask,): (u32,)| Command::IndexMask(mask))),
    api!(Opengl32, "glLineStipple", Do(|(factor, pattern): (i32, u16)| Command::LineStipple(factor, pattern))),
    api!(Opengl32, "glLineWidth", Do(|(width,): (f32,)| Command::LineWidth(width))),
    api!(Opengl32, "glLogicOp", Do(|(operation,): (u32,)| Command::LogicOp(operation))),
    api!(Opengl32, "glPixelStoref", Do(|(name, value): (u32, f32)| Command::PixelStore(name, Amount::single(value)))),
    api!(Opengl32, "glPixelStorei", Do(|(name, value): (u32, i32)| Command::PixelStore(name, Amount::integer(value)))),
    api!(Opengl32, "glPixelTransferf", Do(|(name, value): (u32, f32)| Command::PixelTransfer(name, value))),
    api!(Opengl32, "glPixelTransferi", Do(|(name, value): (u32, i32)| Command::PixelTransfer(name, value.number()))),
    api!(Opengl32, "glPixelZoom", Do(|(x, y): (f32, f32)| Command::PixelZoom([x, y]))),
    api!(Opengl32, "glPointSize", Do(|(size,): (f32,)| Command::PointSize(size))),
    api!(Opengl32, "glPolygonMode", Do(|(face, mode): (u32, u32)| Command::PolygonMode(face, mode))),
    api!(Opengl32, "glPolygonOffset", Do(|(factor, units): (f32, f32)| Command::PolygonOffset([factor, units]))),
    api!(Opengl32, "glReadBuffer", Do(|(side,): (u32,)| Command::ReadBuffer(side))),
    api!(Opengl32, "glScissor", Do(|(x, y, width, height): (i32, i32, i32, i32)| Command::Scissor([x, y, width, height]))),
    api!(Opengl32, "glShadeModel", Do(|(shade,): (u32,)| Command::ShadeModel(shade))),
    api!(Opengl32, "glStencilFunc", Do(|(compare, reference, mask): (u32, i32, u32)| Command::StencilFunc(compare, reference, mask))),
    api!(Opengl32, "glStencilMask", Do(|(mask,): (u32,)| Command::StencilMask(mask))),
    api!(Opengl32, "glStencilOp", Do(|(fail, depth_fail, pass): (u32, u32, u32)| Command::StencilOp([fail, depth_fail, pass]))),
];
