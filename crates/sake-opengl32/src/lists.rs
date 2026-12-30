//! 表示リストの関数 (glNewList・glCallList など)。

use sake_gl::list::call::CallLists;
use sake_gl::list::calls;
use sake_gl::order::Order;
use sake_gl::order::perform::Issue;

use sake::win::api::{Api, api};
use sake::win::args::GlEnum;

use super::commands::Do;
use super::view::view;

/// 表示リストの関数。
pub static APIS: [Api; 8] = [
    api!(Opengl32, "glCallList", Do(|(GlEnum(name),): (GlEnum,)| Order::Call(name))),
    api!(Opengl32, "glCallLists", narrow step(view) Issue<CallLists>),
    api!(Opengl32, "glDeleteLists", narrow pure(view) calls::delete_lists),
    api!(Opengl32, "glEndList", narrow pure(view) calls::end_list),
    api!(Opengl32, "glGenLists", narrow pure(view) calls::gen_lists),
    api!(Opengl32, "glIsList", narrow pure(view) calls::is_list),
    api!(Opengl32, "glListBase", Do(|(GlEnum(base),): (GlEnum,)| Order::ListBase(base))),
    api!(Opengl32, "glNewList", narrow pure(view) calls::new_list),
];
