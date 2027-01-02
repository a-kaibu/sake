//! 画像の並びの画素の色の計算。

use sake_num::Clamped;
use sake_raster::color::Rgb;
use sake_raster::geom::Point;

/// 画素の上の 8 ビット。
pub const TOP: u32 = 0xFF00_0000;

/// 背景の色が無い印。
pub const CLR_NONE: u32 = 0xFFFF_FFFF;

/// 帯の、透ける画素の色 (背景の色。無ければ黒)。
///
/// # 契約
/// - 後: 背景の色の下の 24 ビットの色。CLR_NONE なら黒 @kani(imagelist_under) @test(sake::guests imageops::the_default_host_matches_windows)
#[must_use]
pub const fn under(background: u32) -> Rgb {
    if background == CLR_NONE {
        return Rgb { red: 0, green: 0, blue: 0 };
    }
    let [red, green, blue, _] = background.to_le_bytes();
    Rgb { red, green, blue }
}

/// 枠の中の位置 `at` の画素 `image` (帯の外は `None`) に前の色 `fore` を混ぜた値。`veiled` はマスクが白い画素。
///
/// # 契約
/// - 後: 帯の外は前の色 (上の 8 ビットは 0)。マスクが黒く、横と縦の和が偶数なら、上の 8 ビットは画像のままで前の色。他は画像のまま @kani(imagelist_speckled) @test(sake::guests imageextra::the_default_host_matches_windows)
#[must_use]
pub const fn speckled(Point { x, y }: Point<u32>, image: Option<u32>, veiled: bool, fore: Rgb) -> u32 {
    let color = u32::from_le_bytes([fore.blue, fore.green, fore.red, 0]);
    match image {
        None => color,
        Some(image) if !veiled && (x ^ y) & 1 == 0 => image & TOP | color,
        Some(image) => image,
    }
}

/// 画素の上の 8 ビットを 0 にする。
///
/// # 契約
/// - 後: 下の 24 ビットは同じで、上の 8 ビットは 0 @test(sake-comctl32-core::pixels tests::clearing_the_top_keeps_the_colour)
#[must_use]
pub const fn cleared(pixel: u32) -> u32 {
    pixel & !TOP
}

/// 帯の位置 `at` のマスクの画素 `old` を、一つおきに白くした画素。
///
/// # 契約
/// - 後: 横と縦の和が偶数なら `old`、奇数なら白 (上の 8 ビットは 0) @test(sake-comctl32-core::pixels tests::screening_whitens_every_other_pixel)
#[must_use]
pub const fn screen(Cell { x, y }: Cell, old: u32) -> u32 {
    if (x ^ y) & 1 == 0 { old } else { !TOP }
}

/// アイコンを重ねる下の画素 (青・緑・赤・上の 8 ビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Back(pub [u8; 4]);

/// 透ける画素の色 `color` と下の画素の排他的論理和。
///
/// # 契約
/// - 後: バイトごとの排他的論理和 @test(sake-comctl32-core::pixels tests::xoring_twice_restores_the_colour)
#[must_use]
pub const fn xored(color: [u8; 4], Back(back): Back) -> [u8; 4] {
    (u32::from_le_bytes(color) ^ u32::from_le_bytes(back)).to_le_bytes()
}

/// ImageList_Create の印のうち、帯の色の形を決めるもの。
///
/// # 契約
/// - 後: 下の 8 ビットから ILC_MASK (1) を除いた値 @test(sake-comctl32-core::pixels tests::colour_bits_drop_only_the_mask_flag)
#[must_use]
pub const fn colour_bits(flags: u32) -> u32 {
    flags & 0xFE
}

/// 作った並びが覚える印 `flags`。色の形を指さない印は 4 ビット (ILC_COLOR4) になる (Windows 実機 guest/imagewrite.golden)。
///
/// # 契約
/// - 後: 色の形が 0 なら 4 を足し、他はそのまま @test(sake::guests imagewrite::the_default_host_matches_windows)
#[must_use]
pub const fn stored_flags(flags: u32) -> u32 {
    if colour_bits(flags) == 0 { flags | 4 } else { flags }
}

/// ImageList_AddMasked の、左上の画素の色を透かす指定。
pub const CLR_DEFAULT: u32 = 0xFF00_0000;

/// ImageList_AddMasked が透かす画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// 元のビットマップの左上の画素と同じ画素。
    TopLeft,
    /// この生の値 (0xAARRGGBB) の画素。上の 8 ビットも比べる。
    Raw(u32),
    /// どの画素も透かさない (CLR_NONE)。
    Never,
}

impl Key {
    /// ImageList_AddMasked の色の引数 `color` (0x00BBGGRR・CLR_DEFAULT・CLR_NONE) の透かし方。
    ///
    /// # 契約
    /// - 拒む: 上の 8 ビットが 0 でない他の値 (測っていない) は `None`
    /// - 後: 0x00BBGGRR は赤と青を入れ替えた生の値 @test(sake-comctl32-core::pixels tests::a_colour_key_matches_only_its_colour) @test(sake::guests imagemasked::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(color: u32) -> Option<Self> {
        match color {
            CLR_DEFAULT => Some(Self::TopLeft),
            CLR_NONE => Some(Self::Never),
            _ => match color.to_le_bytes() {
                [red, green, blue, 0] => Some(Self::Raw(u32::from_le_bytes([blue, green, red, 0]))),
                _ => None,
            },
        }
    }

    /// 左上の画素が `first` のビットマップで、画素 `pixel` を透かすか。
    ///
    /// # 契約
    /// - 後: 比べる値 (左上の画素なら上の 8 ビットを落とした値) と `pixel` が全ての 32 ビットで等しければ真 @test(sake-comctl32-core::pixels tests::a_colour_key_matches_only_its_colour) @test(sake::guests imagemasked::the_default_host_matches_windows)
    #[must_use]
    pub const fn hides(self, Corner(first): Corner, pixel: u32) -> bool {
        match self {
            // 左上の色は GetPixel の値 (上の 8 ビットが 0) なので、上の 8 ビットのある画素は一つも当たらない。
            Self::TopLeft => pixel == first & !TOP,
            Self::Raw(key) => pixel == key,
            Self::Never => false,
        }
    }
}

/// ビットマップの左上の画素の生の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner(pub u32);

/// ビットマップの中の画素の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// 左からの画素の数。
    pub x: u32,
    /// 上からの行の数。
    pub y: u32,
}

/// ImageList_AddMasked の元のビットマップのうち、透かす画素の印。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hidden {
    width: u32,
    marks: Vec<bool>,
}

impl Hidden {
    /// 幅 `width` の行の順の画素 `pixels` (左上が先頭) の、`key` の透かす画素。
    ///
    /// # 契約
    /// - 拒む: 左上の画素が無ければ `None`
    /// - 後: 画素と同じ順の印 @test(sake-comctl32-core::pixels tests::hidden_pixels_are_the_keyed_ones) @test(sake::guests imagemasked::the_default_host_matches_windows)
    #[must_use]
    pub fn new(width: u32, pixels: &[Option<u32>], key: Key) -> Option<Self> {
        let corner = Corner(pixels.first().copied().flatten()?);
        let marks = pixels.iter().map(|pixel| pixel.is_some_and(|pixel| key.hides(corner, pixel))).collect();
        Some(Self { width, marks })
    }

    /// 位置 (`x`, `y`) の画素を透かすか。
    ///
    /// # 契約
    /// - 後: その位置の印。ビットマップの外は偽 @test(sake-comctl32-core::pixels tests::hidden_pixels_are_the_keyed_ones)
    #[must_use]
    pub fn at(&self, Cell { x, y }: Cell) -> bool {
        if x >= self.width {
            return false;
        }
        let index = u64::from(y).saturating_mul(u64::from(self.width)).saturating_add(u64::from(x));
        usize::try_from(index).ok().and_then(|index| self.marks.get(index)) == Some(&true)
    }
}

/// 上の 8 ビットを掛けた色の画素。
///
/// # 契約
/// - 後: 上の 8 ビット a に対して各色が `色 * a / 255` (切り捨て)。上の 8 ビットは変えない @kani(imagelist_icon_scaled) @test(sake::guests iconlist::the_default_host_matches_windows)
#[must_use]
pub fn scaled(color: [u8; 4]) -> [u8; 4] {
    let [blue, green, red, top] = color;
    let part = |value: u8| u8::clamped(u32::from(value).saturating_mul(u32::from(top)) / 255);
    [part(blue), part(green), part(red), top]
}

#[cfg(test)]
mod tests;
