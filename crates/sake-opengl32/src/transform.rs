//! 行列・窓・切り取る面・状態の積み場と、図形の始めの関数。

use sake_gl::command::calls;
use sake_gl::setters::transform;

use sake::win::api::{Api, api};

use super::view::view;

/// 行列と窓の関数。
pub static APIS: [Api; 24] = [
    api!(Opengl32, "glBegin", pure(view) transform::begin),
    api!(Opengl32, "glClipPlane", pure(view) calls::clip_plane),
    api!(Opengl32, "glDepthRange", pure(view) transform::depth_range),
    api!(Opengl32, "glFinish", pure(view) transform::flush),
    api!(Opengl32, "glFlush", pure(view) transform::flush),
    api!(Opengl32, "glFrustum", pure(view) transform::frustum),
    api!(Opengl32, "glLoadIdentity", pure(view) transform::load_identity),
    api!(Opengl32, "glLoadMatrixd", pure(view) transform::load_matrix::<f64>),
    api!(Opengl32, "glLoadMatrixf", pure(view) transform::load_matrix::<f32>),
    api!(Opengl32, "glMatrixMode", pure(view) transform::matrix_mode),
    api!(Opengl32, "glMultMatrixd", pure(view) transform::mult_matrix::<f64>),
    api!(Opengl32, "glMultMatrixf", pure(view) transform::mult_matrix::<f32>),
    api!(Opengl32, "glOrtho", pure(view) transform::ortho),
    api!(Opengl32, "glPopAttrib", pure(view) transform::pop_attrib),
    api!(Opengl32, "glPopMatrix", pure(view) transform::pop_matrix),
    api!(Opengl32, "glPushAttrib", pure(view) transform::push_attrib),
    api!(Opengl32, "glPushMatrix", pure(view) transform::push_matrix),
    api!(Opengl32, "glRotated", pure(view) transform::rotate_double),
    api!(Opengl32, "glRotatef", pure(view) transform::rotate_single),
    api!(Opengl32, "glScaled", pure(view) transform::scale_double),
    api!(Opengl32, "glScalef", pure(view) transform::scale_single),
    api!(Opengl32, "glTranslated", pure(view) transform::translate_double),
    api!(Opengl32, "glTranslatef", pure(view) transform::translate_single),
    api!(Opengl32, "glViewport", pure(view) transform::viewport),
];
