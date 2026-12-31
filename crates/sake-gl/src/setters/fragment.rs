//! 画素を比べ、混ぜ、書く方法と、画像の画素の変え方を置く関数。

use sake_winapi::args::{CharByte, GlBits, GlEnum, GlInt, SingleBits};
use sake_winapi::portable::DoubleBits;
use sake_winapi::step::{Answer, Halt};

use super::{byte, double, set, single};
use crate::command::Command;
use crate::component::Component;
use crate::pixel::Amount;
use crate::view::View;

/// `glAlphaFunc(func, ref)`。
///
/// # Errors
///
/// 無い。
pub fn alpha_func(state: View<'_>, (GlEnum(compare), reference): (GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::AlphaFunc(compare, single(reference)))
}

/// `glClearAccum(red, green, blue, alpha)`。
///
/// # Errors
///
/// 無い。
pub fn clear_accum(state: View<'_>, (red, green, blue, alpha): (SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::ClearAccum([red, green, blue, alpha].map(single)))
}

/// `glClearColor(red, green, blue, alpha)`。
///
/// # Errors
///
/// 無い。
pub fn clear_color(state: View<'_>, (red, green, blue, alpha): (SingleBits, SingleBits, SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::ClearColor([red, green, blue, alpha].map(single)))
}

/// `glClearDepth(depth)`。
///
/// # Errors
///
/// 無い。
pub fn clear_depth(state: View<'_>, (depth,): (DoubleBits,)) -> Result<Answer, Halt> {
    set(state, Command::ClearDepth(double(depth)))
}

/// `glClearIndex(c)`。
///
/// # Errors
///
/// 無い。
pub fn clear_index(state: View<'_>, (index,): (SingleBits,)) -> Result<Answer, Halt> {
    set(state, Command::ClearIndex(single(index)))
}

/// `glClearStencil(s)`。
///
/// # Errors
///
/// 無い。
pub fn clear_stencil(state: View<'_>, (GlInt(value),): (GlInt,)) -> Result<Answer, Halt> {
    set(state, Command::ClearStencil(value))
}

/// `glColorMask(red, green, blue, alpha)`。
///
/// # Errors
///
/// 無い。
pub fn color_mask(state: View<'_>, (red, green, blue, alpha): (CharByte, CharByte, CharByte, CharByte)) -> Result<Answer, Halt> {
    set(state, Command::ColorMask([red, green, blue, alpha].map(byte)))
}

/// `glCullFace(mode)`。
///
/// # Errors
///
/// 無い。
pub fn cull_face(state: View<'_>, (GlEnum(face),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::CullFace(face))
}

/// `glDepthFunc(func)`。
///
/// # Errors
///
/// 無い。
pub fn depth_func(state: View<'_>, (GlEnum(compare),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::DepthFunc(compare))
}

/// `glDepthMask(flag)`。
///
/// # Errors
///
/// 無い。
pub fn depth_mask(state: View<'_>, (write,): (CharByte,)) -> Result<Answer, Halt> {
    set(state, Command::DepthMask(byte(write)))
}

/// `glDisable(cap)`。
///
/// # Errors
///
/// 無い。
pub fn disable(state: View<'_>, (GlEnum(cap),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::Enable(cap, false))
}

/// `glDrawBuffer(mode)`。
///
/// # Errors
///
/// 無い。
pub fn draw_buffer(state: View<'_>, (GlEnum(side),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::DrawBuffer(side))
}

/// `glEnable(cap)`。
///
/// # Errors
///
/// 無い。
pub fn enable(state: View<'_>, (GlEnum(cap),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::Enable(cap, true))
}

/// `glFrontFace(mode)`。
///
/// # Errors
///
/// 無い。
pub fn front_face(state: View<'_>, (GlEnum(winding),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::FrontFace(winding))
}

/// `glHint(target, mode)`。
///
/// # Errors
///
/// 無い。
pub fn hint(state: View<'_>, (GlEnum(target), GlEnum(mode)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    set(state, Command::Hint(target, mode))
}

/// `glIndexMask(mask)`。
///
/// # Errors
///
/// 無い。
pub fn index_mask(state: View<'_>, (GlBits(mask),): (GlBits,)) -> Result<Answer, Halt> {
    set(state, Command::IndexMask(mask))
}

/// `glLineStipple(factor, pattern)`。
///
/// # Errors
///
/// 無い。
pub fn line_stipple(state: View<'_>, (GlInt(factor), GlBits(pattern)): (GlInt, GlBits)) -> Result<Answer, Halt> {
    let [low, high, ..] = pattern.to_le_bytes();
    set(state, Command::LineStipple(factor, u16::from_le_bytes([low, high])))
}

/// `glLineWidth(width)`。
///
/// # Errors
///
/// 無い。
pub fn line_width(state: View<'_>, (width,): (SingleBits,)) -> Result<Answer, Halt> {
    set(state, Command::LineWidth(single(width)))
}

/// `glLogicOp(opcode)`。
///
/// # Errors
///
/// 無い。
pub fn logic_op(state: View<'_>, (GlEnum(operation),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::LogicOp(operation))
}

/// `glPixelStoref(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_store_single(state: View<'_>, (GlEnum(name), value): (GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::PixelStore(name, Amount::single(single(value))))
}

/// `glPixelStorei(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_store_integer(state: View<'_>, (GlEnum(name), GlInt(value)): (GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::PixelStore(name, Amount::integer(value)))
}

/// `glPixelTransferf(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_transfer_single(state: View<'_>, (GlEnum(name), value): (GlEnum, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::PixelTransfer(name, single(value)))
}

/// `glPixelTransferi(pname, param)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_transfer_integer(state: View<'_>, (GlEnum(name), GlInt(value)): (GlEnum, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::PixelTransfer(name, value.number()))
}

/// `glPixelZoom(xfactor, yfactor)`。
///
/// # Errors
///
/// 無い。
pub fn pixel_zoom(state: View<'_>, (x, y): (SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::PixelZoom([x, y].map(single)))
}

/// `glPointSize(size)`。
///
/// # Errors
///
/// 無い。
pub fn point_size(state: View<'_>, (size,): (SingleBits,)) -> Result<Answer, Halt> {
    set(state, Command::PointSize(single(size)))
}

/// `glPolygonMode(face, mode)`。
///
/// # Errors
///
/// 無い。
pub fn polygon_mode(state: View<'_>, (GlEnum(face), GlEnum(mode)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    set(state, Command::PolygonMode(face, mode))
}

/// `glPolygonOffset(factor, units)`。
///
/// # Errors
///
/// 無い。
pub fn polygon_offset(state: View<'_>, (factor, units): (SingleBits, SingleBits)) -> Result<Answer, Halt> {
    set(state, Command::PolygonOffset([factor, units].map(single)))
}

/// `glReadBuffer(mode)`。
///
/// # Errors
///
/// 無い。
pub fn read_buffer(state: View<'_>, (GlEnum(side),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::ReadBuffer(side))
}

/// `glScissor(x, y, width, height)`。
///
/// # Errors
///
/// 無い。
pub fn scissor(state: View<'_>, (x, y, width, height): (GlInt, GlInt, GlInt, GlInt)) -> Result<Answer, Halt> {
    set(state, Command::Scissor([x, y, width, height].map(|GlInt(value)| value)))
}

/// `glShadeModel(mode)`。
///
/// # Errors
///
/// 無い。
pub fn shade_model(state: View<'_>, (GlEnum(shade),): (GlEnum,)) -> Result<Answer, Halt> {
    set(state, Command::ShadeModel(shade))
}

/// `glStencilFunc(func, ref, mask)`。
///
/// # Errors
///
/// 無い。
pub fn stencil_func(state: View<'_>, (GlEnum(compare), GlInt(reference), GlBits(mask)): (GlEnum, GlInt, GlBits)) -> Result<Answer, Halt> {
    set(state, Command::StencilFunc(compare, reference, mask))
}

/// `glStencilMask(mask)`。
///
/// # Errors
///
/// 無い。
pub fn stencil_mask(state: View<'_>, (GlBits(mask),): (GlBits,)) -> Result<Answer, Halt> {
    set(state, Command::StencilMask(mask))
}

/// `glStencilOp(fail, zfail, zpass)`。
///
/// # Errors
///
/// 無い。
pub fn stencil_op(state: View<'_>, (GlEnum(fail), GlEnum(depth_fail), GlEnum(pass)): (GlEnum, GlEnum, GlEnum)) -> Result<Answer, Halt> {
    set(state, Command::StencilOp([fail, depth_fail, pass]))
}
