//! 表示リストの関数 (glNewList・glCallList など)。

use sake_gl::list::call::CallLists;
use sake_gl::list::calls;
use sake_gl::order::paint;
use sake_gl::order::perform::Issue;

use sake::win::api::{Api, api};

use super::view::view;

/// 表示リストの関数。
pub static APIS: [Api; 8] = [
    api!(Opengl32, "glCallList", step(view) Issue<paint::CallList>),
    api!(Opengl32, "glCallLists", step(view) Issue<CallLists>),
    api!(Opengl32, "glDeleteLists", pure(view) calls::delete_lists),
    api!(Opengl32, "glEndList", pure(view) calls::end_list),
    api!(Opengl32, "glGenLists", pure(view) calls::gen_lists),
    api!(Opengl32, "glIsList", pure(view) calls::is_list),
    api!(Opengl32, "glListBase", step(view) Issue<paint::ListBase>),
    api!(Opengl32, "glNewList", pure(view) calls::new_list),
];
