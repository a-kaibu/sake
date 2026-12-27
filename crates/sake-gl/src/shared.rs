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
    #[save(1)]
    pub textures: Library,
    /// 表示リスト。
    #[save(2, absent = Lists::default())]
    pub lists: Lists,
    /// バッファ オブジェクト。
    #[save(3, absent = Buffers::default())]
    pub buffers: Buffers,
    /// レンダーバッファー。
    #[save(4, absent = Renderbuffers::default())]
    pub renderbuffers: Renderbuffers,
    /// シェーダーとプログラム。
    #[save(5, absent = Box::default())]
    pub shaders: Box<Shaders>,
}
