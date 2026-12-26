//! ウィンドウに GDI で描いた文字の覚え (画面の木に載せる)。
//!
//! 文字を描いたときに、長方形と文字と、描いた後のその長方形の画素の要約を覚える。後で画素の要約が同じなら、その文字はまだ
//! 見えている。塗りつぶし・転送・別の描画のどれで消えても画素が変わるので、他の描画の関数に手を入れずに分かる。

use sake::win::args::Hwnd;
use sake::win::geom::Rect;
use sake_save::Save;

use super::{PIXEL, Pane, WindowSurfaces};

/// ウィンドウに描いた文字の一続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Written {
    /// 文字の長方形 (クライアントの座標)。
    #[save(1)]
    pub area: Rect<i32>,
    /// 描いた文字。グリフの番号で描いた文字は分からないので `None`。
    #[save(2)]
    pub units: Option<Vec<u16>>,
    /// 描いた後の長方形の画素の要約。
    #[save(3)]
    digest: u64,
}

impl Written {
    /// 長方形 `area` に描いた文字 `units` の覚え。`digest` は描いた後の画素の要約。
    pub(crate) const fn new(area: Rect<i32>, units: Option<Vec<u16>>, digest: u64) -> Written {
        Written { area, units, digest }
    }

    /// 文字の長方形。
    pub(crate) const fn area(&self) -> Rect<i32> {
        self.area
    }

    /// 描いた後の画素の要約。
    pub(crate) const fn sum(&self) -> u64 {
        self.digest
    }
}

/// FNV-1a の始めの値。
const BASIS: u64 = 0xCBF2_9CE4_8422_2325;
/// FNV-1a の掛ける素数。
const PRIME: u64 = 0x0000_0100_0000_01B3;

/// `bytes` を続けた要約 (FNV-1a)。
///
/// # 契約
/// - 後: 同じバイトの並びは同じ値 @test(a_digest_follows_the_bytes)
pub(crate) fn digest(start: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(start, |sum, &byte| (sum ^ u64::from(byte)).wrapping_mul(PRIME))
}

/// 要約の始めの値。
pub(crate) const fn start() -> u64 {
    BASIS
}

/// 長方形が重なるか。
pub(crate) const fn crosses(one: Rect<i32>, other: Rect<i32>) -> bool {
    one.left < other.right && other.left < one.right && one.top < other.bottom && other.top < one.bottom
}

/// `inner` が `outer` の中か。
const fn within(inner: Rect<i32>, outer: Rect<i32>) -> bool {
    inner.left >= outer.left && inner.right <= outer.right && inner.top >= outer.top && inner.bottom <= outer.bottom
}

/// `texts` に `new` を足す。`new` の中に収まる覚えと、重なって画素が変わった (`seen` が偽の) 覚えは捨てる。
///
/// # 契約
/// - 後: 最後が `new` で、残る覚えは `new` に収まらず、重ならないか見えている @test(a_new_text_replaces_what_it_covers)
pub(crate) fn add(texts: &mut Vec<Written>, new: Written, mut seen: impl FnMut(&Written) -> bool) {
    texts.retain(|old| !within(old.area, new.area) && (!crosses(old.area, new.area) || seen(old)));
    texts.push(new);
}

impl WindowSurfaces {
    /// ウィンドウ `hwnd` のクライアントの `area` の今の画素の要約。ウィンドウが無ければ `None`。
    fn sum(&mut self, hwnd: Hwnd, area: Rect<i32>) -> Option<u64> {
        let pane = Pane::Client(hwnd);
        let width = usize::try_from(self.layout(pane).width()).ok()?;
        let (left, right) = (usize::try_from(area.left).ok()?, usize::try_from(area.right).ok()?);
        if right > width || left > right {
            return None;
        }
        let mut sum = BASIS;
        for row in usize::try_from(area.top).ok()?..usize::try_from(area.bottom).ok()? {
            let start = row.checked_mul(width)?.checked_add(left)?.checked_mul(PIXEL)?;
            let end = start.checked_add(right.checked_sub(left)?.checked_mul(PIXEL)?)?;
            sum = digest(sum, &self.pixels_in(pane, start..end)?);
        }
        Some(sum)
    }

    /// ウィンドウ `hwnd` のクライアントの `area` に文字 `units` を描き終えた。
    ///
    /// # 契約
    /// - 後: ウィンドウがあり `area` が面の中なら覚える。他は何も変えない @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
    /// - 変える: self.windows
    pub fn wrote(&mut self, hwnd: Hwnd, area: Rect<i32>, units: Option<Vec<u16>>) {
        let Some(digest) = self.sum(hwnd, area) else { return };
        let Some(surface) = self.windows.get_mut(&hwnd) else { return };
        let mut texts = core::mem::take(&mut surface.written);
        add(&mut texts, Written { area, units, digest }, |old| self.sum(hwnd, old.area) == Some(old.digest));
        if let Some(surface) = self.windows.get_mut(&hwnd) {
            surface.written = texts;
        }
    }

    /// ウィンドウ `hwnd` の、描いたまま画素の変わっていない文字 (描いた順)。
    ///
    /// # 契約
    /// - 後: 画素の要約が覚えと同じ文字 @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
    /// - 変える: self.windows
    pub(crate) fn legible_of(&mut self, hwnd: Hwnd) -> Vec<Written> {
        let mut texts = self.windows.get(&hwnd).map(|surface| surface.written.clone()).into_iter().flatten().collect::<Vec<_>>();
        texts.retain(|text| self.sum(hwnd, text.area) == Some(text.digest));
        texts
    }

    /// 全てのウィンドウの、描いたまま画素の変わっていない文字 (描いた順)。
    ///
    /// # 契約
    /// - 後: 文字のあるウィンドウだけが載る @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
    /// - 変える: self.windows (面を読むときに遅らせた塗りを済ませる)
    pub fn legible(&mut self) -> Vec<(Hwnd, Vec<Written>)> {
        let mut recorded = Vec::new();
        for (hwnd, surface) in &self.windows {
            if !surface.written.is_empty() {
                recorded.push((*hwnd, surface.written.clone()));
            }
        }
        let mut seen = Vec::new();
        for (hwnd, mut texts) in recorded {
            texts.retain(|text| self.sum(hwnd, text.area) == Some(text.digest));
            seen.push((hwnd, texts));
        }
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(left: i32, right: i32) -> Written {
        Written { area: Rect { left, top: 0, right, bottom: 10 }, units: None, digest: 0 }
    }

    #[test]
    fn a_new_text_replaces_what_it_covers() {
        let mut texts = vec![text(0, 10), text(8, 30), text(40, 50)];
        add(&mut texts, text(0, 20), |_| false);
        assert_eq!(texts, [text(40, 50), text(0, 20)]);
        add(&mut texts, text(18, 30), |_| true);
        assert_eq!(texts, [text(40, 50), text(0, 20), text(18, 30)]);
    }

    #[test]
    fn a_digest_follows_the_bytes() {
        assert_eq!(digest(digest(BASIS, b"ab"), b"c"), digest(BASIS, b"abc"));
        assert_ne!(digest(BASIS, b"abc"), digest(BASIS, b"abd"));
    }
}
