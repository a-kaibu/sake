//! 絵のパレット。

#[cfg(kani)]
mod proofs;

use crate::guest::host_len;
use crate::win::gdiplus::image::convert::Color;
use crate::win::gdiplus::image::format::PixelFormat;

/// 1 ビットの並びの初めのパレットの印 (PaletteFlagsGrayScale)。
const GRAY: u32 = 2;
/// 8 ビットの並びの初めのパレットの印 (PaletteFlagsHalftone)。
const HALFTONE: u32 = 4;
/// 4 ビットの並びの初めの色。8 ビットの並びの初めの 16 色も同じ。
const VGA: [u32; 16] = [
    0xff00_0000, 0xff80_0000, 0xff00_8000, 0xff80_8000, 0xff00_0080, 0xff80_0080, 0xff00_8080, 0xff80_8080, 0xffc0_c0c0, 0xffff_0000, 0xff00_ff00, 0xffff_ff00,
    0xff00_00ff, 0xffff_00ff, 0xff00_ffff, 0xffff_ffff,
];
/// 8 ビットの並びの初めのパレットの、色の立方体の始まり。[`VGA`] との間は 0。
const CUBE: usize = 40;
/// パレットに無い番号の色。
const MISSING: u32 = 0xff00_0000;
/// 色を選ぶ前に色ごとに残す、上のビットの数の 2 のべき (16 段)。
const STEPS: usize = 16;

/// パレット。色の無いパレットは、パレットの無い絵を表す。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::win::gdiplus) struct Palette {
    /// 印 (`PaletteFlags`)。確かめずに持つ。
    pub(in crate::win::gdiplus) flags: u32,
    /// 色 (ARGB)。
    pub(in crate::win::gdiplus) colors: Vec<u32>,
}

impl Palette {
    /// 並び `format` の新しい絵のパレット。
    ///
    /// # 契約
    /// - 後: 1 ビットは黒と白、4 ビットは 16 色、8 ビットは 16 色・24 個の 0・一辺 6 段の立方体。他の並びでは色が無い @test(sake::guests gdipbmp::the_default_host_matches_windows)
    pub(in crate::win::gdiplus) fn of(format: PixelFormat) -> Palette {
        match format {
            PixelFormat::Index1 => Palette { flags: GRAY, colors: vec![0xff00_0000, 0xffff_ffff] },
            PixelFormat::Index4 => Palette { flags: 0, colors: VGA.to_vec() },
            PixelFormat::Index8 => {
                let mut colors = VGA.to_vec();
                colors.resize(CUBE, 0);
                let steps = [0u8, 0x33, 0x66, 0x99, 0xcc, 0xff];
                for red in steps {
                    for green in steps {
                        colors.extend(steps.map(|blue| u32::from_le_bytes([blue, green, red, 0xff])));
                    }
                }
                Palette { flags: HALFTONE, colors }
            }
            PixelFormat::Undefined
            | PixelFormat::Gray16
            | PixelFormat::Rgb555
            | PixelFormat::Rgb565
            | PixelFormat::Argb1555
            | PixelFormat::Rgb24
            | PixelFormat::Rgb32
            | PixelFormat::Argb32
            | PixelFormat::Pargb32
            | PixelFormat::Rgb48
            | PixelFormat::Argb64
            | PixelFormat::Pargb64
            | PixelFormat::Cmyk32 => Palette::default(),
        }
    }

    /// 番号 `index` の色。
    ///
    /// # 契約
    /// - 後: パレットに無い番号なら不透明な黒 @test(sake::guests gdipbusy::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u8) -> Color)]
    pub(in crate::win::gdiplus) fn color(&self, index: u8) -> Color {
        self.colors.get(usize::from(index)).unwrap_or(&MISSING).to_le_bytes()
    }

    /// 並び `format` の画素に書く、色 `color` に最も近い色の番号。
    ///
    /// # 契約
    /// - 拒む: パレットの色の数が、並びの表せる番号の数より多ければ `None`
    /// - 後: `color` を色ごとに上の 4 ビットへ切って 17 倍した値から、赤・緑・青の差と、パレットの色の不透明度の 255 からの差の、二乗の和が最も小さい色の番号。同じなら小さい番号で、`color` の不透明度は見ない @kani(gdiplus_nearest_color) @test(sake::guests gdipnear::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 色の値はどの値でも
    #[flux_rs::spec(fn(&Self, PixelFormat, Color) -> Option<u8>)]
    pub(in crate::win::gdiplus) fn nearest(&self, format: PixelFormat, color: Color) -> Option<u8> {
        if 1u32.checked_shl(format.bits()).is_some_and(|most| self.colors.len() > host_len(most)) {
            return None;
        }
        let cut = color.map(|value| (value >> 4).wrapping_mul(17));
        let mut best = (u32::MAX, 0u8);
        for (index, entry) in (0u8..=255).zip(&self.colors) {
            let away = distance(cut, entry.to_le_bytes());
            if away < best.0 {
                best = (away, index);
            }
        }
        Some(best.1)
    }
}

/// 不透明とみなした色と、パレットの色の、四つの値の差の二乗の和。
///
/// # 契約
/// - 後: 青・緑・赤の差と、パレットの色の不透明度の 255 からの差の、二乗の和 @kani(gdiplus_nearest_color)
///
/// 篩型で絞らない: 色の値はどの値でも
#[flux_rs::spec(fn(Color, Color) -> u32)]
fn distance([blue, green, red, _]: Color, [b, g, r, a]: Color) -> u32 {
    let sides = [blue.abs_diff(b), green.abs_diff(g), red.abs_diff(r), u8::MAX.abs_diff(a)];
    sides.into_iter().map(square).fold(0, u32::wrapping_add)
}

/// 二乗。
///
/// # 契約
/// - 後: `value` の二乗 @kani(gdiplus_nearest_color)
///
/// 篩型で絞らない: 掛けるだけ
#[flux_rs::spec(fn(u8) -> u32)]
fn square(value: u8) -> u32 {
    let value = u32::from(value);
    value.wrapping_mul(value)
}

/// 上の 4 ビットずつの色ごとに一度だけ選んで覚える、[`Palette::nearest`]。
#[derive(Debug)]
pub(in crate::win::gdiplus) struct Chooser<'a> {
    /// 選ぶ先のパレット。
    palette: &'a Palette,
    /// 書く並び。
    format: PixelFormat,
    /// 選んだ番号。
    chosen: Vec<Option<u8>>,
}

impl Chooser<'_> {
    /// 並び `format` の画素に書く、`palette` の色を選ぶ表。
    ///
    /// # 契約
    /// - 後: まだ何も選んでいない
    pub(in crate::win::gdiplus) fn new(palette: &Palette, format: PixelFormat) -> Chooser<'_> {
        Chooser { palette, format, chosen: vec![None; STEPS.pow(3)] }
    }

    /// 色 `color` に最も近い色の番号。
    ///
    /// # 契約
    /// - 拒む: [`Palette::nearest`] の拒むもの
    /// - 後: [`Palette::nearest`] の答え @test(sake::guests gdipnear::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 色の値はどの値でも
    #[flux_rs::spec(fn(&mut Self, Color) -> Option<u8>)]
    pub(in crate::win::gdiplus) fn nearest(&mut self, color: Color) -> Option<u8> {
        let [blue, green, red, _] = color.map(|value| usize::from(value >> 4));
        let key = red << 8 | green << 4 | blue;
        if let Some(Some(index)) = self.chosen.get(key).copied() {
            return Some(index);
        }
        let index = self.palette.nearest(self.format, color)?;
        if let Some(empty) = self.chosen.get_mut(key) {
            *empty = Some(index);
        }
        Some(index)
    }
}
