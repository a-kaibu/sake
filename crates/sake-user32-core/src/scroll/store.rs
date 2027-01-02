//! ウィンドウごとのスクロールバーの覚えの表。置いていないウィンドウは既定の覚えを持つ。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::{Arrows, Memory, Range, Ranges, Side, Trail, WS_HSCROLL, WS_VSCROLL, Wanted};
use crate::bar::Extent;

/// ウィンドウのスクロールバーの覚え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Scroll {
    /// 置いた範囲の覚え。
    pub memory: Memory,
    /// 前の置き方の跡。
    pub trail: Trail,
    /// 範囲の呼び出しが決めた出し入れ。
    pub wanted: Wanted,
    /// 使えなくした矢印。
    pub arrows: Arrows,
    /// ShowScrollBar か EnableScrollBar を呼んだ後か。
    pub toggled: bool,
}

/// ウィンドウから、そのスクロールバーの覚えへ。二つ目は、プロセスでスクロールバーのある子の縁を付け外ししたか。
#[derive(Debug, Default, Save)]
pub struct Scrolls(BTreeMap<Hwnd, Scroll>, bool);

/// 頭にある棒の範囲。最小か位置が 0 でないか、最大が負なら `None`。
fn extent(range: Range) -> Option<Extent> {
    match range {
        Range { min: 0, max, page, pos: 0 } => u32::try_from(max).ok().map(|max| Extent { max, page }),
        Range { .. } => None,
    }
}

impl Scrolls {
    /// `window` の覚え。
    #[must_use]
    pub fn of(&self, window: Hwnd) -> Scroll {
        self.0.get(&window).copied().absent_default(Absent::Unset)
    }

    /// `window` の覚えを `scroll` にする。
    pub fn keep(&mut self, window: Hwnd, scroll: Scroll) {
        self.0.insert(window, scroll);
    }

    /// 作った子ウィンドウ `window` の様式 `style` にスクロールバーがあれば、どちらのバーにも既定の範囲 (0 から 100) を置く。
    pub fn born_child(&mut self, window: Hwnd, style: u32) {
        if style & (WS_HSCROLL | WS_VSCROLL) != 0 {
            self.keep(window, Scroll { memory: Memory::Held(Ranges::DEFAULT), ..Scroll::default() });
        }
    }

    /// `window` の覚えを捨てて、何も置いていないウィンドウと同じにする。RichEdit は自分で棒を扱うので、作るときに子の既定の
    /// 範囲を持たない (guest/wizlines.ja-golden の lines の行は、行が欄に収まる間の GetScrollInfo が失敗する)。
    ///
    /// # 契約
    /// - 後: `window` の覚えは何も置いていないものになり、他のウィンドウの覚えは変えない @test(discarding_forgets_only_that_window) @test(sake::guests wizlines::the_japanese_host_matches_windows)
    pub fn discard(&mut self, window: Hwnd) {
        self.0.remove(&window);
    }

    /// スクロールバーのある子の縁の付け外しを覚える。プロセスの初めの一度なら真 (Windows はこの時だけ最後のエラーを 0 にする。
    /// guest/exedge.golden)。
    pub const fn edge_barred(&mut self) -> bool {
        !core::mem::replace(&mut self.1, true)
    }

    /// 手続きが自分で置いた範囲を覚える。次の SetScrollInfo は測っていないので断る跡 ([`Trail::Disabled`]) が残る。
    pub fn hold(&mut self, window: Hwnd, ranges: Ranges) {
        self.keep(window, Scroll { memory: Memory::Held(ranges), trail: Trail::Disabled, wanted: Wanted::default(), arrows: Arrows::default(), toggled: false });
    }

    /// `window` の縦の棒の、頭にある範囲。範囲が無いか、頭に無ければ `None`。
    #[must_use]
    pub fn down(&self, window: Hwnd) -> Option<Extent> {
        let Memory::Held(ranges) = self.of(window).memory else { return None };
        extent(ranges.vertical)
    }

    /// `window` の横の棒の、頭にある範囲。範囲が無いか、頭に無ければ `None`。
    #[must_use]
    pub fn across(&self, window: Hwnd) -> Option<Extent> {
        let Memory::Held(ranges) = self.of(window).memory else { return None };
        extent(ranges.horizontal)
    }

    /// 壊した `window` の覚えを捨てる。
    pub fn forget(&mut self, window: Hwnd) {
        self.0.remove(&window);
    }
}

impl super::Settled {
    /// 様式 `before` に無かったスクロールバーが現れたか。
    ///
    /// # 契約
    /// - 後: 後の様式の WS_HSCROLL か WS_VSCROLL のうち `before` に無いものがある @test(the_bar_appears_only_when_its_style_is_new)
    #[must_use]
    pub const fn shows_new_bar(&self, before: u32) -> bool {
        self.style & !before & (Side::Horizontal.style() | Side::Vertical.style()) != 0
    }
}
