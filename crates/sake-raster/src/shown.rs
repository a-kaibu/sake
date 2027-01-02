//! ウィンドウの面と、ホストへ見せる画面。塗った画素か、Direct3D のまだ塗っていない絵で、画素は誰かが読むか書くときに塗る。

use std::borrow::Cow;

use sake_num::host_len;
use sake_save::Save;

use crate::drawing::Drawing;
use crate::geom::Size;
use crate::shading::contents::Contents;

mod stretch;
pub use stretch::{Filter, Stretch};

/// 面の 1 画素のバイト数。
const PIXEL: usize = 4;

/// 塗っていない面の画素の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Order {
    /// 赤・緑・青・透け。
    Rgba,
    /// 青・緑・赤・透け。
    Bgra,
}

impl Order {
    /// 並び `self` の 1 画素を、面の並び (青・緑・赤・0) にする。
    ///
    /// # 契約
    /// - 後: 色はそのまま、透けは 0 @kani(shown_pixels)
    #[must_use]
    const fn shown(self, [first, green, third, _]: [u8; PIXEL]) -> [u8; PIXEL] {
        match self {
            Order::Rgba => [third, green, first, 0],
            Order::Bgra => [first, green, third, 0],
        }
    }
}

/// シェーダーで描いた、塗っていないかもしれない面。
#[derive(Clone, Debug, Save)]
pub struct Shaded {
    /// 見せた時の中身。後で描いても変わらない。
    contents: Contents,
    /// 画素の並び。
    order: Order,
    /// 中身と寸法の違う面へ出すなら、その伸ばし方。
    stretch: Option<Stretch>,
}

impl Shaded {
    /// 中身 `contents` を並び `order` で見せる面。
    ///
    /// # 契約
    /// - 後: 画素は `contents` の [`Order::shown`] @test(a_shaded_face_is_painted_when_read)
    #[must_use]
    pub const fn new(contents: Contents, order: Order) -> Self {
        Shaded { contents, order, stretch: None }
    }

    /// 中身 `contents` を並び `order` で、`stretch` の寸法へ伸ばして見せる面。
    ///
    /// # 契約
    /// - 後: 画素は [`Shaded::new`] の画素を `stretch` で伸ばしたもの @test(a_shaded_face_is_painted_when_read)
    #[must_use]
    pub const fn stretched(contents: Contents, order: Order, stretch: Stretch) -> Self {
        Shaded { contents, order, stretch: Some(stretch) }
    }

    /// 画素のバイト数 (塗らずに分かる)。
    fn size(&self) -> usize {
        match self.stretch {
            None => self.contents.size(),
            Some(stretch) => stretch.bytes(),
        }
    }

    /// 面の画素。溜めた命令を塗る。
    ///
    /// # 契約
    /// - 後: 中身の全ての画素の [`Order::shown`] @test(a_shaded_face_is_painted_when_read)
    fn pixels(&self) -> Vec<u8> {
        let shown: Vec<u8> = self.contents.bytes().as_chunks::<PIXEL>().0.iter().flat_map(|pixel| self.order.shown(*pixel)).collect();
        match self.stretch {
            None => shown,
            Some(stretch) => stretch.apply(&shown),
        }
    }
}

impl PartialEq for Shaded {
    /// # 契約
    /// - 後: 画素が同じなら真 @test(a_shaded_face_is_painted_when_read)
    fn eq(&self, other: &Self) -> bool {
        self.pixels() == other.pixels()
    }
}

impl Eq for Shaded {}

/// 面の画素 (一つ 4 バイトの青・緑・赤・0、上の行から)。最初に描くまでは空。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Shown {
    /// 塗った画素。
    Pixels(Vec<u8>),
    /// Direct3D 9 までの描く命令の列。GPU を持つホストは自分で描き、画素の要るホストは [`Shown::pixels`] で塗る。
    Drawing(Box<Drawing>),
    /// Direct3D 11 の裏の面。
    Shaded(Box<Shaded>),
}

impl Default for Shown {
    /// # 契約
    /// - 後: まだ描いていない面 @test(a_child_draws_on_the_surface_the_host_sees)
    fn default() -> Self {
        Shown::Pixels(Vec::new())
    }
}

impl Shown {
    /// 画素のバイト数 (塗らずに分かる)。
    ///
    /// # 契約
    /// - 後: [`Shown::pixels`] の長さ @test(a_hung_drawing_is_painted_when_read) @test(a_shaded_face_is_painted_when_read)
    #[must_use]
    pub fn bytes(&self) -> usize {
        match self {
            Shown::Pixels(pixels) => pixels.len(),
            Shown::Drawing(drawing) => drawing.bytes(),
            Shown::Shaded(shaded) => shaded.size(),
        }
    }

    /// 画素。塗っていない面なら塗る。
    ///
    /// # 契約
    /// - 後: 上の行からの全ての画素 @test(a_hung_drawing_is_painted_when_read) @test(a_shaded_face_is_painted_when_read)
    #[must_use]
    pub fn pixels(&self) -> Cow<'_, [u8]> {
        match self {
            Shown::Pixels(pixels) => Cow::Borrowed(pixels),
            Shown::Drawing(drawing) => Cow::Owned(Drawing::clone(drawing).into_pixels()),
            Shown::Shaded(shaded) => Cow::Owned(shaded.pixels()),
        }
    }

    /// 画素。塗っていない面なら塗り、面は手放す。
    ///
    /// # 契約
    /// - 後: [`Shown::pixels`] の答え @test(a_shaded_face_is_painted_when_read)
    #[must_use]
    pub fn into_pixels(self) -> Vec<u8> {
        match self {
            Shown::Pixels(pixels) => pixels,
            Shown::Drawing(drawing) => drawing.into_pixels(),
            Shown::Shaded(shaded) => shaded.pixels(),
        }
    }

    /// 長さを `bytes` に合わせた画素。
    ///
    /// # 契約
    /// - 後: 長さの同じ物は変わらず、他は画素を切るか 0 を足したもの @test(a_hung_drawing_is_painted_when_read)
    #[must_use]
    pub fn sized(self, bytes: usize) -> Self {
        if self.bytes() == bytes {
            return self;
        }
        let mut pixels = self.into_pixels();
        pixels.resize(bytes, 0);
        Shown::Pixels(pixels)
    }

    /// 塗った画素を `act` に貸す。
    ///
    /// # 契約
    /// - 後: `act` の答え。面は `act` の残した画素 @test(a_hung_drawing_is_painted_when_read) @test(a_child_draws_on_the_surface_the_host_sees)
    #[flux_rs::spec(fn<R, F>(&mut Self, F) -> R)]
    pub fn lend<R, F: FnOnce(&mut Vec<u8>) -> R>(&mut self, act: F) -> R {
        let mut pixels = std::mem::take(self).into_pixels();
        let answer = act(&mut pixels);
        *self = Shown::Pixels(pixels);
        answer
    }

    /// 描いた画素があるか。
    ///
    /// # 契約
    /// - 後: 塗った画素が一つでもあるか、見せた面を持っていれば真 @test(a_moved_form_is_shown_again) @test(a_hung_drawing_is_painted_when_read)
    #[must_use]
    pub const fn is_drawn(&self) -> bool {
        match self {
            Shown::Pixels(pixels) => !pixels.is_empty(),
            Shown::Drawing(_) | Shown::Shaded(_) => true,
        }
    }

    /// クライアントの大きさが `before` から `after` に変わった面を、描いてある所を左上をそろえて残して作り直す。
    ///
    /// # 契約
    /// - 後: 大きさが同じか、まだ描いていなければそのまま。他は画素を後の行の幅へ並べ直す ([`relaid`]) @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(a_resized_form_keeps_its_pixels)
    #[flux_rs::spec(fn(&mut Self, Size<u32>, Size<u32>))]
    pub fn reflow(&mut self, before: Size<u32>, after: Size<u32>) {
        if before == after {
            return;
        }
        self.lend(|pixels| {
            if !pixels.is_empty() {
                *pixels = relaid(pixels, host_len(before.width), host_len(after.width), host_len(after.height));
            }
        });
    }
}

/// 幅 `before` 画素の行の並び `old` を、幅 `width`・高さ `height` の並びへ左上をそろえて写す。写す元の無い画素は 0。
///
/// # 契約
/// - 後: 両方にある画素は同じ位置の `old` の値 (`old` の足りない所も 0)、他は 0 @kani(shown_relaid_rows) @test(sake::guests fullwin::the_default_host_matches_windows)
#[must_use]
fn relaid(old: &[u8], before: usize, width: usize, height: usize) -> Vec<u8> {
    let (from, to) = (before.saturating_mul(PIXEL), width.saturating_mul(PIXEL));
    let kept = from.min(to);
    let mut new = vec![0; to.saturating_mul(height)];
    if kept > 0 {
        for (target, source) in new.chunks_mut(to).zip(old.chunks(from)) {
            for (pixel, value) in target.iter_mut().zip(source.iter().take(kept)) {
                *pixel = *value;
            }
        }
    }
    new
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
