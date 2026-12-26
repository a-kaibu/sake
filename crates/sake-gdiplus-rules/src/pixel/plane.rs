//! メモリに並ぶ画素の、番地と大きさ。番地は 32 ビットで回る。

use crate::pixel::format::PixelFormat;
use sake_geom::{Point, Size};
use sake_save::Save;
use std::num::NonZeroU32;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// メモリに並ぶ画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Plane {
    /// 色の並び。
    #[save(1)]
    pub format: PixelFormat,
    /// 幅。
    #[save(2)]
    pub width: u32,
    /// 高さ。
    #[save(3)]
    pub height: u32,
    /// 行の幅 (バイト)。下から上へ並ぶ画素では負の数。
    #[save(4)]
    pub stride: u32,
    /// 始めの行の番地。
    #[save(5)]
    pub scan0: u32,
}

impl Plane {
    /// 番地 `bits` から下の行から順に並ぶ、大きさ `size` の不透明度を掛けた 32 ビットの色の画素。
    #[must_use]
    pub const fn upended(size: Size<u32>, bits: u32) -> Plane {
        let row = size.width.wrapping_mul(4);
        let scan0 = bits.wrapping_add(size.height.wrapping_sub(1).wrapping_mul(row));
        Plane { format: PixelFormat::Pargb32, width: size.width, height: size.height, stride: row.wrapping_neg(), scan0 }
    }

    /// 画素 `at` を含むバイトの番地と、そのバイトの中で前にある画素の数。
    ///
    /// # 契約
    /// - 後: 番地は 32 ビットで回る。画素が 8 ビット以上なら前にある画素は無い @kani(gdiplus_pixel_places)
    ///
    /// 篩型で絞らない: 位置はどの値でも (番地は 32 ビットで回る)
    #[must_use]
    pub fn byte_of(&self, at: Point<u32>) -> (u32, u32) {
        let bits = self.format.bits();
        let (bytes, before) = if bits < 8 { (at.x / self.format.in_byte(), at.x % self.format.in_byte()) } else { (at.x.wrapping_mul(bits / 8), 0) };
        (self.scan0.wrapping_add(at.y.wrapping_mul(self.stride)).wrapping_add(bytes), before)
    }

    /// 並んだ `count` 個の画素の占めるバイト数。
    ///
    /// # 契約
    /// - 後: 端のバイトを切り上げた数 @kani(gdiplus_pixel_places)
    ///
    /// 篩型で絞らない: 数はどの値でも (64 ビットで数える)
    #[must_use]
    pub fn span(&self, count: u32) -> usize {
        let bits = self.format.bits();
        if bits < 8 { length(count.div_ceil(self.format.in_byte().get())) } else { length(count).saturating_mul(length(bits / 8)) }
    }
}

/// 画素の並びを読むときの、最初の画素より前にバイトの中にある画素の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skipped(pub u32);

impl Skipped {
    /// `count` 個の画素を読むバイトの並びの中の、画素の数。
    #[must_use]
    pub const fn covering(self, count: u32) -> u32 {
        count.saturating_add(self.0)
    }

    /// `index` 番目の画素の、バイトの並びの中の番号。
    #[must_use]
    pub const fn at(self, index: u32) -> u32 {
        index.wrapping_add(self.0)
    }
}

/// 読む画素の数 `count` を、バイトの画素の数 `in_byte` の倍数に切り上げたもの。
#[must_use]
pub const fn whole_bytes(count: u32, in_byte: NonZeroU32) -> u32 {
    count.div_ceil(in_byte.get()).saturating_mul(in_byte.get())
}

/// 長方形の左上 `corner`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner(pub Point<u32>);

impl Corner {
    /// 上から `line` 行目の始まりの画素。
    #[must_use]
    pub const fn line(self, line: u32) -> Point<u32> {
        Point { x: self.0.x, y: self.0.y.wrapping_add(line) }
    }

    /// 左の端がバイトの境か。
    #[must_use]
    pub fn on_byte(self, in_byte: NonZeroU32) -> bool {
        self.0.x.checked_rem(in_byte.get()) == Some(0)
    }
}

/// 32 ビットの長さ。`usize` は 32 ビット以上。
fn length(count: u32) -> usize {
    match usize::try_from(count) {
        Ok(count) => count,
        Err(core::num::TryFromIntError { .. }) => usize::MAX,
    }
}

/// 大きさ `size` の画素を上から並べるときの、行の幅と全体のバイト数。
///
/// # 契約
/// - 拒む: 行のビット数か全体のバイト数が 32 ビットの正の整数に収まらなければ `None` @kani(gdiplus_pixel_places) @test(sake::guests gdipbusy::the_default_host_matches_windows)
/// - 後: 行の幅は、画素の入る最小の 4 の倍数
///
/// 篩型で絞らない: 大きさはゲストの値でどの値でも
#[must_use]
pub fn packed_size(format: PixelFormat, size: Size<u32>) -> Option<(u32, u32)> {
    let bits = i32::try_from(size.width).ok()?.checked_mul(format.bits().cast_signed())?.checked_add(31)?;
    let stride = (bits / 32).checked_mul(4)?;
    let size = stride.checked_mul(i32::try_from(size.height).ok()?)?;
    Some((stride.cast_unsigned(), size.cast_unsigned()))
}

/// 呼び元の画素の絵の作り方の引数の判定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// 作る。
    Fine,
    /// InvalidParameter を返す。
    Invalid,
    /// 幅か高さが負。
    Negative,
}

/// 呼び元の画素を使う絵の、幅・高さ `size` と行の幅 `stride` を確かめる。
///
/// # 契約
/// - 後: 幅か高さが 0、または行の幅が 4 の倍数でなければ [`Given::Invalid`]、他で幅か高さが負なら [`Given::Negative`]、他は [`Given::Fine`]
#[must_use]
pub fn given(size: Size<i32>, stride: u32) -> Given {
    if size.width == 0 || size.height == 0 || stride.checked_rem(4) != Some(0) {
        Given::Invalid
    } else if size.width < 0 || size.height < 0 {
        Given::Negative
    } else {
        Given::Fine
    }
}

/// `colors` 色のパレットを読むのに要る大きさ (バイト)。
///
/// # 契約
/// - 後: 印と数の 8 バイトと、一つにつき 4 バイトの色。色が無くても一つ分を足す
#[must_use]
pub fn palette_bytes(colors: usize) -> usize {
    colors.max(1).saturating_mul(4).saturating_add(8)
}
