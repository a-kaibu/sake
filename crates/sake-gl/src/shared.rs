//! 文脈どうしが共にするもの (wglShareLists)。

use sake_save::Save;
use crate::list::Lists;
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
}
