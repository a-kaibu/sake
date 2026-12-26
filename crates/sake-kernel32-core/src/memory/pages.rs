//! ゲストの番地をページに揃えた並び。

use sake_geom::Span;

/// ページの大きさ。
pub const PAGE: u32 = 0x1000;

/// ページを並べた範囲。先頭と終わりはページに揃う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pages {
    /// 先頭のページの番地。
    pub first: u32,
    /// 終わりの次のアドレス。`first` より大きい。
    pub end: u32,
}

impl Pages {
    /// `span` にかかるページ。
    ///
    /// # 契約
    /// - 拒む: 終わりがアドレス空間を越えるか、かかるページが無ければ `None`
    /// - 後: 始まりを含むページの先頭から、最後のバイトを含むページの終わりまで @test(covering_touches_exactly_the_asked_pages)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[must_use]
    pub fn covering(span: Span<u32>) -> Option<Pages> {
        const MASK: u32 = !PAGE.wrapping_sub(1);
        let first = span.start & MASK;
        let end = span.start.checked_add(span.len)?.checked_add(PAGE.wrapping_sub(1))? & MASK;
        (end > first).then_some(Pages { first, end })
    }

    /// 空の並びは作れない ([`Pages::covering`]) ので、常に偽。
    ///
    /// # 契約
    /// - 後: `first == end` なら真 @test(covering_touches_exactly_the_asked_pages)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.first == self.end
    }

    /// ページの並びのバイト数。
    ///
    /// # 契約
    /// - 前: `first <= end` @caller
    /// - 後: `end - first` @test(covering_touches_exactly_the_asked_pages)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[must_use]
    pub const fn len(self) -> u32 {
        self.end.wrapping_sub(self.first)
    }

    /// ページの並びが `span` の中にあるか。
    ///
    /// # 契約
    /// - 後: 両端が中にあるときだけ真 (範囲がアドレス空間を越えれば偽) @test(within_is_containment)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[must_use]
    pub fn within(self, span: Span<u32>) -> bool {
        span.start <= self.first && span.start.checked_add(span.len).is_some_and(|end| self.end <= end)
    }
}

#[cfg(test)]
mod tests;
