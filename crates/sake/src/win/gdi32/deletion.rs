//! GDI のオブジェクトを消すときの答え (DeleteObject・DeleteColorSpace)。

#[cfg(kani)]
mod proofs;

use super::{Gdi, Hgdi, Life, Object};
use crate::win::cases::Gdi32Case;

/// オブジェクトを消すときにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Deletion {
    /// 標準のオブジェクト: 残して TRUE。
    Untouched,
    /// 無いか、もう消したか、DC に選んだ色空間: 何もせずに FALSE。
    Missing,
    /// 消したものとしてハンドルを残して TRUE。
    Keep,
    /// 表から消して TRUE。
    Remove,
    /// Windows で測っていない。
    Refuse(Gdi32Case),
}

/// オブジェクト `object` を消すときにすること。`stock` は標準のオブジェクト、`in_use` は DC に選んであるペン・ブラシ・パレット・色空間。
///
/// # 契約
/// - 後: 標準なら `Untouched`、無いか消したもの・選んである色空間なら `Missing`、DC と、選んであるビットマップ・ブラシ・パレットなら `Refuse`、フォント・色空間・選んであるペンなら `Keep`、他は `Remove` @kani(gdi_deletion) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests colorsp::the_default_host_matches_windows)
#[flux_rs::spec(fn(Option<&Object>, bool, bool) -> Deletion)]
const fn deletion(object: Option<&Object>, stock: bool, in_use: bool) -> Deletion {
    if stock {
        return Deletion::Untouched;
    }
    let Some(object) = object else { return Deletion::Missing };
    match object {
        Object::Pen(_, Life::Deleted) | Object::Font(_, Life::Deleted) | Object::ColorSpace(_, Life::Deleted) => Deletion::Missing,
        Object::Dc(_) => Deletion::Refuse(Gdi32Case::DcHandle),
        Object::Bitmap(_, Some(_)) => Deletion::Refuse(Gdi32Case::BitmapSelectedInDc),
        Object::Brush(_) => if in_use { Deletion::Refuse(Gdi32Case::BrushSelectedInDc) } else { Deletion::Remove },
        Object::Palette(_) => if in_use { Deletion::Refuse(Gdi32Case::PaletteSelectedInDc) } else { Deletion::Remove },
        Object::ColorSpace(_, Life::Live) => if in_use { Deletion::Missing } else { Deletion::Keep },
        Object::Pen(_, Life::Live) => if in_use { Deletion::Keep } else { Deletion::Remove },
        // 消したフォントは、選んでいてもいなくても GetObjectType が OBJ_FONT のまま残る (guest/fontselect.golden の delete.*)。
        Object::Font(_, Life::Live) => Deletion::Keep,
        Object::Bitmap(_, None) | Object::Region(_) => Deletion::Remove,
    }
}

impl Gdi {
    /// ハンドル `handle` を消すときにすること。
    ///
    /// # 契約
    /// - 後: 表のオブジェクトと、標準か、DC に選んであるかの [`deletion`] @test(sake::guests fontselect::the_default_host_matches_windows)
    /// - 変える: なし
    pub(super) fn deletion(&self, handle: Hgdi) -> Deletion {
        let in_use = self.pen_in_use(handle) || self.brush_in_use(handle) || self.palette_in_use(handle) || self.color_space_in_use(handle);
        deletion(self.get(handle), self.is_stock(handle), in_use)
    }
}
