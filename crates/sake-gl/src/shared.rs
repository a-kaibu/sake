//! 文脈どうしが共にするもの (wglShareLists)。

use crate::buffer::Buffers;
use crate::framebuffer::renderbuffer::Renderbuffers;
use sake_save::Save;
use crate::list::Lists;
use crate::shader::Shaders;
use crate::texture::library::Library;

/// 共にするもの。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct Shared {
    /// 名前の付いたテクスチャ。
    pub textures: Library,
    /// 表示リスト。
    pub lists: Lists,
    /// バッファ オブジェクト。
    pub buffers: Buffers,
    /// レンダーバッファー。
    pub renderbuffers: Renderbuffers,
    /// シェーダーとプログラム。
    pub shaders: Shaders,
}
