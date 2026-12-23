//! 文字列の位置の範囲ごとの値 (IDWriteTextLayout の書式の持ち方)。
//!
//! Windows 実機 (guest/dwrange.golden) に一致する規則: 値は位置 0 から 0xFFFFFFFF の手前までの全てにあり、文字列の終わりは関わらない。
//! 初めと長さの和が 32 ビットに収まらない範囲は受けない。同じ値の隣り合う範囲は一つにまとまり、値は新しく据えた方が残る
//! (0 と -0 は同じ値だが、残る語が違う)。

/// 受けた範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::dwrite) struct Extent {
    /// 初めの位置。
    first: u32,
    /// 終わりの次の位置。
    end: u32,
}

impl Extent {
    /// 初め `first` と長さ `length` の範囲。
    ///
    /// # 契約
    /// - 拒む: 和が 32 ビットに収まらなければ `None`
    /// - 後: 終わりが `first + length` @kani(dwrite_layout_extents) @test(sake::guests dwrange::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの値はどの値でも (和を確かめるだけ)
    #[flux_rs::spec(fn(u32, u32) -> Option<Self>)]
    pub(in crate::win::dwrite) const fn new(first: u32, length: u32) -> Option<Self> {
        match first.checked_add(length) {
            Some(end) => Some(Self { first, end }),
            None => None,
        }
    }

    /// 位置 `first` から `end` の手前までの範囲と重なる所。
    ///
    /// # 契約
    /// - 拒む: 重なる位置が無ければ `None`
    /// - 後: 両方に入る位置の、初めと終わりの次 @kani(dwrite_layout_spans)
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u32, u32) -> Option<(u32, u32)>)]
    pub(super) fn shared(self, first: u32, end: u32) -> Option<(u32, u32)> {
        let (from, to) = (first.max(self.first), end.min(self.end));
        (from < to).then_some((from, to))
    }
}

/// 一つの値の続く範囲。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win::dwrite) struct Span<'a, T> {
    /// 値。
    pub(in crate::win::dwrite) value: &'a T,
    /// 初めの位置。
    pub(in crate::win::dwrite) first: u32,
    /// 終わりの次の位置。
    pub(in crate::win::dwrite) end: u32,
}

/// 位置の全体の値: 初めの位置の順の、値の変わる所。初めの一つは位置 0。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::win::dwrite) struct Spans<T> {
    /// 位置 0 からの値。
    start: T,
    /// 位置 0 より後ろの、値の変わる位置と、そこからの値。
    changes: Vec<(u32, T)>,
}

impl<T: Clone + PartialEq> Spans<T> {
    /// 全ての位置が `value` の並び。
    ///
    /// # 契約
    /// - 後: 範囲は一つ @test(spans_match_a_plain_array)
    #[flux_rs::spec(fn(T) -> Self)]
    pub(in crate::win::dwrite) const fn new(value: T) -> Self {
        Self { start: value, changes: Vec::new() }
    }

    /// 全ての範囲 (初めの位置の順)。
    ///
    /// # 契約
    /// - 後: 隙間なく続き、初めは 0、終わりは 0xFFFFFFFF @test(spans_match_a_plain_array)
    #[flux_rs::spec(fn(&Self) -> Vec<Span<T>>)]
    pub(in crate::win::dwrite) fn all(&self) -> Vec<Span<'_, T>> {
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
    #[flux_rs::spec(fn(&Self, u32) -> Span<T>)]
    pub(in crate::win::dwrite) fn at(&self, position: u32) -> Span<'_, T> {
        let after = self.changes.partition_point(|(first, _)| *first <= position);
        let (before, rest) = self.changes.split_at_checked(after).unwrap_or((&self.changes, &[]));
        let end = rest.first().map_or(u32::MAX, |(first, _)| *first);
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
    pub(in crate::win::dwrite) fn change(&mut self, extent: Extent, change: impl Fn(&mut T)) -> bool {
        if extent.first == extent.end {
            return false;
        }
        let mut pieces: Vec<(u32, T, bool)> = Vec::new();
        for span in self.all() {
            let Some((from, to)) = extent.shared(span.first, span.end) else {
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
        self.start = kept.next().map_or_else(|| self.start.clone(), |(_, value)| value);
        self.changes = kept.collect();
        true
    }
}
