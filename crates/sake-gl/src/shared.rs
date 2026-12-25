//! 文脈どうしが共にするもの (wglShareLists)。

use sake_save::Save;
use crate::texture::library::Library;

/// 共にするもの。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct Shared {
    /// 名前の付いたテクスチャ。
    #[save(1)]
    pub textures: Library,
}
