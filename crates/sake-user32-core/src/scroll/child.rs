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
