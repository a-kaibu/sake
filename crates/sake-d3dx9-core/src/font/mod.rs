//! ID3DXFont の作成と問い合わせ。
//!
//! 装置はゲストの書いたオブジェクトかもしれないので、Windows と同じ順に仮想関数を呼ぶ。呼ぶ順と渡す値、記述と寸法は Windows 実機の
//! 記録 (guest/d3dxfont.golden) で確かめる。

pub mod atlas;
pub mod creation;
pub mod desc;
pub mod glyph;
pub mod joined;
pub mod operation;
pub mod text;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;
use sake_save::Save;

use atlas::Atlas;
use desc::Desc;

/// 一つの ID3DXFont。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Font {
    /// 装置。
    pub device: u32,
    /// 参照の数。
    pub references: u32,
    /// 作るときの記述。
    pub desc: Desc,
    /// フォントを選んだメモリ DC (0 はまだ無い)。
    pub dc: u32,
    /// GDI のフォント (0 はまだ無い)。
    pub handle: u32,
    /// 読み込んだ字。
    pub atlas: Atlas,
    /// スプライトを渡さない DrawText の使う自分のスプライト (0 はまだ無い)。
    pub sprite: u32,
}

/// GDI のフォントと、選んだ DC。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// メモリ DC。
    pub dc: u32,
    /// GDI のフォント。
    pub handle: u32,
}

impl Font {
    /// GDI のフォントと DC。
    #[must_use]
    pub const fn held(&self) -> Held {
        Held { dc: self.dc, handle: self.handle }
    }
}

/// 全ての ID3DXFont。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Fonts {
    /// オブジェクトの番地ごとのフォント。
    pub each: BTreeMap<u32, Font>,
}

impl Fonts {
    /// 番地 `object` に作ったフォントを覚える。
    pub fn adopt(&mut self, object: u32, font: Font) {
        self.each.insert(object, font);
    }
}
