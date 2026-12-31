//! 画素を比べ、混ぜ、書く方法と、画像の画素の変え方の関数。

use sake_gl::command::calls;
use sake_gl::setters::{fragment, pixels};

use sake::win::api::{Api, api};

use super::view::view;

/// 画素の書き方の関数。
pub static APIS: [Api; 34] = [
    api!(Opengl32, "glAlphaFunc", narrow pure(view) fragment::alpha_func),
    api!(Opengl32, "glBlendFunc", narrow pure(view) calls::blend_func),
    api!(Opengl32, "glClearAccum", narrow pure(view) fragment::clear_accum),
    api!(Opengl32, "glClearColor", narrow pure(view) fragment::clear_color),
    api!(Opengl32, "glClearDepth", narrow pure(view) fragment::clear_depth),
    api!(Opengl32, "glClearIndex", narrow pure(view) fragment::clear_index),
    api!(Opengl32, "glClearStencil", narrow pure(view) fragment::clear_stencil),
    api!(Opengl32, "glColorMask", narrow pure(view) fragment::color_mask),
    api!(Opengl32, "glCullFace", narrow pure(view) fragment::cull_face),
    api!(Opengl32, "glDepthFunc", narrow pure(view) fragment::depth_func),
    api!(Opengl32, "glDepthMask", narrow pure(view) fragment::depth_mask),
    api!(Opengl32, "glDisable", narrow pure(view) fragment::disable),
    api!(Opengl32, "glDrawBuffer", narrow pure(view) fragment::draw_buffer),
    api!(Opengl32, "glEnable", narrow pure(view) fragment::enable),
    api!(Opengl32, "glFrontFace", narrow pure(view) fragment::front_face),
    api!(Opengl32, "glHint", narrow pure(view) fragment::hint),
    api!(Opengl32, "glIndexMask", narrow pure(view) fragment::index_mask),
    api!(Opengl32, "glLineStipple", narrow pure(view) fragment::line_stipple),
    api!(Opengl32, "glLineWidth", narrow pure(view) fragment::line_width),
    api!(Opengl32, "glLogicOp", narrow pure(view) fragment::logic_op),
    api!(Opengl32, "glPixelStoref", narrow pure(view) pixels::pixel_store_single),
    api!(Opengl32, "glPixelStorei", narrow pure(view) pixels::pixel_store_integer),
    api!(Opengl32, "glPixelTransferf", narrow pure(view) pixels::pixel_transfer_single),
    api!(Opengl32, "glPixelTransferi", narrow pure(view) pixels::pixel_transfer_integer),
    api!(Opengl32, "glPixelZoom", narrow pure(view) pixels::pixel_zoom),
    api!(Opengl32, "glPointSize", narrow pure(view) fragment::point_size),
    api!(Opengl32, "glPolygonMode", narrow pure(view) fragment::polygon_mode),
    api!(Opengl32, "glPolygonOffset", narrow pure(view) fragment::polygon_offset),
    api!(Opengl32, "glReadBuffer", narrow pure(view) fragment::read_buffer),
    api!(Opengl32, "glScissor", narrow pure(view) fragment::scissor),
    api!(Opengl32, "glShadeModel", narrow pure(view) fragment::shade_model),
    api!(Opengl32, "glStencilFunc", narrow pure(view) fragment::stencil_func),
    api!(Opengl32, "glStencilMask", narrow pure(view) fragment::stencil_mask),
    api!(Opengl32, "glStencilOp", narrow pure(view) fragment::stencil_op),
];
