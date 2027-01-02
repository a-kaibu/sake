//! 選択とフィードバックの描き方の関数 (glSelectBuffer・glFeedbackBuffer・glRenderMode と名前の積み場)。

use sake_gl::feedback::calls as feedback;
use sake_gl::select::calls;
use sake_gl::setters::transform;

use sake::win::api::{Api, api};

use super::view::view;

/// 選択とフィードバックの関数。
pub static APIS: [Api; 8] = [
    api!(Opengl32, "glFeedbackBuffer", pure(view) feedback::feedback_buffer),
    api!(Opengl32, "glInitNames", pure(view) transform::init_names),
    api!(Opengl32, "glLoadName", pure(view) transform::load_name),
    api!(Opengl32, "glPassThrough", pure(view) transform::pass_through),
    api!(Opengl32, "glPopName", pure(view) transform::pop_name),
    api!(Opengl32, "glPushName", pure(view) transform::push_name),
    api!(Opengl32, "glRenderMode", pure(view) calls::render_mode),
    api!(Opengl32, "glSelectBuffer", pure(view) calls::select_buffer),
];
