//! パレットと、決まったパレット、色から最も近い色の番目への表。

mod optimal;
#[cfg(test)]
mod tests;

use crate::{Depth, Format};

pub use self::optimal::Census;

/// 青・緑・赤・透明度の 1 バイトずつの画素。色の語 (0xAARRGGBB) のリトルエンディアンの並び。
pub(crate) type Pixel = [u8; 4];

/// 不透明な黒。パレットの外の番目の色でもある。
pub(crate) const BLACK: Pixel = [0, 0, 0, 255];

/// Windows が持つ決まったパレット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Predefined {
    /// 黒と白。
    BlackWhite,
    /// 三原色を 2 段ずつと、残りの 8 色。
    Halftone8,
    /// 三原色を 3 段ずつと、明るい灰色。
    Halftone27,
    /// 三原色を 4 段ずつと、残りの 8 色。
    Halftone64,
    /// 三原色を 5 段ずつと、明るい灰色。
    Halftone125,
    /// 三原色を 6 段ずつと、残りの 8 色。
    Halftone216,
    /// 赤と青を 6 段、緑を 7 段。
    Halftone252,
    /// 赤と緑を 8 段、青を 4 段。
    Halftone256,
    /// 4 段の灰色。
    Gray4,
    /// 16 段の灰色。
    Gray16,
    /// 256 段の灰色。
    Gray256,
}

/// 16 色の標準の色のうち、三原色の有無だけの 8 色でないもの。ハーフトーンのパレットは、段の中に無いものをこの順に足す。
const EXTRAS: [u32; 8] = [0xffc0_c0c0, 0xff80_8080, 0xff80_0000, 0xff00_8000, 0xff00_0080, 0xff80_8000, 0xff80_0080, 0xff00_8080];

/// 256 色までの色 (0xAARRGGBB) の並び。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    colors: Vec<u32>,
    predefined: Option<Predefined>,
}

/// `count` 段の `at` 番目の明るさ (0 から 255 を等分し、最も近い整数)。
///
/// # 契約
/// - 後: 0 番目は 0、最後は 255 @test(predefined_palettes_are_the_measured_ones)
///
/// 篩型で絞らない: 段の数は呼ぶ側の定数
#[flux_rs::spec(fn(u32, u32) -> u32)]
fn level(at: u32, count: u32) -> u32 {
    let steps = count.saturating_sub(1).max(1);
    at.wrapping_mul(510).wrapping_add(steps).checked_div(steps.wrapping_mul(2)).unwrap_or(0)
}

impl Predefined {
    /// 赤・緑・青の段の数。灰色のパレットは `None`。
    ///
    /// # 契約
    /// - 拒む: 灰色と白黒のパレットは `None`
    /// - 後: ハーフトーンなら段の数 @test(predefined_palettes_are_the_measured_ones)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> Option<(u32, u32, u32)>)]
    pub(crate) const fn cube(self) -> Option<(u32, u32, u32)> {
        match self {
            Predefined::BlackWhite | Predefined::Gray4 | Predefined::Gray16 | Predefined::Gray256 => None,
            Predefined::Halftone8 => Some((2, 2, 2)),
            Predefined::Halftone27 => Some((3, 3, 3)),
            Predefined::Halftone64 => Some((4, 4, 4)),
            Predefined::Halftone125 => Some((5, 5, 5)),
            Predefined::Halftone216 => Some((6, 6, 6)),
            Predefined::Halftone252 => Some((6, 7, 6)),
            Predefined::Halftone256 => Some((8, 8, 4)),
        }
    }

    /// 灰色の段の数。
    ///
    /// # 契約
    /// - 後: 灰色のパレットの段の数 (ハーフトーンでは使わない) @test(predefined_palettes_are_the_measured_ones)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn grays(self) -> u32 {
        match self {
            Predefined::Gray4 => 4,
            Predefined::Gray16 => 16,
            Predefined::Gray256 => 256,
            Predefined::BlackWhite
            | Predefined::Halftone8
            | Predefined::Halftone27
            | Predefined::Halftone64
            | Predefined::Halftone125
            | Predefined::Halftone216
            | Predefined::Halftone252
            | Predefined::Halftone256 => 2,
        }
    }
}

impl Palette {
    /// 色の並びのパレット。
    ///
    /// # 契約
    /// - 拒む: 257 色以上なら `None` @test(custom_palettes_hold_up_to_256_colors)
    /// - 後: 渡した色のパレット @test(custom_palettes_hold_up_to_256_colors)
    ///
    /// 篩型で絞らない: 色はどの値でも
    #[must_use]
    #[flux_rs::spec(fn(Vec<u32>) -> Option<Self>)]
    pub fn custom(colors: Vec<u32>) -> Option<Palette> {
        if colors.len() > 256 {
            return None;
        }
        Some(Palette { colors, predefined: None })
    }

    /// 決まったパレット。`transparent` なら透明な黒を足す (256 色なら最後の色と置き換える)。白黒と灰色は足さない。
    ///
    /// # 契約
    /// - 後: Windows と同じ色の並び @test(predefined_palettes_are_the_measured_ones)
    ///
    /// 篩型で絞らない: 列挙と真偽の値だけ
    #[must_use]
    #[flux_rs::spec(fn(Predefined, bool) -> Self)]
    pub fn predefined(kind: Predefined, transparent: bool) -> Palette {
        let mut colors = Vec::new();
        let Some((reds, greens, blues)) = kind.cube() else {
            let count = kind.grays();
            for at in 0..count {
                colors.push(0xff00_0000 | level(at, count).wrapping_mul(0x01_0101));
            }
            return Palette { colors, predefined: Some(kind) };
        };
        for red in 0..reds {
            for green in 0..greens {
                for blue in 0..blues {
                    colors.push(0xff00_0000 | level(red, reds) << 16 | level(green, greens) << 8 | level(blue, blues));
                }
            }
        }
        if !matches!(kind, Predefined::Halftone252 | Predefined::Halftone256) {
            for extra in EXTRAS {
                if !colors.contains(&extra) {
                    colors.push(extra);
                }
            }
        }
        if transparent {
            colors.truncate(255);
            colors.push(0);
        }
        Palette { colors, predefined: Some(kind) }
    }

    /// 色の並び (0xAARRGGBB)。
    ///
    /// # 契約
    /// - 後: 256 色まで @test(custom_palettes_hold_up_to_256_colors)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> &[u32])]
    pub fn colors(&self) -> &[u32] {
        &self.colors
    }

    /// 色の数 (256 まで)。
    ///
    /// # 契約
    /// - 後: [`Palette::colors`] の長さ @test(predefined_palettes_are_the_measured_ones)
    ///
    /// 篩型で絞らない: 256 までの範囲は作るときに確かめる
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub const fn count(&self) -> u32 {
        // 作るときに 256 色までと確かめてあるので、下の 16 ビットが全て。
        let [low, high, ..] = self.colors.len().to_le_bytes();
        u32::from_le_bytes([low, high, 0, 0])
    }

    /// 決まったパレットなら、その種類。
    ///
    /// # 契約
    /// - 拒む: 色を渡したパレットは `None`
    /// - 後: [`Palette::predefined`] に渡した種類 @test(predefined_palettes_are_the_measured_ones)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<Predefined>)]
    pub const fn kind(&self) -> Option<Predefined> {
        self.predefined
    }

    /// 黒と白の 2 色だけか (順は問わない)。
    ///
    /// # 契約
    /// - 後: 2 色で、不透明な黒と白を両方持てば真 @test(properties_follow_the_colors)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub fn is_black_white(&self) -> bool {
        matches!(*self.colors, [0xff00_0000, 0xffff_ffff] | [0xffff_ffff, 0xff00_0000])
    }

    /// 全ての色が不透明な灰色か。色が無くても真。
    ///
    /// # 契約
    /// - 後: 青・緑・赤が同じで不透明な色だけなら真 @test(properties_follow_the_colors)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub fn is_gray(&self) -> bool {
        self.colors.iter().all(|color| {
            let [blue, green, red, alpha] = color.to_le_bytes();
            blue == green && green == red && alpha == u8::MAX
        })
    }

    /// 不透明でない色を持つか。
    ///
    /// # 契約
    /// - 後: 透明度が 255 でない色があれば真 @test(properties_follow_the_colors)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub fn has_alpha(&self) -> bool {
        self.colors.iter().any(|&color| color < 0xff00_0000)
    }

    /// 形式 `from` の画素の値が、形式 `to` のこのパレットの番目そのものか。
    ///
    /// # 契約
    /// - 後: 黒と白を並べた 1 ビットの索引への白黒と、256 段の灰色を並べた 8 ビットの索引への灰色だけ真 (2・4 ビットの灰色は、値は同じでも画素ごとに変える) @test(gray_palettes_keep_the_bytes)
    #[flux_rs::spec(fn(&Self, Format, Format) -> bool)]
    pub(crate) fn names(&self, from: Format, to: Format) -> bool {
        let grays = match (from, to) {
            (Format::BlackWhite, Format::Index(Depth::One)) => Predefined::BlackWhite,
            (Format::Gray8, Format::Index(Depth::Eight)) => Predefined::Gray256,
            _ => return false,
        };
        self.colors == Palette::predefined(grays, false).colors
    }

    /// 番目から画素への表。色の無い番目は不透明な黒。
    ///
    /// # 契約
    /// - 後: 256 個の画素 @test(indices_past_the_palette_are_black)
    #[flux_rs::spec(fn(&Self) -> Vec<[u8; _]>)]
    pub(crate) fn pixels(&self) -> Vec<Pixel> {
        let mut pixels = vec![BLACK; 256];
        for (pixel, color) in pixels.iter_mut().zip(&self.colors) {
            *pixel = color.to_le_bytes();
        }
        pixels
    }
}

/// 色の上の 4 ビットずつから、最も近いパレットの番目への表 (赤・緑・青の順に 16 段ずつ)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Nearest(Vec<u8>);

/// 二つの明るさの差の二乗。
///
/// # 契約
/// - 後: 0 から 65025 @kani(distances_are_squares)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(u8, u8) -> u32)]
pub(crate) const fn square(a: u8, b: u8) -> u32 {
    let apart = u32::from_le_bytes([a.abs_diff(b), 0, 0, 0]);
    apart.wrapping_mul(apart)
}

impl Nearest {
    /// パレットの先頭の、`depth` で書ける番目までの色の表を作る。
    ///
    /// # 契約
    /// - 後: 段の色 (4 ビットの 17 倍、不透明) との差の二乗の和 (透明度も含む) が最も小さい、最初の番目 @test(nearest_colors_match_a_plain_search)
    #[flux_rs::spec(fn(&Palette, Depth) -> Self)]
    pub(crate) fn new(palette: &Palette, depth: Depth) -> Nearest {
        let mut best = vec![(u32::MAX, 0_u8); 4096];
        for (index, color) in (0..=depth.mask()).zip(&palette.colors) {
            let [blue, green, red, alpha] = color.to_le_bytes();
            let clear = square(alpha, 255);
            for (plane, step) in best.as_chunks_mut::<256>().0.iter_mut().zip(0_u8..) {
                let far = clear.wrapping_add(square(red, step.wrapping_mul(17)));
                for (line, step) in plane.as_chunks_mut::<16>().0.iter_mut().zip(0_u8..) {
                    let far = far.wrapping_add(square(green, step.wrapping_mul(17)));
                    for (cell, step) in line.iter_mut().zip(0_u8..) {
                        let far = far.wrapping_add(square(blue, step.wrapping_mul(17)));
                        if far < cell.0 {
                            *cell = (far, index);
                        }
                    }
                }
            }
        }
        let mut table = Vec::with_capacity(4096);
        for (_, index) in best {
            table.push(index);
        }
        Nearest(table)
    }

    /// 画素に最も近い色の番目。画素の透明度は見ない。
    ///
    /// # 契約
    /// - 後: 画素の段の番目 @test(nearest_colors_match_a_plain_search)
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&Self, [u8; _]) -> u8)]
    pub(crate) fn index(&self, [blue, green, red, _]: Pixel) -> u8 {
        let cell = usize::from(red >> 4) << 8 | usize::from(green & 0xf0) | usize::from(blue >> 4);
        self.0.get(cell).copied().unwrap_or(0)
    }
}

#[cfg(kani)]
mod proofs;
