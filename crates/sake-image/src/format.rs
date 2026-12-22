//! 画素の形式。

/// 画素の形式。名前は画素のバイトの並びの順 (下の番地から) で、`P` は乗算済みの透明度。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Format {
    /// 1 ビットの白黒 (1 が白)。
    BlackWhite,
    /// 2 ビットの灰色。
    Gray2,
    /// 4 ビットの灰色。
    Gray4,
    /// 8 ビットの灰色。
    Gray8,
    /// 16 ビットの灰色。
    Gray16,
    /// 5 ビットずつの青・緑・赤。
    Bgr555,
    /// 5・6・5 ビットの青・緑・赤。
    Bgr565,
    /// 8 ビットずつの青・緑・赤。
    Bgr24,
    /// 8 ビットずつの赤・緑・青。
    Rgb24,
    /// 青・緑・赤と、意味の無い 1 バイト。
    Bgr32,
    /// 青・緑・赤・透明度。
    Bgra32,
    /// 透明度を掛けた青・緑・赤と、透明度。
    Pbgra32,
    /// 赤・緑・青と、意味の無い 1 バイト。
    Rgb32,
    /// 赤・緑・青・透明度。
    Rgba32,
    /// 透明度を掛けた赤・緑・青と、透明度。
    Prgba32,
    /// 16 ビットずつの赤・緑・青。
    Rgb48,
    /// 16 ビットずつの赤・緑・青・透明度。
    Rgba64,
    /// 8 ビットずつのシアン・マゼンタ・黄・黒。
    Cmyk32,
    /// 8 ビットの透明度だけ。
    Alpha8,
    /// パレットの番目。
    Index(Depth),
}

/// 1 バイト以下の画素のビット数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Depth {
    /// 1 ビット。
    One,
    /// 2 ビット。
    Two,
    /// 4 ビット。
    Four,
    /// 8 ビット。
    Eight,
}

impl Depth {
    /// 一つの画素のビット数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 @test(rows_round_up_to_bytes)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: v > 0 && v <= 8})]
    pub const fn bits(self) -> u8 {
        match self {
            Depth::One => 1,
            Depth::Two => 2,
            Depth::Four => 4,
            Depth::Eight => 8,
        }
    }

    /// 1 バイトに入る画素の数。
    ///
    /// # 契約
    /// - 後: 8 をビット数で割った数 @test(rows_round_up_to_bytes)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> usize{v: v > 0 && v <= 8})]
    pub(crate) const fn pixels(self) -> usize {
        match self {
            Depth::One => 8,
            Depth::Two => 4,
            Depth::Four => 2,
            Depth::Eight => 1,
        }
    }

    /// 画素の値のビットの面 (下のビットから)。
    ///
    /// # 契約
    /// - 後: 2 のビット数乗から 1 を引いた値 @test(rows_round_up_to_bytes)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8)]
    pub(crate) const fn mask(self) -> u8 {
        match self {
            Depth::One => 1,
            Depth::Two => 3,
            Depth::Four => 15,
            Depth::Eight => 255,
        }
    }
}

impl Format {
    /// 全ての形式。
    pub const ALL: [Format; 23] = [
        Format::BlackWhite,
        Format::Gray2,
        Format::Gray4,
        Format::Gray8,
        Format::Gray16,
        Format::Bgr555,
        Format::Bgr565,
        Format::Bgr24,
        Format::Rgb24,
        Format::Bgr32,
        Format::Bgra32,
        Format::Pbgra32,
        Format::Rgb32,
        Format::Rgba32,
        Format::Prgba32,
        Format::Rgb48,
        Format::Rgba64,
        Format::Cmyk32,
        Format::Alpha8,
        Format::Index(Depth::One),
        Format::Index(Depth::Two),
        Format::Index(Depth::Four),
        Format::Index(Depth::Eight),
    ];

    /// 一つの画素のビット数。
    ///
    /// # 契約
    /// - 後: 1 から 64 @test(rows_round_up_to_bytes)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: v > 0 && v <= 64})]
    pub const fn bits(self) -> u8 {
        match self {
            Format::BlackWhite => 1,
            Format::Gray2 => 2,
            Format::Gray4 => 4,
            Format::Gray8 | Format::Alpha8 => 8,
            Format::Gray16 | Format::Bgr555 | Format::Bgr565 => 16,
            Format::Bgr24 | Format::Rgb24 => 24,
            Format::Bgr32 | Format::Bgra32 | Format::Pbgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Cmyk32 => 32,
            Format::Rgb48 => 48,
            Format::Rgba64 => 64,
            Format::Index(depth) => depth.bits(),
        }
    }

    /// `width` 個の画素を詰めた一行のバイト数 (端数は切り上げ)。
    ///
    /// # 契約
    /// - 後: ビット数の積を 8 で割って切り上げた数 @kani(rows_hold_every_pixel)
    ///
    /// 篩型で絞らない: 幅はどの値でも (64 ビットで数える)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> u64)]
    pub fn row_bytes(self, width: u32) -> u64 {
        u64::from(width).wrapping_mul(u64::from(self.bits())).div_ceil(8)
    }

    /// 灰色だけを持つ 8 ビット以下の形式か。
    ///
    /// # 契約
    /// - 後: 白黒と 2・4・8 ビットの灰色だけ真 @test(rows_round_up_to_bytes)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(crate) const fn is_small_gray(self) -> bool {
        matches!(self, Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8)
    }
}

#[cfg(kani)]
mod proofs {
    //! 行の長さの Kani の証明。

    use super::Format;

    /// 一行のバイト数は、全ての画素のビットが入り、一つ少ないと入らない。
    #[kani::proof]
    #[kani::unwind(24)]
    fn rows_hold_every_pixel() {
        let width: u32 = kani::any();
        for format in Format::ALL {
            let (bits, bytes) = (u128::from(width) * u128::from(format.bits()), u128::from(format.row_bytes(width)));
            assert!(bytes * 8 >= bits && (bytes == 0 || (bytes - 1) * 8 < bits));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Depth, Format};

    #[test]
    fn rows_round_up_to_bytes() {
        for format in Format::ALL {
            for width in 0..40_u32 {
                assert_eq!(format.row_bytes(width), (u64::from(width) * u64::from(format.bits())).div_ceil(8), "{format:?} {width}");
            }
        }
        for depth in [Depth::One, Depth::Two, Depth::Four, Depth::Eight] {
            assert_eq!(usize::from(depth.bits()) * depth.pixels(), 8);
            assert_eq!(u32::from(depth.mask()), (1_u32 << depth.bits()) - 1);
        }
        let small: Vec<Format> = Format::ALL.into_iter().filter(|format| format.is_small_gray()).collect();
        assert_eq!(small, [Format::BlackWhite, Format::Gray2, Format::Gray4, Format::Gray8]);
    }
}
