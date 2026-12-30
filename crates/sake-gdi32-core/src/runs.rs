//! 字の並びの幅の足し方。

use crate::typeset::{self, Spacing};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 文字の間隔を足した幅: 負でも 1 を残す (幅 0 の文字は 0 のまま)。
///
/// # 契約
/// - 後: 間隔を足した幅 @test(sake::guests gdifont::the_default_host_matches_windows)
#[must_use]
pub fn kept_advance(Spacing { width, extra }: Spacing) -> i64 {
    width.saturating_add(extra).max(width.min(1))
}

/// 字の幅 `width` に、文字の間隔 `extra` を足した幅を、それまでの幅 `end` に足す。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 間隔が負でも、幅のある字は 1 画素は進む @kani(gdi_text_steps) @test(sake::guests textspan::the_default_host_matches_windows)
#[must_use]
pub fn stepped(end: i32, spacing: Spacing) -> Option<i32> {
    let step = kept_advance(spacing);
    i32::try_from(i64::from(end).checked_add(step)?).ok()
}

/// 幅の並び `ends` のうち、幅 `most` に収まる字の数。
///
/// # 契約
/// - 後: 頭から続けて `most` を超えない字の数 @kani(gdi_text_fit) @test(sake::guests textspan::the_default_host_matches_windows)
#[must_use]
pub fn fitting<T: Copy + Into<i64>>(ends: &[T], most: i32) -> usize {
    let mut count = 0usize;
    for end in ends {
        if (*end).into() > i64::from(most) {
            break;
        }
        count = count.saturating_add(1);
    }
    count
}

/// 左から字を置くときの、ここまでの幅。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Total(pub i32);

impl Total {
    /// 送り幅 `advance` の字を足した幅。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 和 @kani(gdi_total_plus)
    #[must_use]
    pub const fn plus(self, advance: i32) -> Option<Total> {
        match self.0.checked_add(advance) {
            Some(sum) => Some(Total(sum)),
            None => None,
        }
    }
}

/// 点の文字のフォントのペンの位置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pen(pub i64);

impl Pen {
    /// 進み `advance` だけ動かした位置。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 和 @kani(gdi_pen_plus)
    #[must_use]
    pub const fn plus(self, advance: i64) -> Option<Pen> {
        match self.0.checked_add(advance) {
            Some(at) => Some(Pen(at)),
            None => None,
        }
    }

    /// 字を一つ置いた後の位置。進みは [`typeset::spaced`]。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 前の位置に進みを足した位置 @kani(gdi_pen_forward) @test(sake::guests stockfont::the_default_host_matches_windows)
    #[must_use]
    pub const fn forward(self, spacing: Spacing) -> Option<Pen> {
        match self.0.checked_add(typeset::spaced(spacing)) {
            Some(at) => Some(Pen(at)),
            None => None,
        }
    }
}

/// `units` 単位の UTF-16 の文字列のバイト数。
///
/// # 契約
/// - 拒む: 溢れれば `None`
/// - 後: 単位の数の 2 倍 @kani(gdi_utf16_bytes) @test(sake::guests textspan::the_default_host_matches_windows)
#[must_use]
pub fn utf16_bytes(units: u32) -> Option<usize> {
    usize::try_from(units).ok()?.checked_mul(2)
}

/// 既定のフォントで測った文字列の幅と字の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plain {
    /// 字の幅の和。
    pub width: u32,
    /// 字の数。
    pub chars: u32,
}

impl Plain {
    /// 幅 `width` の字を一つ足した幅と字の数。
    ///
    /// # 契約
    /// - 後: 幅の和と、字の数に 1 を足した値の下の 32 ビット @kani(gdi_plain_with)
    #[must_use]
    pub const fn with(self, width: u32) -> Plain {
        Plain { width: self.width.wrapping_add(width), chars: self.chars.wrapping_add(1) }
    }

    /// 文字の間隔 `extra` を字の数だけ足した幅。
    ///
    /// # 契約
    /// - 後: 幅に間隔と字の数の積を足した値の下の 32 ビット @kani(gdi_plain_spaced) @test(sake::guests gditext::the_default_host_matches_windows)
    #[must_use]
    pub const fn spaced(self, extra: i32) -> i32 {
        self.width.wrapping_add(extra.cast_unsigned().wrapping_mul(self.chars)).cast_signed()
    }
}

/// 別のフォントの字 (測った表) の幅と、太字の合成か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Linked {
    /// 表の幅。
    pub base: u8,
    /// 太字の合成か。
    pub bold: bool,
}

/// 太字の合成なら 1 画素広げた幅。
///
/// # 契約
/// - 後: 表の幅に太字の分を足した値 @kani(gdi_linked_width) @test(sake::guests gdifont::the_default_host_matches_windows)
#[must_use]
pub fn linked_width(Linked { base, bold }: Linked) -> i64 {
    i64::from(base).wrapping_add(i64::from(bold))
}

/// 構造体の後ろの文字列の、ここまでのバイト数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Len(pub usize);

impl Len {
    /// `more` バイト足した数。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 和 @kani(gdi_len_plus)
    #[must_use]
    pub const fn plus(self, more: usize) -> Option<Len> {
        match self.0.checked_add(more) {
            Some(sum) => Some(Len(sum)),
            None => None,
        }
    }
}

/// `units` 単位の名前を NUL で終えた UTF-16 の文字列のバイト数。
///
/// # 契約
/// - 拒む: 溢れれば `None`
/// - 後: (単位の数 + 1) の 2 倍 @kani(gdi_wide_string_bytes) @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows)
#[must_use]
pub const fn wide_string_bytes(units: usize) -> Option<usize> {
    match units.checked_add(1) {
        Some(count) => count.checked_mul(2),
        None => None,
    }
}
