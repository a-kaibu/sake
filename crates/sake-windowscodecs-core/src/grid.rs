//! 行の並ぶ画素のブロックの、番地と長さの計算。

use sake_image::{Format, Rect};
use sake_num::{Absent, OrAbsent};

#[cfg(test)]
mod tests;

/// ゲストのメモリに一定の幅で行の並ぶ画素のブロック。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    /// 一行目の番地。
    pub at: u32,
    /// 行の幅 (バイト)。
    pub stride: u32,
}

impl Grid {
    /// `y` 行目の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットの番地の計算 (あふれは回る) @test(rows_are_a_stride_apart)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn row(self, y: u32) -> u32 {
        self.at.wrapping_add(self.stride.wrapping_mul(y))
    }

    /// 各行の `across` バイト目から始まるブロック。
    ///
    /// # 契約
    /// - 後: 行の幅は変えず、番地だけを 32 ビットで進める @test(rows_are_a_stride_apart)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub const fn shifted(self, across: u32) -> Grid {
        Grid { at: self.at.wrapping_add(across), stride: self.stride }
    }

    /// 一行目から `size` バイトが、番地の終わりを越えるか。
    ///
    /// # 契約
    /// - 後: 番地と `size` の和が 32 ビットに収まらなければ真 @test(rows_are_a_stride_apart)
    ///
    /// 篩型で絞らない: 番地と数はどの値でも
    #[must_use]
    pub const fn overruns(self, size: u32) -> bool {
        self.at.checked_add(size).is_none()
    }

    /// `height` 行の占めるバイト数。
    ///
    /// # 契約
    /// - 後: 行の幅と行の数の積 (あふれない) @test(rows_are_a_stride_apart)
    #[must_use]
    pub fn area(self, height: u32) -> u64 {
        u64::from(self.stride).wrapping_mul(u64::from(height))
    }

    /// `height` 行の占めるバイト数の、下の 32 ビット。
    ///
    /// # 契約
    /// - 後: [`Grid::area`] の下の 32 ビット @test(rows_are_a_stride_apart)
    ///
    /// 篩型で絞らない: 行の数はどの値でも
    #[must_use]
    pub const fn wrapped_area(self, height: u32) -> u32 {
        self.stride.wrapping_mul(height)
    }
}

/// `row` バイトの行の、最後のバイトの行の初めからの位置。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 長さより一つ前 (空の行は 0) @test(the_last_byte_of_a_row_keeps_the_bits_outside)
///
/// 篩型で絞らない: 長さはどの値でも (拒む)
#[must_use]
pub fn last_byte(row: usize) -> Option<u32> {
    u32::try_from(row.saturating_sub(1)).ok()
}

/// 行の最後のバイトの、画素の外に残すビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tail {
    /// 置き場の元のバイト。
    pub old: u8,
    /// 残すビット。
    pub kept: u8,
}

impl Tail {
    /// 書く画素のバイト `new` に、残すビットを重ねる。
    ///
    /// # 契約
    /// - 後: 残すビットは元のまま、ほかは `new` @test(the_last_byte_of_a_row_keeps_the_bits_outside)
    ///
    /// 篩型で絞らない: バイトはどの値でも
    #[must_use]
    pub const fn over(self, new: u8) -> u8 {
        (new & !self.kept) | (self.old & self.kept)
    }
}

/// 行の中の、ある列の画素の始まる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    /// 画素の始まりを含むバイトの、行の初めからの位置。
    pub byte: u64,
    /// そのバイトの中で前にある画素の数。画素が一バイト以上なら 0。
    pub inner: u32,
    /// 画素がバイトの初めから始まるか。
    pub aligned: bool,
}

/// 形式 `format` の行の、列 `x` の画素の始まる所。
///
/// # 契約
/// - 後: `x` 画素の前のビット数から求めた所 @test(a_column_starts_after_the_pixels_before_it)
///
/// 篩型で絞らない: 列はどの値でも
#[must_use]
pub fn column(format: Format, x: u32) -> Column {
    let bits = u32::from(format.bits());
    let before = u64::from(x).wrapping_mul(u64::from(bits));
    let inner = 8_u32.checked_div(bits).and_then(|each| x.checked_rem(each)).absent(Absent::DividedByZero, 0);
    Column { byte: before / 8, inner, aligned: before % 8 == 0 }
}

/// 矩形の占める行。
///
/// # 契約
/// - 後: `y` から `height` 行 (32 ビットに収まる所まで) @test(a_rectangle_covers_its_rows_and_columns)
///
/// 篩型で絞らない: 矩形はどれでも
#[must_use]
pub const fn lines(rect: Rect) -> core::ops::Range<u32> {
    rect.y..rect.y.saturating_add(rect.size.height)
}

/// 矩形の右端の次の列。
///
/// # 契約
/// - 後: `x` と `width` の和 (32 ビットに収まる所まで) @test(a_rectangle_covers_its_rows_and_columns)
///
/// 篩型で絞らない: 矩形はどれでも
#[must_use]
pub const fn end_column(rect: Rect) -> u32 {
    rect.x.saturating_add(rect.size.width)
}
