//! 旗の抜き出しと、番地・長さ・量の計算。

#[cfg(test)]
mod tests;

use core::ops::Range;

use sake_num::Clamped;

/// 旗の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask(pub u32);

impl Mask {
    /// `value` のうち、この組の旗。
    ///
    /// # 契約
    /// - 後: 両方に立つビット @test(a_mask_splits_a_value)
    #[must_use]
    pub const fn kept(self, value: u32) -> u32 {
        value & self.0
    }

    /// `value` から、この組の旗を除いたもの。
    ///
    /// # 契約
    /// - 後: この組に無いビット @test(a_mask_splits_a_value)
    #[must_use]
    pub const fn cleared(self, value: u32) -> u32 {
        value & !self.0
    }

    /// `change` で変わるのがこの組の旗だけか。
    ///
    /// # 契約
    /// - 後: 前後の違うビットが全てこの組にあれば真 @test(a_change_stays_within_a_mask)
    #[must_use]
    pub const fn covers(self, Change { old, new }: Change) -> bool {
        self.cleared(old ^ new) == 0
    }
}

/// 値の変わる前と後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// 前。
    pub old: u32,
    /// 後。
    pub new: u32,
}

/// 値の下位のバイト。
///
/// # 契約
/// - 後: 下の 8 ビット @test(small_parts_of_a_value)
#[must_use]
pub const fn low_byte(value: u32) -> u32 {
    value & 0xFF
}

/// 番地が資源の番号 (MAKEINTRESOURCE) か。
///
/// # 契約
/// - 後: 上位の語が 0 なら真 @test(small_parts_of_a_value)
#[must_use]
pub const fn is_ordinal(address: u32) -> bool {
    address >> 16 == 0
}

/// 半分 (切り捨て)。
///
/// # 契約
/// - 後: 2 で割った商 @test(small_parts_of_a_value)
#[must_use]
pub const fn half(value: u32) -> u32 {
    value / 2
}

/// 奇数か。
///
/// # 契約
/// - 後: 下の 1 ビットが立てば真 @test(small_parts_of_a_value)
#[must_use]
pub const fn is_odd(value: u32) -> bool {
    value % 2 == 1
}

/// 量とそれに足す量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown {
    /// 元の量。
    pub base: u32,
    /// 足す量。
    pub by: u32,
}

impl Grown {
    /// 和。
    ///
    /// # 契約
    /// - 後: 端で止まる和 @test(amounts_saturate)
    #[must_use]
    pub const fn total(self) -> u32 {
        self.base.saturating_add(self.by)
    }
}

/// 量とそれから引く量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Less {
    /// 元の量。
    pub from: i32,
    /// 引く量。
    pub by: i32,
}

impl Less {
    /// 差。
    ///
    /// # 契約
    /// - 後: 端で止まる差 @test(amounts_saturate)
    #[must_use]
    pub const fn value(self) -> i32 {
        self.from.saturating_sub(self.by)
    }
}

/// モジュールの中の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rva {
    /// モジュールの基底。
    pub base: u32,
    /// 基底からの距離。
    pub offset: u32,
}

impl Rva {
    /// 番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る和 @test(an_address_wraps)
    #[must_use]
    pub const fn address(self) -> u32 {
        self.base.wrapping_add(self.offset)
    }
}

/// 同じ大きさの要素の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Items {
    /// 先頭の番地。
    pub base: u32,
    /// 一つの大きさ。
    pub size: u32,
}

impl Items {
    /// `index` 番目の番地。
    ///
    /// # 契約
    /// - 後: 先頭に番号と大きさの積を足す (32 ビットで回る) @test(an_address_wraps)
    #[must_use]
    pub const fn at(self, index: u32) -> u32 {
        Rva { base: self.base, offset: index.wrapping_mul(self.size) }.address()
    }
}

/// 始めと長さの区間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 始め。
    pub start: u32,
    /// 長さ。
    pub len: u32,
}

impl Span {
    /// 終わり。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 始めと長さの和 @test(a_span_ends_after_its_length)
    #[must_use]
    pub const fn end(self) -> Option<u32> {
        self.start.checked_add(self.len)
    }

    /// バイトの列の中の範囲。
    ///
    /// # 契約
    /// - 後: 始めから長さだけ (端で止まる) @test(a_span_ends_after_its_length)
    #[must_use]
    pub fn range(self) -> Range<usize> {
        let start = usize::clamped(u64::from(self.start));
        start..start.saturating_add(usize::clamped(u64::from(self.len)))
    }
}

/// 文字の並びの幅に、次の文字を足すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Advance {
    /// それまでの幅。
    pub width: i32,
    /// 次の文字の送り。
    pub advance: u16,
    /// 前の文字との字詰め。
    pub kern: i16,
}

impl Advance {
    /// 次の文字の後の幅。
    ///
    /// # 契約
    /// - 後: 幅に送りと字詰めを足す (端で止まる) @test(amounts_saturate)
    #[must_use]
    pub fn total(self) -> i32 {
        self.width.saturating_add(i32::from(self.advance)).saturating_add(i32::from(self.kern))
    }
}
