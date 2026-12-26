//! 文字列の位置の範囲ごとの値 (IDWriteTextLayout の書式の持ち方)。
//!
//! Windows 実機 (guest/dwrange.golden) に一致する規則: 値は位置 0 から 0xFFFFFFFF の手前までの全てにあり、文字列の終わりは関わらない。
//! 初めと長さの和が 32 ビットに収まらない範囲は受けない。同じ値の隣り合う範囲は一つにまとまり、値は新しく据えた方が残る
//! (0 と -0 は同じ値だが、残る語が違う)。

use core::ops::Range;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 初めと長さで頼まれた範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requested {
    /// 初めの位置。
    pub first: u32,
    /// 長さ。
    pub length: u32,
}

/// 受けた範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 初めの位置。
    first: u32,
    /// 終わりの次の位置。
    end: u32,
}

impl Extent {
    /// 頼まれた範囲 `asked`。
    ///
    /// # 契約
    /// - 拒む: 和が 32 ビットに収まらなければ `None`
    /// - 後: 終わりが `first + length` @kani(dwrite_layout_extents) @test(sake::guests dwrange::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの値はどの値でも (和を確かめるだけ)
    #[must_use]
    pub const fn new(asked: Requested) -> Option<Self> {
        let Requested { first, length } = asked;
        match first.checked_add(length) {
            Some(end) => Some(Self { first, end }),
            None => None,
        }
    }

    /// 位置の範囲 `other` と重なる所。
    ///
    /// # 契約
    /// - 拒む: 重なる位置が無ければ `None`
    /// - 後: 両方に入る位置の、初めと終わりの次 @kani(dwrite_layout_spans)
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[must_use]
    pub fn shared(self, other: Range<u32>) -> Option<(u32, u32)> {
        let (from, to) = (other.start.max(self.first), other.end.min(self.end));
        (from < to).then_some((from, to))
    }
}

/// 一つの値の続く範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span<'a, T> {
    /// 値。
    pub value: &'a T,
    /// 初めの位置。
    pub first: u32,
    /// 終わりの次の位置。
    pub end: u32,
}

impl<T> Span<'_, T> {
    /// 範囲を、ゲストへ書く初めと長さ (DWRITE_TEXT_RANGE) にした二語。
    ///
    /// # 契約
    /// - 後: 初めと、終わりまでの長さ @test(the_words_of_a_span_end_where_it_ends)
    ///
    /// 篩型で絞らない: 位置はどの値でも (引くだけ)
    #[must_use]
    pub const fn words(&self) -> [u32; 2] {
        [self.first, self.end.wrapping_sub(self.first)]
    }
}

/// 位置の全体の値: 初めの位置の順の、値の変わる所。初めの一つは位置 0。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Spans<T> {
    /// 位置 0 からの値。
    #[save(1)]
    start: T,
    /// 位置 0 より後ろの、値の変わる位置と、そこからの値。
    #[save(2)]
    changes: Vec<(u32, T)>,
}

impl<T: Clone + PartialEq> Spans<T> {
    /// 全ての位置が `value` の並び。
    ///
    /// # 契約
    /// - 後: 範囲は一つ @test(spans_match_a_plain_array)
    #[must_use]
    pub const fn new(value: T) -> Self {
        Self { start: value, changes: Vec::new() }
    }

    /// 全ての範囲 (初めの位置の順)。
    ///
    /// # 契約
    /// - 後: 隙間なく続き、初めは 0、終わりは 0xFFFFFFFF @test(spans_match_a_plain_array)
    #[must_use]
    pub fn all(&self) -> Vec<Span<'_, T>> {
        let mut spans = Vec::new();
        let mut open = Span { value: &self.start, first: 0, end: u32::MAX };
        for (first, value) in &self.changes {
            open.end = *first;
            spans.push(open);
            open = Span { value, first: *first, end: u32::MAX };
        }
        spans.push(open);
        spans
    }

    /// 位置 `position` を含む範囲。
    ///
    /// # 契約
    /// - 後: `first <= position` の最後の範囲 @test(spans_match_a_plain_array) @test(sake::guests dwrange::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (引くだけ)
    #[must_use]
    pub fn at(&self, position: u32) -> Span<'_, T> {
        let after = self.changes.partition_point(|(first, _)| *first <= position);
        let (before, rest) = self.changes.split_at_checked(after).absent(Absent::PastEnd, (&self.changes, &[]));
        let end = rest.first().map(|(first, _)| *first).absent(Absent::Empty, u32::MAX);
        match before.last() {
            Some((first, value)) => Span { value, first: *first, end },
            None => Span { value: &self.start, first: 0, end },
        }
    }

    /// 範囲 `extent` の値を、それぞれ `change` で変える。
    ///
    /// # 契約
    /// - 後: 範囲の中の位置の値だけが変わり、等しい隣り合う範囲は、変えた方の値の一つになる。空の範囲は何も変えずに偽、他は真 @test(spans_match_a_plain_array) @test(sake::guests dwrange::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲はどれでも (分けて置き直すだけ)
    #[flux_rs::spec(fn(&mut Self, Extent, _) -> bool)]
    pub fn change(&mut self, extent: Extent, change: impl Fn(&mut T)) -> bool {
        if extent.first == extent.end {
            return false;
        }
        let mut pieces: Vec<(u32, T, bool)> = Vec::new();
        for span in self.all() {
            let Some((from, to)) = extent.shared(span.first..span.end) else {
                pieces.push((span.first, span.value.clone(), false));
                continue;
            };
            if span.first < from {
                pieces.push((span.first, span.value.clone(), false));
            }
            let mut value = span.value.clone();
            change(&mut value);
            pieces.push((from, value, true));
            if to < span.end {
                pieces.push((to, span.value.clone(), false));
            }
        }
        let mut kept: Vec<(u32, T, bool)> = Vec::new();
        for (first, value, changed) in pieces {
            match kept.last_mut() {
                Some((_, known, fresh)) if *known == value => {
                    if changed && !*fresh {
                        *known = value;
                        *fresh = true;
                    }
                }
                Some(_) | None => kept.push((first, value, changed)),
            }
        }
        let mut kept = kept.into_iter().map(|(first, value, _)| (first, value));
        self.start = kept.next().map(|(_, value)| value).absent_with(Absent::Empty, || self.start.clone());
        self.changes = kept.collect();
        true
    }
}

#[cfg(test)]
mod tests;
