//! GDI のオブジェクトを消すときの答え (DeleteObject・DeleteColorSpace) と、選んだまま消したオブジェクトの終わり。
//!
//! DC (SaveDC で積んだ状態を含む) が選んでいるペン・ブラシ・ビットマップを消すと、TRUE を返して使えるまま残り、選んでいる DC が無くなった
//! ときに消える (Windows 実機 guest/gdirandom.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake::guest::Va;
use super::{Bitmap, Gdi, Hgdi, Life, Object};
use crate::cases::Gdi32Case;

/// オブジェクトを消すときにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Deletion {
    /// 標準のオブジェクトか、選んだまま消したフォント: そのままで TRUE。
    Untouched,
    /// 無いか、もう消したか、DC に選んだ色空間: 何もせずに FALSE。
    Missing,
    /// 消したものとしてハンドルを残して TRUE。
    Keep,
    /// 選んでいる DC が無くなるまで残して TRUE。
    Doom,
    /// 表から消して TRUE。
    Remove,
    /// 表から消して FALSE (閉じた WMF)。
    Destroy,
    /// Windows で測っていない。
    Refuse(Gdi32Case),
}

/// オブジェクト `object` を消すときにすること。`stock` は標準のオブジェクト、`in_use` は DC に選んであるもの。
///
/// # 契約
/// - 後: 標準なら `Untouched`、無いか消したもの・選んである色空間なら `Missing`、DC と選んであるパレットなら `Refuse`、フォント・色空間なら `Keep` (選んだまま消したフォントは `Untouched`)、選んであるペン・ブラシ・ビットマップなら `Doom`、他は `Remove` @kani(gdi_deletion) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests colorsp::the_default_host_matches_windows) @test(sake::guests gdirandom::the_default_host_matches_windows)
const fn deletion(object: Option<&Object>, stock: bool, in_use: bool) -> Deletion {
    if stock {
        return Deletion::Untouched;
    }
    let Some(object) = object else { return Deletion::Missing };
    match object {
        Object::Font(_, Life::Deleted) => if in_use { Deletion::Untouched } else { Deletion::Missing },
        Object::ColorSpace(_, Life::Deleted) | Object::MetaDc(_) => Deletion::Missing,
        Object::Dc(_) => Deletion::Refuse(Gdi32Case::DcHandle),
        Object::Palette(..) => if in_use { Deletion::Refuse(Gdi32Case::PaletteSelectedInDc) } else { Deletion::Remove },
        Object::ColorSpace(_, Life::Live) => if in_use { Deletion::Missing } else { Deletion::Keep },
        // 消したフォントは、選んでいてもいなくても GetObjectType が OBJ_FONT のまま残る (guest/fontselect.golden の delete.*)。
        Object::Font(_, Life::Live) => Deletion::Keep,
        Object::Bitmap(..) | Object::Brush(_) | Object::Pen(_) => if in_use { Deletion::Doom } else { Deletion::Remove },
        Object::Region(_) => Deletion::Remove,
        // DeleteObject はメタファイルの DC (上の消した色空間と同じ腕) と EMF には FALSE、WMF は消すが FALSE (guest/gdimeta.golden の delobj)。
        Object::Metafile(held) => match held.format {
            crate::metafile::Format::Windows => Deletion::Destroy,
            crate::metafile::Format::Enhanced => Deletion::Missing,
        },
    }
}

impl Gdi {
    /// ハンドル `handle` を消すときにすること。
    ///
    /// # 契約
    /// - 後: 表のオブジェクトと、標準か、DC に選んであるかの [`deletion`] @test(sake::guests fontselect::the_default_host_matches_windows)
    /// - 変える: なし
    pub(super) fn deletion(&self, handle: Hgdi) -> Deletion {
        let in_use = self.in_use(handle) || self.palette_in_use(handle) || self.color_space_in_use(handle);
        match deletion(self.get(handle), self.is_stock(handle), in_use) {
            Deletion::Destroy if self.meta_files.contains_key(&handle) => Deletion::Refuse(Gdi32Case::MetafileDeletedAsObject),
            chosen @ (Deletion::Destroy | Deletion::Untouched | Deletion::Missing | Deletion::Keep | Deletion::Doom | Deletion::Remove | Deletion::Refuse(_)) => chosen,
        }
    }

    /// SelectObject で DC に選んだもの (ペン・ブラシ・フォント・ビットマップ) か。SaveDC で積んだ状態も見る。
    pub(super) fn in_use(&self, handle: Hgdi) -> bool {
        self.pen_in_use(handle) || self.brush_in_use(handle) || self.selected(handle, |state| state.font.handle()) || self.owner(handle).is_some()
    }

    /// DC に選んだままの `handle` を消したことにする。
    ///
    /// # 契約
    /// - 後: 選んでいる DC が無くなると消える @test(random_calls_follow_the_model)
    /// - 変える: self.doomed
    pub(super) fn doom(&mut self, handle: Hgdi) {
        self.doomed.insert(handle);
    }

    /// 選んだまま消したものか。
    pub(super) fn is_doomed(&self, handle: Hgdi) -> bool {
        self.doomed.contains(&handle)
    }

    /// 選んだまま消したもののうち、もう選んでいる DC の無いもの。
    fn unselected(&self) -> Vec<Hgdi> {
        let mut free = Vec::new();
        for handle in &self.doomed {
            if !self.in_use(*handle) {
                free.push(*handle);
            }
        }
        free
    }

    /// 選んだまま消したペンとブラシのうち、選んでいる DC が無くなったものを消す。ビットマップは画素のメモリも返すので [`Gdi::orphans`] で消す。
    ///
    /// # 契約
    /// - 後: 選んでいる DC の無い、消したペンとブラシが残らない @test(random_calls_follow_the_model)
    /// - 変える: self
    pub(super) fn bury(&mut self) {
        for handle in self.unselected() {
            if !matches!(self.get(handle), Some(Object::Bitmap(..))) {
                self.remove(handle);
            }
        }
    }

    /// 選んだまま消したもののうち、選んでいる DC が無くなったものを全て消し、呼び手が返す DIB の画素のメモリを渡す。
    ///
    /// # 契約
    /// - 後: 選んでいる DC の無い、消したものが残らない @test(random_calls_follow_the_model)
    /// - 変える: self
    #[must_use]
    pub(super) fn orphans(&mut self) -> Vec<Va> {
        let mut bits = Vec::new();
        for handle in self.unselected() {
            if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = self.remove(handle) {
                bits.push(dib.bits);
            }
        }
        bits
    }
}
