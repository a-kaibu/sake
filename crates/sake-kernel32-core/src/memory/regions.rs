//! 32 ビットの空間の中の確保と、その中のページの並びの番地の計算。

use crate::word::Word;
use super::pages::{PAGE, Pages};

/// 一つの確保 `[base, base + len)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    /// 先頭の番地。
    pub base: u32,
    /// バイト数。
    pub len: u32,
}

impl Region {
    /// `addr` が確保の中にあるか。
    ///
    /// # 契約
    /// - 前: `base + len` は 32 ビットの空間の中 @caller
    /// - 後: `base <= addr < base + len` のときだけ真 @test(tests::a_region_holds_its_bytes_only)
    #[must_use]
    pub const fn contains(self, addr: u32) -> bool {
        self.offset_of(addr) < self.len
    }

    /// 先頭から `addr` までのバイト数 (先頭より前なら回り込んだ大きい値)。
    ///
    /// # 契約
    /// - 後: `addr - base` (2^32 を法とする) @test(tests::a_region_holds_its_bytes_only)
    #[must_use]
    pub const fn offset_of(self, addr: u32) -> u32 {
        addr.wrapping_sub(self.base)
    }

    /// 終わりの次の番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `base + len` @test(tests::a_region_ends_after_its_length)
    #[must_use]
    pub const fn end(self) -> Option<u32> {
        self.base.checked_add(self.len)
    }

    /// 32 ビットの最大で止めた終わりの次の番地。
    ///
    /// # 契約
    /// - 後: `base + len` と `u32::MAX` の小さい方 @test(tests::a_region_ends_after_its_length)
    #[must_use]
    pub const fn clamped_end(self) -> u32 {
        self.base.saturating_add(self.len)
    }

    /// 先頭から長さだけのページの並び (終わりは 32 ビットの最大で止める)。
    ///
    /// # 契約
    /// - 前: `base` はページに揃う @caller
    /// - 後: 先頭が `base`、終わりが `base + len` と `u32::MAX` の小さい方 @test(tests::a_region_ends_after_its_length)
    #[must_use]
    pub const fn pages(self) -> Pages {
        Pages { first: self.base, end: self.base.saturating_add(self.len) }
    }
}

/// 両端を含む範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    /// 最初の番地。
    pub first: u32,
    /// 最後の番地。
    pub last: u32,
}

impl Ends {
    /// 範囲のバイト数 (`u64::from` は定数の中では呼べないので u32 で数え、使う所で広げる)。
    ///
    /// # 契約
    /// - 前: `first <= last` で、`last - first` は `u32::MAX` より小さい @caller
    /// - 後: `last - first + 1` @test(tests::ends_count_both_ends)
    #[must_use]
    pub const fn len(self) -> u32 {
        self.last.wrapping_sub(self.first).wrapping_add(1)
    }

    /// 範囲が空になることは無い。
    ///
    /// # 契約
    /// - 後: 常に偽 @test(tests::ends_count_both_ends)
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }
}

/// `first` から 32 ビットの空間の終わりまでのバイト数。
///
/// # 契約
/// - 前: `first` は 0 でない @caller
/// - 後: `2^32 - first` @test(tests::the_rest_of_the_space_reaches_its_top)
#[must_use]
pub fn above(first: u32) -> u64 {
    u64::from(first.wrapping_neg())
}

/// `addr` を含むページの先頭。
///
/// # 契約
/// - 後: `addr` 以下で最も大きいページの倍数 @test(tests::a_page_start_is_at_or_below)
#[must_use]
pub fn page_of(addr: u64) -> u64 {
    addr & !u64::from(PAGE.wrapping_sub(1))
}

/// 長さの和。
///
/// # 契約
/// - 後: 和。32 ビットを超えれば `u32::MAX` @test(tests::totals_saturate)
#[must_use]
pub fn total(lens: impl IntoIterator<Item = u32>) -> u32 {
    lens.into_iter().fold(0u32, u32::saturating_add)
}

/// 個数の和。
///
/// # 契約
/// - 後: 和。収まらなければ `usize::MAX` @test(tests::totals_saturate)
#[must_use]
pub fn total_count(counts: impl IntoIterator<Item = usize>) -> usize {
    counts.into_iter().fold(0usize, usize::saturating_add)
}

/// `len` バイトの確保の `into` の位置から `size` バイトが、確保の終わりを越えないか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Within {
    /// 確保の長さ。
    pub len: u32,
    /// 始まりの位置。
    pub into: u32,
    /// 大きさ。
    pub size: u32,
}

impl Within {
    /// 収まるか。
    ///
    /// # 契約
    /// - 後: `into <= len` で `size <= len - into` のときだけ真 @test(tests::a_piece_fits_up_to_the_end)
    #[must_use]
    pub const fn fits(self) -> bool {
        match self.len.checked_sub(self.into) {
            Some(rest) => self.size <= rest,
            None => false,
        }
    }
}

/// 見え方を置く途中の位置。`at` は見え方の先頭からのバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
    /// 見え方の先頭の番地。
    pub base: u32,
    /// 写像の中の、見え方の先頭の位置。
    pub offset: u32,
    /// 見え方の長さ (ページの倍数)。
    pub len: u32,
    /// 今の位置 (ページの倍数、`len` より小さい)。
    pub at: u32,
}

/// 確定しているかどうかが同じページの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 並びの先頭の番地。
    pub addr: u32,
    /// 並びのバイト数。
    pub len: u32,
    /// 写像の中の位置。
    pub backing: u32,
    /// 確定しているか。
    pub committed: bool,
    /// 次の並びの、見え方の先頭からの位置。
    pub next: u32,
}

impl Walk {
    /// `at` から、`committed` (写像の中の位置を受ける) の答えが同じページの並び。
    ///
    /// # 契約
    /// - 前: `at < len` で、どちらもページの倍数 @caller
    /// - 後: 並びは `at` のページと答えが同じページだけを含み、`len` か答えの違うページの前で終わる @test(tests::runs_cover_the_view_and_alternate)
    #[must_use]
    pub fn run(self, committed: impl Fn(u32) -> bool) -> Run {
        let first = committed(self.offset.wrapping_add(self.at));
        let mut end = self.at.wrapping_add(PAGE);
        while end < self.len && committed(self.offset.wrapping_add(end)) == first {
            end = end.wrapping_add(PAGE);
        }
        Run { addr: self.base.wrapping_add(self.at), len: end.wrapping_sub(self.at), backing: self.offset.wrapping_add(self.at), committed: first, next: end }
    }
}

/// 見え方の中のページの、写像の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 見え方の先頭の番地。
    pub base: u32,
    /// 写像の中の、見え方の先頭の位置。
    pub offset: u32,
    /// 見え方の長さ。
    pub len: u32,
}

impl Seen {
    /// `page` の番地のページが写像のどこを見せるか。
    ///
    /// # 契約
    /// - 前: `page` は見え方の中 @caller
    /// - 後: `offset + (page - base)` @test(tests::a_place_and_its_address_agree)
    #[must_use]
    pub const fn place(self, page: u32) -> u32 {
        self.offset.wrapping_add(page.wrapping_sub(self.base))
    }

    /// 写像の位置 `place` を見せる番地。
    ///
    /// # 契約
    /// - 拒む: この見え方が `place` を見せていなければ `None`
    /// - 後: [`Seen::place`] の逆 @test(tests::a_place_and_its_address_agree)
    #[must_use]
    pub const fn address_of(self, place: u32) -> Option<u32> {
        match place.checked_sub(self.offset) {
            Some(within) if within < self.len => Some(self.base.wrapping_add(within)),
            Some(_) | None => None,
        }
    }
}

/// 先頭 `base` から `offset` バイト先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    /// 先頭の番地。
    pub base: u32,
    /// 先頭からのバイト数。
    pub offset: u32,
}

impl At {
    /// 番地。
    ///
    /// # 契約
    /// - 後: `base + offset` (2^32 を法とする) @test(tests::an_offset_lands_after_the_base)
    #[must_use]
    pub const fn address(self) -> u32 {
        self.base.wrapping_add(self.offset)
    }
}

impl At {
    /// `base` から `offset` バイト手前の番地。
    ///
    /// # 契約
    /// - 後: `base - offset` (2^32 を法とする) @test(tests::an_offset_lands_after_the_base)
    #[must_use]
    pub const fn back(self) -> u32 {
        self.base.wrapping_sub(self.offset)
    }
}

/// `base` から 4 バイトの語を `index` 個先へ進んだ番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indexed {
    /// 先頭の番地。
    pub base: u32,
    /// 語の番号。
    pub index: u32,
}

impl Indexed {
    /// 番地。
    ///
    /// # 契約
    /// - 後: `base + 4 * index` (2^32 を法とする) @test(tests::words_are_four_bytes_apart)
    #[must_use]
    pub const fn address(self) -> u32 {
        self.base.wrapping_add(self.index.wrapping_mul(4))
    }

    /// 語の幅が `word` の表の番地。
    ///
    /// # 契約
    /// - 後: `base + word.size() * index` (2^32 を法とする) @test(tests::words_are_their_width_apart)
    #[must_use]
    pub const fn address_in(self, word: Word) -> u32 {
        self.base.wrapping_add(self.index.wrapping_mul(word.size()))
    }
}

/// 64 ビットの番地の、先頭からの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wide {
    /// 先頭の番地。
    pub base: u64,
    /// 先頭からのバイト数。
    pub offset: u64,
}

impl Wide {
    /// `base + offset` の番地。
    ///
    /// # 契約
    /// - 後: `base + offset` (2^64 を法とする) @test(tests::wide_offsets_go_both_ways)
    #[must_use]
    pub const fn address(self) -> u64 {
        self.base.wrapping_add(self.offset)
    }

    /// `base - offset` の番地。
    ///
    /// # 契約
    /// - 後: `base - offset` (2^64 を法とする) @test(tests::wide_offsets_go_both_ways)
    #[must_use]
    pub const fn back(self) -> u64 {
        self.base.wrapping_sub(self.offset)
    }
}

#[cfg(test)]
mod tests;
