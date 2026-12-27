//! ID3DXFont の作成と問い合わせ。
//!
//! 装置はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に仮想関数を呼ぶ。呼ぶ順と渡す値、記述と寸法は Windows 実機の
//! 記録 (guest/d3dxfont.golden) で確かめる。

pub mod creation;
pub mod desc;
pub mod operation;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;
use sake_save::Save;

use desc::Desc;

/// 一つの ID3DXFont。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Font {
    /// 装置。
    #[save(1)]
    pub device: u32,
    /// 参照の数。
    #[save(2)]
    pub references: u32,
    /// 作るときの記述。
    #[save(3)]
    pub desc: Desc,
    /// フォントを選んだメモリ DC (0 はまだ無い)。
    #[save(4)]
    pub dc: u32,
    /// GDI のフォント (0 はまだ無い)。
    #[save(5)]
    pub handle: u32,
}

/// 全ての ID3DXFont。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Fonts {
    /// オブジェクトの番地ごとのフォント。
    #[save(1)]
    pub each: BTreeMap<u32, Font>,
}

impl Fonts {
    /// 番地 `object` に作ったフォントを覚える。
    pub fn adopt(&mut self, object: u32, font: Font) {
        self.each.insert(object, font);
    }
}
