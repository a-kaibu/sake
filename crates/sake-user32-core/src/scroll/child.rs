//! 子ウィンドウへの SetScrollInfo の、一部の欄だけを置く形 (guest/scrollframe.golden)。

#[cfg(test)]
mod tests;

use super::{Range, SIF_PAGE, SIF_POS, SIF_RANGE};

/// 今の範囲 `current` の、`mask` の指す欄だけを `given` に替えたもの (収める前)。
#[must_use]
pub const fn merged(current: Range, mask: u32, given: Range) -> Range {
    let (min, max) = if mask & SIF_RANGE != 0 { (given.min, given.max) } else { (current.min, current.max) };
    let page = if mask & SIF_PAGE != 0 { given.page } else { current.page };
    let pos = if mask & SIF_POS != 0 { given.pos } else { current.pos };
    Range { min, max, page, pos }
}

impl Range {
    /// 最大が最小より小さければ、最大を最小にした範囲 (guest/scrollframe.golden の reversed)。
    ///
    /// # 契約
    /// - 後: 上の通りで、他の欄は同じ @test(an_upright_range_never_ends_before_it_starts) @test(sake::guests scrollframe::the_default_host_matches_windows)
    #[must_use]
    pub const fn upright(self) -> Self {
        let max = if self.max < self.min { self.min } else { self.max };
        Self { min: self.min, max, page: self.page, pos: self.pos }
    }
}
