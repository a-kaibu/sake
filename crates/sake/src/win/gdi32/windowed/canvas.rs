//! ウィンドウの面の画素。

use sake_save::Save;

use super::PIXEL;
use crate::win::drawing::Drawing;

/// ウィンドウのクライアントの画素 (32 ビット、上から下への行)。最初に描くまでは空。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Canvas {
    /// 塗った画素。
    #[save(1)]
    Painted(#[save(1)] Vec<u8>),
    /// Direct3D の見せた面。画素は、誰かが読むか書くときに塗る。
    #[save(2)]
    Hung(#[save(1)] Box<Drawing>),
}

impl Default for Canvas {
    /// # 契約
    /// - 後: まだ描いていない面 @test(a_child_draws_on_the_surface_the_host_sees)
    fn default() -> Self {
        Canvas::Painted(Vec::new())
    }
}

impl Canvas {
    /// 塗った画素を `act` に貸す。
    ///
    /// # 契約
    /// - 後: `act` の答え。面は `act` の残した画素 @test(a_hung_drawing_is_painted_when_read) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 画素はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<R, F>(&mut Self, F) -> R)]
    pub(super) fn lend<R, F: FnOnce(&mut Vec<u8>) -> R>(&mut self, act: F) -> R {
        let mut pixels = match std::mem::take(self) {
            Canvas::Painted(pixels) => pixels,
            Canvas::Hung(drawing) => drawing.into_pixels(),
        };
        let answer = act(&mut pixels);
        *self = Canvas::Painted(pixels);
        answer
    }

    /// 描いた画素があるか。
    ///
    /// # 契約
    /// - 後: 塗った画素が一つでもあるか、見せた面を持っていれば真 @test(a_moved_form_is_shown_again) @test(a_hung_drawing_is_painted_when_read)
    ///
    /// 篩型で絞らない: 面はどの値でも (種類と長さを見るだけ)
    pub(super) const fn is_drawn(&self) -> bool {
        match self {
            Canvas::Painted(pixels) => !pixels.is_empty(),
            Canvas::Hung(_) => true,
        }
    }

    /// クライアントの大きさが `before` から `after` に変わった面を、描いてある所を左上をそろえて残して作り直す。
    ///
    /// # 契約
    /// - 後: 大きさが同じか、まだ描いていなければそのまま。他は画素を後の行の幅へ並べ直す ([`relaid`]) @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(a_resized_form_keeps_its_pixels)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 大きさはどの値でも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, (u32, u32), (u32, u32)))]
    pub(super) fn reflow(&mut self, before: (u32, u32), after: (u32, u32)) {
        if before == after {
            return;
        }
        self.lend(|pixels| {
            if !pixels.is_empty() {
                *pixels = relaid(pixels, crate::guest::host_len(before.0), crate::guest::host_len(after.0), crate::guest::host_len(after.1));
            }
        });
    }
}

/// 幅 `before` 画素の行の並び `old` を、幅 `width`・高さ `height` の並びへ左上をそろえて写す。写す元の無い画素は 0。
///
/// # 契約
/// - 後: 両方にある画素は同じ位置の `old` の値 (`old` の足りない所も 0)、他は 0 @kani(gdi_relaid_rows) @test(sake::guests fullwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (足りない所を 0 にする)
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

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;
