//! メモリに並ぶ画素の、番地と大きさ。番地は 32 ビットで回る。

use crate::pixel::format::PixelFormat;
use sake_geom::{Point, Size};
use sake_save::Save;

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
