//! 頂点の配列の関数 (glVertexPointer・glDrawArrays など)。要素は、呼び出したときにゲストのメモリから読み、値を渡す呼び出しに直す。

use sake_gl::array::{calls, draw};
use sake_gl::order::perform::Issue;

use sake::win::api::{Api, api};

use super::view::view;

/// 頂点の配列の関数。
pub static APIS: [Api; 15] = [
    api!(Opengl32, "glArrayElement", pure(view) draw::array_element),
    api!(Opengl32, "glColorPointer", pure(view) calls::color_pointer),
    api!(Opengl32, "glDisableClientState", pure(view) calls::disable_client_state),
    api!(Opengl32, "glDrawArrays", step(view) Issue<draw::DrawArrays>),
    api!(Opengl32, "glDrawElements", step(view) Issue<draw::DrawElements>),
    api!(Opengl32, "glEdgeFlagPointer", pure(view) calls::edge_flag_pointer),
    api!(Opengl32, "glEnableClientState", pure(view) calls::enable_client_state),
    api!(Opengl32, "glGetPointerv", pure(view) calls::get_pointerv),
    api!(Opengl32, "glIndexPointer", pure(view) calls::index_pointer),
    api!(Opengl32, "glInterleavedArrays", pure(view) calls::interleaved_arrays),
    api!(Opengl32, "glNormalPointer", pure(view) calls::normal_pointer),
    api!(Opengl32, "glPopClientAttrib", pure(view) calls::pop_client_attrib),
    api!(Opengl32, "glPushClientAttrib", pure(view) calls::push_client_attrib),
    api!(Opengl32, "glTexCoordPointer", pure(view) calls::tex_coord_pointer),
    api!(Opengl32, "glVertexPointer", pure(view) calls::vertex_pointer),
];
