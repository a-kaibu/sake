//! 画素の形式の間の変換 (ディザは dither.rs)。
//!
//! 二つの形式の間は、青・緑・赤・透明度の 8 ビットずつの画素を通る。16 ビットの形式どうし (灰色・三色・透明度つき) だけは通らず、
//! 16 ビットのまま変える。同じ形式ならバイトをそのまま写す。丸めの規則は Windows の答えで決めた (docs/measured/windowscodecs.md)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;

use sake_num::{Absent, AtLeastOne as _, OrAbsent as _};
use sake_save::Save;
use crate::cmyk::{Inking, Inks};
use crate::linear::{Curve, color_word, gray_word};
use crate::palette::{BLACK, Nearest, Palette, Pixel};
use crate::{Depth, Format};

mod rows;
mod wide;

pub(crate) use rows::{Read, Write, pack};
use wide::{Wide, wide_row, widened};

/// 変換を作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 索引の形式からの変換に、元のパレットが無い。
    SourcePalette,
    /// 索引の形式への変換に、使うパレットが無い。
    TargetPalette,
    /// 並べるディザは、ハーフトーンのパレットの 8 ビットの索引でなければ、粗い形式へは使えない。
    Pattern,
}

/// 一度に通る画素の数。8 の倍数なので、8 ビット未満の形式でも始まりがバイトの境目になる。
const BATCH: usize = 256;

/// 4 バイトの形式の 4 バイト目の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum AlphaIn {
    /// 意味が無い (不透明)。
    #[save(1)]
    Opaque,
    /// 透明度。
    #[save(2)]
    Straight,
    /// 三色に掛けてある透明度。
    #[save(3)]
    Multiplied,
}

/// 16 ビットに詰めた三色の、緑の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Green {
    /// 5 ビット (上の 1 ビットは余り)。
    #[save(1)]
    Five,
    /// 6 ビット。
    #[save(2)]
    Six,
}

impl Green {
    /// 緑のビット数。
    ///
    /// # 契約
    /// - 後: 5 か 6 @test(conversions_match_the_measured_rules)
    const fn bits(self) -> u32 {
        match self {
            Green::Five => 5,
            Green::Six => 6,
        }
    }

    /// 赤の一番下のビットの位置 (青の 5 ビットと緑の上)。
    ///
    /// # 契約
    /// - 後: 10 か 11 @test(conversions_match_the_measured_rules)
    const fn red_at(self) -> u32 {
        match self {
            Green::Five => 10,
            Green::Six => 11,
        }
    }
}

/// 4 バイトの形式の 4 バイト目の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum AlphaOut {
    /// 255。
    #[save(1)]
    Opaque,
    /// 透明度をそのまま。
    #[save(2)]
    Straight,
    /// 三色に掛けて、透明度をそのまま。
    #[save(3)]
    Multiplied,
}

/// 8 ビット以下の画素の値の求め方。
#[derive(Clone, Debug, Save)]
pub(crate) enum Value {
    /// 透明度。
    #[save(1)]
    Alpha,
    /// パレットの最も近い色の番目。
    #[save(2)]
    Nearest(#[save(1)] Nearest),
    /// 灰色を段に分けた番目。
    #[save(3)]
    Gray(#[save(1)] Box<Curve>, #[save(2)] Steps),
}

/// 8 ビットの灰色の段の分け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Steps {
    /// 2 段: 128 以上が 1。
    #[save(1)]
    Two,
    /// 4 段: 16 段に分けてから最も近い段。
    #[save(2)]
    Four,
    /// 16 段: 上の 4 ビット。
    #[save(3)]
    Sixteen,
    /// 256 段: そのまま。
    #[save(4)]
    All,
}

/// 変換の道。
#[derive(Clone, Debug, Save)]
enum Route {
    /// 同じ形式。
    #[save(1)]
    Same,
    /// 16 ビットのまま。
    #[save(2)]
    Wide(#[save(1)] Wide, #[save(2)] Wide),
    /// 8 ビットずつの画素を通る。
    #[save(3)]
    Through(#[save(1)] Read, #[save(2)] Write),
}

/// 二つの形式の間の変換。
#[derive(Clone, Debug, Save)]
pub struct Conversion {
    #[save(1)]
    from: Format,
    #[save(2)]
    to: Format,
    #[save(3)]
    route: Route,
}

/// 掛けてある透明度で割り戻した値。
///
/// # 契約
/// - 後: 透明度の逆数 (16.16 の固定小数点、切り捨て) を掛けて切り捨て、255 までに切り詰めた値。透明度 0 なら 0 @kani(alpha_multiplies_and_divides)
fn divided(value: u8, alpha: u8) -> u8 {
    let reciprocal = 0x00ff_0000_u32.checked_div(u32::from(alpha)).absent(Absent::DividedByZero, 0);
    let [byte, ..] = (u32::from(value).wrapping_mul(reciprocal) >> 16).min(0xff).to_le_bytes();
    byte
}

/// 透明度を掛けた値。
///
/// # 契約
/// - 後: 積の 1/255 を最も近い整数に丸めた値 @kani(alpha_multiplies_and_divides)
fn multiplied(value: u8, alpha: u8) -> u8 {
    let [out, ..] = (u32::from(value).wrapping_mul(u32::from(alpha)).wrapping_add(127) / 255).to_le_bytes();
    out
}

impl Steps {
    /// 灰色の段の番目。
    ///
    /// # 契約
    /// - 後: 段の数より小さい番目 @kani(gray_steps_fit_their_depth)
    const fn of(self, gray: u8) -> u8 {
        match self {
            Steps::Two => gray >> 7,
            // ((g >> 4) * 3 + 7) / 15 の段の始まり。
            Steps::Four => match gray {
                0..=47 => 0,
                48..=127 => 1,
                128..=207 => 2,
                208..=255 => 3,
            },
            Steps::Sixteen => gray >> 4,
            Steps::All => gray,
        }
    }
}

impl Value {
    /// 画素の値。
    ///
    /// # 契約
    /// - 後: 求め方の値 @test(conversions_match_the_measured_rules)
    pub(crate) fn of(&self, pixel: Pixel) -> u8 {
        let [blue, green, red, alpha] = pixel;
        match self {
            Value::Alpha => alpha,
            Value::Nearest(table) => table.index(pixel),
            Value::Gray(curve, steps) => steps.of(curve.gray(red, green, blue)),
        }
    }
}

impl Conversion {
    /// `from` から `to` への変換。`source` は元の絵のパレット、`target` は索引の形式へ変えるときのパレット。
    ///
    /// # 契約
    /// - 拒む: 要るパレットが無ければ断る @test(missing_palettes_are_refused)
    /// - 後: 変換。白黒と 256 段の灰色から、同じ色を並べたパレットの索引へは、同じ形式と同じくバイトをそのまま写す @test(conversions_match_the_measured_rules) @test(gray_palettes_keep_the_bytes)
    pub fn new(from: Format, source: Option<&Palette>, to: Format, target: Option<&Palette>) -> Result<Conversion, Refused> {
        let route = if from == to || target.is_some_and(|palette| palette.names(from, to)) {
            Route::Same
        } else if let (Some(from), Some(to)) = (Wide::of(from), Wide::of(to)) {
            Route::Wide(from, to)
        } else {
            Route::Through(Read::new(from, source)?, Write::new(to, target)?)
        };
        Ok(Conversion { from, to, route })
    }

    /// 元の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの元の形式 @test(conversions_match_the_measured_rules)
    #[must_use]
    pub const fn from(&self) -> Format {
        self.from
    }

    /// 先の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの先の形式 @test(conversions_match_the_measured_rules)
    #[must_use]
    pub const fn to(&self) -> Format {
        self.to
    }

    /// バイトをそのまま写す変換か。
    ///
    /// # 契約
    /// - 後: 同じ形式と、値が番目そのものになるパレットへの変換だけ真 @test(gray_palettes_keep_the_bytes)
    pub(crate) const fn copies(&self) -> bool {
        matches!(self.route, Route::Same)
    }

    /// 詰めた一行の `width` 個の画素を変える。
    ///
    /// # 契約
    /// - 後: 先の形式で詰めた画素。最後のバイトの端数のビットは変えず、同じ形式なら端数のビットも写す。足りない所は書かない @test(conversions_match_the_measured_rules)
    #[flux_rs::spec(fn(&Self, u32, &[u8], &mut [u8]))]
    pub fn row(&self, width: u32, source: &[u8], target: &mut [u8]) {
        match &self.route {
            Route::Same => {
                for (out, &byte) in target.iter_mut().zip(source) {
                    *out = byte;
                }
            }
            Route::Wide(from, to) => wide_row(*from, *to, source, target),
            Route::Through(read, write) => {
                let mut pixels = [BLACK; BATCH];
                let mut left = crate::place::index(width);
                // 256 個の画素は、どの形式でもバイトの境目で終わる (ビット数の 32 倍のバイト)。
                let steps = |format: Format| usize::from(format.bits()).wrapping_mul(BATCH / 8);
                for (source, target) in source.chunks(steps(self.from).max(1)).zip(target.chunks_mut(steps(self.to).max(1))) {
                    let Some(pixels) = pixels.get_mut(..left.min(BATCH)) else { return };
                    read.row(source, pixels);
                    write.row(pixels, target);
                    left = left.saturating_sub(BATCH);
                }
            }
        }
    }
}
