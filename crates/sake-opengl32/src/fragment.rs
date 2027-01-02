//! 画素を比べ、混ぜ、書く方法と、画像の画素の変え方の関数。

use sake_gl::command::calls;
use sake_gl::setters::{fragment, pixels};

use sake::win::api::{Api, api};

use super::view::view;

/// 画素の書き方の関数。
pub static APIS: [Api; 34] = [
    api!(Opengl32, "glAlphaFunc", pure(view) fragment::alpha_func),
    api!(Opengl32, "glBlendFunc", pure(view) calls::blend_func),
    api!(Opengl32, "glClearAccum", pure(view) fragment::clear_accum),
    api!(Opengl32, "glClearColor", pure(view) fragment::clear_color),
    api!(Opengl32, "glClearDepth", pure(view) fragment::clear_depth),
    api!(Opengl32, "glClearIndex", pure(view) fragment::clear_index),
    api!(Opengl32, "glClearStencil", pure(view) fragment::clear_stencil),
    api!(Opengl32, "glColorMask", pure(view) fragment::color_mask),
    api!(Opengl32, "glCullFace", pure(view) fragment::cull_face),
    api!(Opengl32, "glDepthFunc", pure(view) fragment::depth_func),
    api!(Opengl32, "glDepthMask", pure(view) fragment::depth_mask),
    api!(Opengl32, "glDisable", pure(view) fragment::disable),
    api!(Opengl32, "glDrawBuffer", pure(view) fragment::draw_buffer),
    api!(Opengl32, "glEnable", pure(view) fragment::enable),
    api!(Opengl32, "glFrontFace", pure(view) fragment::front_face),
    api!(Opengl32, "glHint", pure(view) fragment::hint),
    api!(Opengl32, "glIndexMask", pure(view) fragment::index_mask),
    api!(Opengl32, "glLineStipple", pure(view) fragment::line_stipple),
    api!(Opengl32, "glLineWidth", pure(view) fragment::line_width),
    api!(Opengl32, "glLogicOp", pure(view) fragment::logic_op),
    api!(Opengl32, "glPixelStoref", pure(view) pixels::pixel_store_single),
    api!(Opengl32, "glPixelStorei", pure(view) pixels::pixel_store_integer),
    api!(Opengl32, "glPixelTransferf", pure(view) pixels::pixel_transfer_single),
    api!(Opengl32, "glPixelTransferi", pure(view) pixels::pixel_transfer_integer),
    api!(Opengl32, "glPixelZoom", pure(view) pixels::pixel_zoom),
    api!(Opengl32, "glPointSize", pure(view) fragment::point_size),
    api!(Opengl32, "glPolygonMode", pure(view) fragment::polygon_mode),
    api!(Opengl32, "glPolygonOffset", pure(view) fragment::polygon_offset),
    api!(Opengl32, "glReadBuffer", pure(view) fragment::read_buffer),
    api!(Opengl32, "glScissor", pure(view) fragment::scissor),
    api!(Opengl32, "glShadeModel", pure(view) fragment::shade_model),
    api!(Opengl32, "glStencilFunc", pure(view) fragment::stencil_func),
    api!(Opengl32, "glStencilMask", pure(view) fragment::stencil_mask),
    api!(Opengl32, "glStencilOp", pure(view) fragment::stencil_op),
];
