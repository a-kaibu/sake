//! ウィンドウに GDI で描いた文字の覚え (画面の木に載せる)。
//!
//! 文字を描いたときに、長方形と文字と、描いた後のその長方形の画素の要約を覚える。後で画素の要約が同じなら、その文字はまだ
//! 見えている。塗りつぶし・転送・別の描画のどれで消えても画素が変わるので、他の描画の関数に手を入れずに分かる。

use sake_geom::Rect;
use sake_winapi::args::Hwnd;
use sake_save::Save;

use super::{Pane, WindowSurfaces};
use crate::window::{DIGEST_START, row_ranges};
pub use crate::window::digest;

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
    #[must_use]
    pub const fn new(area: Rect<i32>, units: Option<Vec<u16>>, digest: u64) -> Written {
        Written { area, units, digest }
    }

    /// 文字の長方形。
    #[must_use]
    pub const fn area(&self) -> Rect<i32> {
        self.area
    }

    /// 描いた後の画素の要約。
    #[must_use]
    pub const fn sum(&self) -> u64 {
        self.digest
    }
}

/// 要約の始めの値。
#[must_use]
pub const fn start() -> u64 {
    DIGEST_START
}

/// 長方形が重なるか。
#[must_use]
pub const fn crosses(one: Rect<i32>, other: Rect<i32>) -> bool {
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
pub fn add(texts: &mut Vec<Written>, new: Written, mut seen: impl FnMut(&Written) -> bool) {
    texts.retain(|old| !within(old.area, new.area) && (!crosses(old.area, new.area) || seen(old)));
    texts.push(new);
}

impl WindowSurfaces {
    /// ウィンドウ `hwnd` のクライアントの `area` の今の画素の要約。ウィンドウが無ければ `None`。
    fn sum(&mut self, hwnd: Hwnd, area: Rect<i32>) -> Option<u64> {
        let pane = Pane::Client(hwnd);
        let mut sum = DIGEST_START;
        for range in row_ranges(self.layout(pane).width(), area)? {
            sum = digest(sum, &self.pixels_in(pane, range)?);
        }
        Some(sum)
    }

    /// ウィンドウ `hwnd` のクライアントの `area` に文字 `units` を描き終えた。
    ///
    /// # 契約
    /// - 後: ウィンドウがあり `area` が面の中なら覚える。他は何も変えない @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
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
    pub fn legible_of(&mut self, hwnd: Hwnd) -> Vec<Written> {
        let mut texts = self.windows.get(&hwnd).map(|surface| surface.written.clone()).into_iter().flatten().collect::<Vec<_>>();
        texts.retain(|text| self.sum(hwnd, text.area) == Some(text.digest));
        texts
    }

    /// 全てのウィンドウの、描いたまま画素の変わっていない文字 (描いた順)。
    ///
    /// # 契約
    /// - 後: 文字のあるウィンドウだけが載る @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
    pub fn legible(&mut self) -> Vec<(Hwnd, Vec<Written>)> {
        let windows: Vec<Hwnd> = self.windows.keys().copied().collect();
        windows.into_iter().map(|hwnd| (hwnd, self.legible_of(hwnd))).filter(|(_, texts)| !texts.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn area() -> impl Strategy<Value = Rect<i32>> {
        (-4i32..4, -4i32..4, 1i32..5, 1i32..5).prop_map(|(left, top, width, height)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
    }

    /// `area` の中の画素の位置。
    fn cells(area: Rect<i32>) -> Vec<(i32, i32)> {
        (area.left..area.right).flat_map(|x| (area.top..area.bottom).map(move |y| (x, y))).collect()
    }

    proptest! {
        /// 重なるのは同じ画素があるときで、足した文字に全ての画素を覆われるか、重なって見えなくなった覚えだけが消える。
        #[test]
        fn a_new_text_drops_what_it_hides(old in prop::collection::vec((area(), any::<bool>()), 0..5), new in area()) {
            let over = cells(new);
            let mut kept = Vec::new();
            for (at, seen) in &old {
                let hidden = cells(*at).into_iter().filter(|cell| over.contains(cell)).count();
                prop_assert_eq!(crosses(*at, new), hidden > 0);
                if hidden < cells(*at).len() && (hidden == 0 || *seen) {
                    kept.push(*at);
                }
            }
            kept.push(new);
            let written = |area, seen| Written { area, units: None, digest: u64::from(seen) };
            let mut texts: Vec<Written> = old.into_iter().map(|(at, seen)| written(at, seen)).collect();
            add(&mut texts, written(new, true), |text| text.digest == 1);
            prop_assert_eq!(texts.into_iter().map(|text| text.area).collect::<Vec<_>>(), kept);
        }
    }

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
}
