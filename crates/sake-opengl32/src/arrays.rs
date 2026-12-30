//! 頂点の配列の関数 (glVertexPointer・glDrawArrays など)。要素は、呼び出したときにゲストのメモリから読み、値を渡す呼び出しに直す。

use sake_gl::array::{calls, draw};
use sake_gl::order::perform::Issue;

use sake::win::api::{Api, api};

use super::view::view;

/// 頂点の配列の関数。
pub static APIS: [Api; 15] = [
    api!(Opengl32, "glArrayElement", narrow pure(view) draw::array_element),
    api!(Opengl32, "glColorPointer", narrow pure(view) calls::color_pointer),
    api!(Opengl32, "glDisableClientState", narrow pure(view) calls::disable_client_state),
    api!(Opengl32, "glDrawArrays", narrow step(view) Issue<draw::DrawArrays>),
    api!(Opengl32, "glDrawElements", narrow step(view) Issue<draw::DrawElements>),
    api!(Opengl32, "glEdgeFlagPointer", narrow pure(view) calls::edge_flag_pointer),
    api!(Opengl32, "glEnableClientState", narrow pure(view) calls::enable_client_state),
    api!(Opengl32, "glGetPointerv", narrow pure(view) calls::get_pointerv),
    api!(Opengl32, "glIndexPointer", narrow pure(view) calls::index_pointer),
    api!(Opengl32, "glInterleavedArrays", narrow pure(view) calls::interleaved_arrays),
    api!(Opengl32, "glNormalPointer", narrow pure(view) calls::normal_pointer),
    api!(Opengl32, "glPopClientAttrib", narrow pure(view) calls::pop_client_attrib),
    api!(Opengl32, "glPushClientAttrib", narrow pure(view) calls::push_client_attrib),
    api!(Opengl32, "glTexCoordPointer", narrow pure(view) calls::tex_coord_pointer),
    api!(Opengl32, "glVertexPointer", narrow pure(view) calls::vertex_pointer),
];
