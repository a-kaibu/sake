//! 画素の回転と反転 (GdipImageRotateFlip、guest/gdiprf.golden)。種類 0 から 7 は、時計回りの 90 度の倍数の回転の後で左右を反転するかを
//! 決める。

use sake_geom::{Point, Size};

/// 回転と反転の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn(u8);

impl Turn {
    /// `GdipImageRotateFlip` の種類。
    ///
    /// # 契約
    /// - 拒む: 8 以上は `None`
    /// - 後: 0 から 7 はそのままの種類 @proptest(sake_gdiplus_rules::pixel::tests::every_turn_moves_each_pixel_once)
    #[must_use]
    pub fn of(kind: u32) -> Option<Turn> {
        u8::try_from(kind).ok().filter(|kind| *kind < 8).map(Turn)
    }

    /// 何も変えないか。
    #[must_use]
    pub const fn keeps(self) -> bool {
        self.0 == 0
    }

    /// 幅と高さが入れ替わるか。
    #[must_use]
    pub const fn swaps(self) -> bool {
        self.0 & 1 != 0
    }

    /// 回した後の大きさ。
    #[must_use]
    pub const fn size(self, Size { width, height }: Size<u32>) -> Size<u32> {
        if self.swaps() { Size { width: height, height: width } } else { Size { width, height } }
    }

    /// 回した後の画素 `at` に来る、元の大きさ `size` の画素の位置。
    ///
    /// # 契約
    /// - 後: `at` が回した後の大きさの中なら、元の大きさの中の位置で、位置ごとに違う。外なら `None` @proptest(sake_gdiplus_rules::pixel::tests::every_turn_moves_each_pixel_once)
    #[must_use]
    pub fn source(self, Point { x, y }: Point<u32>, size: Size<u32>) -> Option<Point<u32>> {
        let turned = self.size(size);
        if x >= turned.width || y >= turned.height {
            return None;
        }
        let back = |length: u32, at: u32| length.checked_sub(1)?.checked_sub(at);
        let (x, y) = match self.0 {
            0 => (x, y),
            1 => (y, back(size.height, x)?),
            2 => (back(size.width, x)?, back(size.height, y)?),
            3 => (back(size.width, y)?, x),
            4 => (back(size.width, x)?, y),
            5 => (y, x),
            6 => (x, back(size.height, y)?),
            _ => (back(size.width, y)?, back(size.height, x)?),
        };
        Some(Point { x, y })
    }
}

/// 画素の行の中の一つの画素。
#[derive(Debug)]
pub struct Column<R> {
    /// 行のバイト。
    pub row: R,
    /// 左からの番号。
    pub x: u32,
}

/// 一画素が `bits` ビットの画素 `from` を `into` へ写す。1 と 4 ビットの画素はバイトの上の桁から並ぶ。
///
/// # 契約
/// - 後: `into` の画素だけが替わる。行の外なら何も替えずに `None` @proptest(sake_gdiplus_rules::pixel::tests::every_turn_moves_each_pixel_once)
#[must_use]
pub fn copy_pixel(bits: u32, from: Column<&[u8]>, into: Column<&mut [u8]>) -> Option<()> {
    let first = |x: u32| usize::try_from(u64::from(x).checked_mul(u64::from(bits))?.checked_div(8)?).ok();
    if bits >= 8 {
        let length = usize::try_from(bits.checked_div(8)?).ok()?;
        let read = from.row.get(first(from.x)?..)?.get(..length)?;
        into.row.get_mut(first(into.x)?..)?.get_mut(..length)?.copy_from_slice(read);
        return Some(());
    }
    // バイトの中の上の桁からの位置
    let shift = |x: u32| 8_u32.checked_sub(x.checked_mul(bits)?.checked_rem(8)?)?.checked_sub(bits);
    let mask = 1_u8.checked_shl(bits)?.checked_sub(1)?;
    let value = from.row.get(first(from.x)?)?.checked_shr(shift(from.x)?)? & mask;
    let held = into.row.get_mut(first(into.x)?)?;
    *held = (*held & !mask.checked_shl(shift(into.x)?)?) | value.checked_shl(shift(into.x)?)?;
    Some(())
}
