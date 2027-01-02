//! 選択の描き方の関数 (glSelectBuffer・glRenderMode と名前の積み場)。

use sake_gl::select::calls;
use sake_gl::setters::transform;

use sake::win::api::{Api, api};

use super::view::view;

/// 選択の関数。
pub static APIS: [Api; 6] = [
    api!(Opengl32, "glInitNames", pure(view) transform::init_names),
    api!(Opengl32, "glLoadName", pure(view) transform::load_name),
    api!(Opengl32, "glPopName", pure(view) transform::pop_name),
    api!(Opengl32, "glPushName", pure(view) transform::push_name),
    api!(Opengl32, "glRenderMode", pure(view) calls::render_mode),
    api!(Opengl32, "glSelectBuffer", pure(view) calls::select_buffer),
];
