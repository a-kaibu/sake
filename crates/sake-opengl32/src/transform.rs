//! 行列・窓・切り取る面・状態の積み場と、図形の始めの関数。

use sake_gl::command::calls;
use sake_gl::setters::transform;

use sake::win::api::{Api, api};

use super::view::view;

/// 行列と窓の関数。
pub static APIS: [Api; 24] = [
    api!(Opengl32, "glBegin", narrow pure(view) transform::begin),
    api!(Opengl32, "glClipPlane", narrow pure(view) calls::clip_plane),
    api!(Opengl32, "glDepthRange", narrow pure(view) transform::depth_range),
    api!(Opengl32, "glFinish", narrow pure(view) transform::flush),
    api!(Opengl32, "glFlush", narrow pure(view) transform::flush),
    api!(Opengl32, "glFrustum", narrow pure(view) transform::frustum),
    api!(Opengl32, "glLoadIdentity", narrow pure(view) transform::load_identity),
    api!(Opengl32, "glLoadMatrixd", narrow pure(view) transform::load_matrix::<f64>),
    api!(Opengl32, "glLoadMatrixf", narrow pure(view) transform::load_matrix::<f32>),
    api!(Opengl32, "glMatrixMode", narrow pure(view) transform::matrix_mode),
    api!(Opengl32, "glMultMatrixd", narrow pure(view) transform::mult_matrix::<f64>),
    api!(Opengl32, "glMultMatrixf", narrow pure(view) transform::mult_matrix::<f32>),
    api!(Opengl32, "glOrtho", narrow pure(view) transform::ortho),
    api!(Opengl32, "glPopAttrib", narrow pure(view) transform::pop_attrib),
    api!(Opengl32, "glPopMatrix", narrow pure(view) transform::pop_matrix),
    api!(Opengl32, "glPushAttrib", narrow pure(view) transform::push_attrib),
    api!(Opengl32, "glPushMatrix", narrow pure(view) transform::push_matrix),
    api!(Opengl32, "glRotated", narrow pure(view) transform::rotate_double),
    api!(Opengl32, "glRotatef", narrow pure(view) transform::rotate_single),
    api!(Opengl32, "glScaled", narrow pure(view) transform::scale_double),
    api!(Opengl32, "glScalef", narrow pure(view) transform::scale_single),
    api!(Opengl32, "glTranslated", narrow pure(view) transform::translate_double),
    api!(Opengl32, "glTranslatef", narrow pure(view) transform::translate_single),
    api!(Opengl32, "glViewport", narrow pure(view) transform::viewport),
];
