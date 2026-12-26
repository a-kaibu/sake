//! ゲストの番地と大きさの計算。値だけで決まる。

use sake_geom::{Rect, Size};

#[cfg(test)]
mod tests;

/// `base` から `step` ずつ進む番地。
#[derive(Clone, Copy, Debug)]
pub struct Stride {
    /// 0 番の番地。
    pub base: u32,
    /// 間隔。
    pub step: u32,
}

impl Stride {
    /// `index` 番の番地。32 ビットを越えたら下の 32 ビット (ゲストのポインタの足し算)。
    ///
    /// # 契約
    /// - 後: `(base + index * step) mod 2^32` @test(a_stride_wraps_like_guest_pointers)
    ///
    /// 篩型で絞らない: どの値でも定まる
    #[must_use]
    pub const fn at(self, index: u32) -> u32 {
        self.base.wrapping_add(index.wrapping_mul(self.step))
    }

    /// `index` 番の番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `base + index * step` @test(a_stride_wraps_like_guest_pointers)
    ///
    /// 篩型で絞らない: どの値でも (収まらなければ拒む)
    #[must_use]
    pub const fn checked(self, index: u32) -> Option<u32> {
        match index.checked_mul(self.step) {
            Some(skip) => self.base.checked_add(skip),
            None => None,
        }
    }
}

/// 行の間が `pitch` で、一行が `line` バイトの `height` 行。
#[derive(Clone, Copy, Debug)]
pub struct Rows {
    /// 行の始まりの間。
    pub pitch: u32,
    /// 一行のバイト数。
    pub line: u32,
    /// 行の数。
    pub height: u32,
}

impl Rows {
    /// 初めの行の始まりから終わりの行の終わりまでのバイト数。行が無くても一行分。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `(height - 1) * pitch + line` (`height` が 0 なら `line`) @test(rows_end_after_the_last_line)
    ///
    /// 篩型で絞らない: どの値でも (収まらなければ拒む)
    #[must_use]
    pub fn length(self) -> Option<u32> {
        let skip = u64::from(self.height.saturating_sub(1)).saturating_mul(u64::from(self.pitch));
        u32::try_from(skip.saturating_add(u64::from(self.line))).ok()
    }
}

/// 面の間が `pitch` で、[`Rows`] の面が `depth` 枚。
#[derive(Clone, Copy, Debug)]
pub struct Slices {
    /// 一枚の行の並び。
    pub rows: Rows,
    /// 面の始まりの間。
    pub pitch: u32,
    /// 面の数。
    pub depth: u32,
}

impl Slices {
    /// 初めの面の始まりから終わりの面の終わりまでのバイト数。面が無くても一枚分。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `(depth - 1) * pitch` と一枚の長さの和 (`depth` が 0 なら一枚の長さ) @test(slices_end_after_the_last_one)
    ///
    /// 篩型で絞らない: どの値でも (収まらなければ拒む)
    #[must_use]
    pub fn length(self) -> Option<u32> {
        let skip = u64::from(self.depth.saturating_sub(1)).saturating_mul(u64::from(self.pitch));
        u32::try_from(skip.saturating_add(u64::from(self.rows.length()?))).ok()
    }
}

/// 矩形の大きさ。右が左より小さければ幅は 0 (上下も同じ)。
///
/// # 契約
/// - 後: 右引く左と下引く上を 0 で止めた値 @test(an_extent_stops_at_zero)
///
/// 篩型で絞らない: どの値でも (下回れば 0)
#[must_use]
pub const fn extent(Rect { left, top, right, bottom }: Rect<u32>) -> Size<u32> {
    Size { width: right.saturating_sub(left), height: bottom.saturating_sub(top) }
}

/// 符号付きの矩形 (RECT) の大きさ。
///
/// # 契約
/// - 拒む: 右が左より小さい (下が上より小さい) と `None`
/// - 後: 右引く左と下引く上 @test(a_signed_extent_refuses_flipped_rectangles)
///
/// 篩型で絞らない: どの値でも (裏返しは拒む)
#[must_use]
pub fn signed_extent(Rect { left, top, right, bottom }: Rect<u32>) -> Option<Size<u32>> {
    let width = right.cast_signed().saturating_sub(left.cast_signed());
    let height = bottom.cast_signed().saturating_sub(top.cast_signed());
    Some(Size { width: u32::try_from(width).ok()?, height: u32::try_from(height).ok()? })
}

/// 語 `words` 個のバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: `words * 4` @test(words_take_four_bytes_each)
///
/// 篩型で絞らない: どの個数でも (収まらなければ拒む)
#[must_use]
pub fn dword_length(words: usize) -> Option<u32> {
    u32::try_from(words).ok()?.checked_mul(4)
}
