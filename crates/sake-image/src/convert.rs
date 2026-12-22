//! 画素の形式の間の変換 (ディザなし)。
//!
//! 二つの形式の間は、青・緑・赤・透明度の 8 ビットずつの画素を通る。16 ビットの形式どうし (灰色・三色・透明度つき) だけは通らず、
//! 16 ビットのまま変える。同じ形式ならバイトをそのまま写す。丸めの規則は Windows の答えで決めた (docs/measured/windowscodecs.md)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::linear::{Curve, color_word, gray_word};
use crate::palette::{BLACK, Nearest, Palette, Pixel};
use crate::{Depth, Format};

/// 変換を作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 索引の形式からの変換に、元のパレットが無い。
    SourcePalette,
    /// 索引の形式への変換に、使うパレットが無い。
    TargetPalette,
    /// CMYK との変換は、色のプロファイルの表を持たないので作れない。
    Cmyk,
}

/// 一度に通る画素の数。8 の倍数なので、8 ビット未満の形式でも始まりがバイトの境目になる。
const BATCH: usize = 256;

/// 元の形式の読み方。
#[derive(Clone, Debug)]
enum Read {
    /// 8 ビット以下の画素を、値から画素への表で読む。
    Table(Depth, Vec<Pixel>),
    /// 16 ビットの灰色。
    Gray16(Box<Curve>),
    /// 青と赤が 5 ビットずつの 16 ビット。
    Packed(Green),
    /// 3 バイト。真なら赤から並ぶ。
    Three { red_first: bool },
    /// 4 バイト。
    Four { red_first: bool, alpha: AlphaIn },
    /// 16 ビットの三色。
    Rgb48,
    /// 16 ビットの三色と透明度。
    Rgba64,
}

/// 4 バイトの形式の 4 バイト目の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlphaIn {
    /// 意味が無い (不透明)。
    Opaque,
    /// 透明度。
    Straight,
    /// 三色に掛けてある透明度。
    Multiplied,
}

/// 16 ビットに詰めた三色の、緑の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Green {
    /// 5 ビット (上の 1 ビットは余り)。
    Five,
    /// 6 ビット。
    Six,
}

impl Green {
    /// 緑のビット数。
    ///
    /// # 契約
    /// - 後: 5 か 6 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> u32)]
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
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn red_at(self) -> u32 {
        match self {
            Green::Five => 10,
            Green::Six => 11,
        }
    }
}

/// 先の形式の書き方。
#[derive(Clone, Debug)]
enum Write {
    /// 8 ビット以下の画素の値を求めて詰める。
    Small(Depth, Value),
    /// 16 ビットの灰色。
    Gray16,
    /// 青と赤が 5 ビットずつの 16 ビット。
    Packed(Green),
    /// 3 バイト。
    Three { red_first: bool },
    /// 4 バイト。
    Four { red_first: bool, alpha: AlphaOut },
    /// 16 ビットの三色。
    Rgb48,
    /// 16 ビットの三色と透明度。
    Rgba64,
}

/// 4 バイトの形式の 4 バイト目の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlphaOut {
    /// 255。
    Opaque,
    /// 透明度をそのまま。
    Straight,
    /// 三色に掛けて、透明度をそのまま。
    Multiplied,
}

/// 8 ビット以下の画素の値の求め方。
#[derive(Clone, Debug)]
enum Value {
    /// 透明度。
    Alpha,
    /// パレットの最も近い色の番目。
    Nearest(Nearest),
    /// 灰色を段に分けた番目。
    Gray(Box<Curve>, Steps),
}

/// 8 ビットの灰色の段の分け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Steps {
    /// 2 段: 128 以上が 1。
    Two,
    /// 4 段: 最も近い段 (8 ビット以下の灰色から)。
    Four,
    /// 4 段: 16 段に分けてから最も近い段 (ほかの形式から)。
    FourOfSixteen,
    /// 16 段: 上の 4 ビット。
    Sixteen,
    /// 256 段: そのまま。
    All,
}

/// 16 ビットの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wide {
    Gray,
    Color,
    Alpha,
}

/// 変換の道。
#[derive(Clone, Debug)]
enum Route {
    /// 同じ形式。
    Same,
    /// 16 ビットのまま。
    Wide(Wide, Wide),
    /// 8 ビットずつの画素を通る。
    Through(Read, Write),
}

/// 二つの形式の間の変換。
#[derive(Clone, Debug)]
pub struct Conversion {
    from: Format,
    to: Format,
    route: Route,
}

/// 掛けてある透明度で割り戻した値。
///
/// # 契約
/// - 後: 透明度の逆数 (16.16 の固定小数点、切り捨て) を掛けて切り捨て、255 までに切り詰めた値。透明度 0 なら 0 @kani(alpha_multiplies_and_divides)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(u8, u8) -> u8)]
fn divided(value: u8, alpha: u8) -> u8 {
    let reciprocal = 0x00ff_0000_u32.checked_div(u32::from(alpha)).unwrap_or(0);
    let [byte, ..] = (u32::from(value).wrapping_mul(reciprocal) >> 16).min(0xff).to_le_bytes();
    byte
}

/// 透明度を掛けた値。
///
/// # 契約
/// - 後: 積の 1/255 を最も近い整数に丸めた値 @kani(alpha_multiplies_and_divides)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(u8, u8) -> u8)]
fn multiplied(value: u8, alpha: u8) -> u8 {
    let [out, ..] = (u32::from(value).wrapping_mul(u32::from(alpha)).wrapping_add(127) / 255).to_le_bytes();
    out
}

/// 語の `at` ビット目から `bits` ビットを、上のビットを繰り返して 8 ビットに広げる。
///
/// # 契約
/// - 前: `bits` は 5 か 6
/// - 後: 0 は 0、全てのビットが立てば 255 @kani(fields_widen_by_repeating_bits)
///
/// 篩型で絞らない: どの語でも
#[flux_rs::spec(fn(u16, u32, u32) -> u8)]
fn widened(word: u16, at: u32, bits: u32) -> u8 {
    let [byte, _] = word.checked_shr(at).unwrap_or(0).to_le_bytes();
    let high = byte.checked_shl(8_u32.saturating_sub(bits)).unwrap_or(0);
    high | high.checked_shr(bits).unwrap_or(0)
}

impl Steps {
    /// 灰色の段の番目。
    ///
    /// # 契約
    /// - 後: 段の数より小さい番目 @kani(gray_steps_fit_their_depth)
    ///
    /// 篩型で絞らない: 全ての値を受ける
    #[flux_rs::spec(fn(Self, u8) -> u8)]
    const fn of(self, gray: u8) -> u8 {
        match self {
            Steps::Two => gray >> 7,
            // (g * 3 + 127) / 255 の段の始まり。
            Steps::Four => match gray {
                0..=42 => 0,
                43..=127 => 1,
                128..=212 => 2,
                213..=255 => 3,
            },
            // ((g >> 4) * 3 + 7) / 15 の段の始まり。
            Steps::FourOfSixteen => match gray {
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
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&Self, [u8; _]) -> u8)]
    fn of(&self, pixel: Pixel) -> u8 {
        let [blue, green, red, alpha] = pixel;
        match self {
            Value::Alpha => alpha,
            Value::Nearest(table) => table.index(pixel),
            Value::Gray(curve, steps) => steps.of(curve.gray(red, green, blue)),
        }
    }
}

/// 灰色の画素の表 (`top` が白)。
///
/// # 契約
/// - 後: 番目を 0〜255 に等分した灰色の、256 個の画素。`top` を超える番目は不透明な黒 @test(conversions_match_the_measured_rules)
///
/// 篩型で絞らない: 段の数は呼ぶ側の定数
#[flux_rs::spec(fn(u8) -> Vec<[u8; _]>)]
fn grays(top: u8) -> Vec<Pixel> {
    let mut table = vec![BLACK; 256];
    let step = u8::MAX.checked_div(top).unwrap_or(0);
    for (pixel, at) in table.iter_mut().zip(0..=top) {
        let gray = at.wrapping_mul(step);
        *pixel = [gray, gray, gray, u8::MAX];
    }
    table
}

impl Read {
    /// 形式の読み方。
    ///
    /// # 契約
    /// - 拒む: 索引の形式でパレットが無いか、CMYK なら断る @test(missing_palettes_are_refused)
    /// - 後: 形式の読み方 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Format, Option<&Palette>) -> Result<Self, Refused>)]
    fn new(format: Format, palette: Option<&Palette>) -> Result<Read, Refused> {
        Ok(match format {
            Format::BlackWhite => Read::Table(Depth::One, grays(1)),
            Format::Gray2 => Read::Table(Depth::Two, grays(3)),
            Format::Gray4 => Read::Table(Depth::Four, grays(15)),
            Format::Gray8 => Read::Table(Depth::Eight, grays(255)),
            Format::Alpha8 => {
                let mut table = Vec::with_capacity(256);
                for alpha in 0..=u8::MAX {
                    table.push([u8::MAX, u8::MAX, u8::MAX, alpha]);
                }
                Read::Table(Depth::Eight, table)
            }
            Format::Index(depth) => Read::Table(depth, palette.ok_or(Refused::SourcePalette)?.pixels()),
            Format::Gray16 => Read::Gray16(Box::new(Curve::new())),
            Format::Bgr555 => Read::Packed(Green::Five),
            Format::Bgr565 => Read::Packed(Green::Six),
            Format::Bgr24 => Read::Three { red_first: false },
            Format::Rgb24 => Read::Three { red_first: true },
            Format::Bgr32 => Read::Four { red_first: false, alpha: AlphaIn::Opaque },
            Format::Rgb32 => Read::Four { red_first: true, alpha: AlphaIn::Opaque },
            Format::Bgra32 => Read::Four { red_first: false, alpha: AlphaIn::Straight },
            Format::Rgba32 => Read::Four { red_first: true, alpha: AlphaIn::Straight },
            Format::Pbgra32 => Read::Four { red_first: false, alpha: AlphaIn::Multiplied },
            Format::Prgba32 => Read::Four { red_first: true, alpha: AlphaIn::Multiplied },
            Format::Rgb48 => Read::Rgb48,
            Format::Rgba64 => Read::Rgba64,
            Format::Cmyk32 => return Err(Refused::Cmyk),
        })
    }

    /// `pixels` の数だけの画素を読む。
    ///
    /// # 契約
    /// - 後: 先頭からの画素。`source` が足りない所は変えない @test(conversions_match_the_measured_rules)
    /// - 変える: pixels
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&Self, &[u8], &mut [[u8; _]]))]
    fn row(&self, source: &[u8], pixels: &mut [Pixel]) {
        match self {
            Read::Table(depth, table) => {
                let (bits, mask) = (u32::from(depth.bits()), depth.mask());
                for (group, &byte) in pixels.chunks_mut(depth.pixels()).zip(source) {
                    let mut byte = byte;
                    for pixel in group {
                        byte = byte.rotate_left(bits);
                        *pixel = table.get(usize::from(byte & mask)).copied().unwrap_or(BLACK);
                    }
                }
            }
            Read::Gray16(curve) => {
                for (pixel, &word) in pixels.iter_mut().zip(source.as_chunks::<2>().0) {
                    let gray = curve.byte_of_word(u16::from_le_bytes(word));
                    *pixel = [gray, gray, gray, u8::MAX];
                }
            }
            Read::Packed(green) => {
                for (pixel, &word) in pixels.iter_mut().zip(source.as_chunks::<2>().0) {
                    let word = u16::from_le_bytes(word);
                    *pixel = [widened(word, 0, 5), widened(word, 5, green.bits()), widened(word, green.red_at(), 5), u8::MAX];
                }
            }
            Read::Three { red_first } => {
                for (pixel, &[a, b, c]) in pixels.iter_mut().zip(source.as_chunks::<3>().0) {
                    *pixel = if *red_first { [c, b, a, u8::MAX] } else { [a, b, c, u8::MAX] };
                }
            }
            Read::Four { red_first, alpha } => {
                for (pixel, &[a, b, c, d]) in pixels.iter_mut().zip(source.as_chunks::<4>().0) {
                    let [blue, green, red] = if *red_first { [c, b, a] } else { [a, b, c] };
                    *pixel = match alpha {
                        AlphaIn::Opaque => [blue, green, red, u8::MAX],
                        AlphaIn::Straight => [blue, green, red, d],
                        AlphaIn::Multiplied => [divided(blue, d), divided(green, d), divided(red, d), d],
                    };
                }
            }
            Read::Rgb48 => {
                for (pixel, &[_, red, _, green, _, blue]) in pixels.iter_mut().zip(source.as_chunks::<6>().0) {
                    *pixel = [blue, green, red, u8::MAX];
                }
            }
            Read::Rgba64 => {
                for (pixel, &[_, red, _, green, _, blue, _, alpha]) in pixels.iter_mut().zip(source.as_chunks::<8>().0) {
                    *pixel = [blue, green, red, alpha];
                }
            }
        }
    }
}

impl Write {
    /// 形式の書き方。`small_gray` は元が 8 ビット以下の灰色か。
    ///
    /// # 契約
    /// - 拒む: 索引の形式でパレットが無いか、CMYK なら断る @test(missing_palettes_are_refused)
    /// - 後: 形式の書き方 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Format, Option<&Palette>, bool) -> Result<Self, Refused>)]
    fn new(format: Format, palette: Option<&Palette>, small_gray: bool) -> Result<Write, Refused> {
        Ok(match format {
            Format::BlackWhite => Write::Small(Depth::One, Value::Gray(Box::new(Curve::new()), Steps::Two)),
            Format::Gray2 => {
                let steps = if small_gray { Steps::Four } else { Steps::FourOfSixteen };
                Write::Small(Depth::Two, Value::Gray(Box::new(Curve::new()), steps))
            }
            Format::Gray4 => Write::Small(Depth::Four, Value::Gray(Box::new(Curve::new()), Steps::Sixteen)),
            Format::Gray8 => Write::Small(Depth::Eight, Value::Gray(Box::new(Curve::new()), Steps::All)),
            Format::Alpha8 => Write::Small(Depth::Eight, Value::Alpha),
            Format::Index(depth) => Write::Small(depth, Value::Nearest(Nearest::new(palette.ok_or(Refused::TargetPalette)?, depth))),
            Format::Gray16 => Write::Gray16,
            Format::Bgr555 => Write::Packed(Green::Five),
            Format::Bgr565 => Write::Packed(Green::Six),
            Format::Bgr24 => Write::Three { red_first: false },
            Format::Rgb24 => Write::Three { red_first: true },
            // 32bppBGR は 4 バイト目に透明度を残し、32bppRGB は 255 を書く。
            Format::Bgr32 | Format::Bgra32 => Write::Four { red_first: false, alpha: AlphaOut::Straight },
            Format::Rgb32 => Write::Four { red_first: true, alpha: AlphaOut::Opaque },
            Format::Rgba32 => Write::Four { red_first: true, alpha: AlphaOut::Straight },
            Format::Pbgra32 => Write::Four { red_first: false, alpha: AlphaOut::Multiplied },
            Format::Prgba32 => Write::Four { red_first: true, alpha: AlphaOut::Multiplied },
            Format::Rgb48 => Write::Rgb48,
            Format::Rgba64 => Write::Rgba64,
            Format::Cmyk32 => return Err(Refused::Cmyk),
        })
    }

    /// 画素を書く。
    ///
    /// # 契約
    /// - 後: 先頭からの画素。`target` が足りない所は書かず、最後のバイトの端数のビットは変えない @test(conversions_match_the_measured_rules)
    /// - 変える: target
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&Self, &[[u8; _]], &mut [u8]))]
    fn row(&self, pixels: &[Pixel], target: &mut [u8]) {
        match self {
            Write::Small(depth, value) => {
                let bits = u32::from(depth.bits());
                for (byte, group) in target.iter_mut().zip(pixels.chunks(depth.pixels())) {
                    let mut out = *byte;
                    let mut left = depth.pixels();
                    for &pixel in group {
                        // 上の画素から順に、下から入れて回す。
                        out = (out.rotate_left(bits) & !depth.mask()) | value.of(pixel);
                        left = left.saturating_sub(1);
                    }
                    for _ in 0..left {
                        out = out.rotate_left(bits);
                    }
                    *byte = out;
                }
            }
            Write::Gray16 => {
                for (out, &[blue, green, red, _]) in target.as_chunks_mut::<2>().0.iter_mut().zip(pixels) {
                    let word = |value: u8| u16::from_le_bytes([value, value]);
                    *out = gray_word(word(red), word(green), word(blue)).to_le_bytes();
                }
            }
            Write::Packed(wide) => {
                let (red_at, drop) = (wide.red_at(), 8_u32.wrapping_sub(wide.bits()));
                for (out, &[blue, green, red, _]) in target.as_chunks_mut::<2>().0.iter_mut().zip(pixels) {
                    *out = (u16::from(red >> 3).wrapping_shl(red_at) | u16::from(green.wrapping_shr(drop)) << 5 | u16::from(blue >> 3)).to_le_bytes();
                }
            }
            Write::Three { red_first } => {
                for (out, &[blue, green, red, _]) in target.as_chunks_mut::<3>().0.iter_mut().zip(pixels) {
                    *out = if *red_first { [red, green, blue] } else { [blue, green, red] };
                }
            }
            Write::Four { red_first, alpha } => {
                for (out, &[blue, green, red, clear]) in target.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
                    let [blue, green, red] = match alpha {
                        AlphaOut::Opaque | AlphaOut::Straight => [blue, green, red],
                        AlphaOut::Multiplied => [multiplied(blue, clear), multiplied(green, clear), multiplied(red, clear)],
                    };
                    let last = if *alpha == AlphaOut::Opaque { u8::MAX } else { clear };
                    *out = if *red_first { [red, green, blue, last] } else { [blue, green, red, last] };
                }
            }
            Write::Rgb48 => {
                for (out, &[blue, green, red, _]) in target.as_chunks_mut::<6>().0.iter_mut().zip(pixels) {
                    *out = [red, red, green, green, blue, blue];
                }
            }
            Write::Rgba64 => {
                for (out, &[blue, green, red, alpha]) in target.as_chunks_mut::<8>().0.iter_mut().zip(pixels) {
                    *out = [red, red, green, green, blue, blue, alpha, alpha];
                }
            }
        }
    }
}

impl Wide {
    /// 16 ビットの形式なら、その種類。
    ///
    /// # 契約
    /// - 拒む: ほかの形式は `None`
    /// - 後: 16 ビットの灰色・三色・透明度つきだけ `Some` @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Format) -> Option<Self>)]
    const fn of(format: Format) -> Option<Wide> {
        match format {
            Format::Gray16 => Some(Wide::Gray),
            Format::Rgb48 => Some(Wide::Color),
            Format::Rgba64 => Some(Wide::Alpha),
            Format::BlackWhite
            | Format::Gray2
            | Format::Gray4
            | Format::Gray8
            | Format::Bgr555
            | Format::Bgr565
            | Format::Bgr24
            | Format::Rgb24
            | Format::Bgr32
            | Format::Bgra32
            | Format::Pbgra32
            | Format::Rgb32
            | Format::Rgba32
            | Format::Prgba32
            | Format::Cmyk32
            | Format::Alpha8
            | Format::Index(_) => None,
        }
    }

    /// 一つの画素の 16 ビットの値の数。
    ///
    /// # 契約
    /// - 後: 1・3・4 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> usize{v: v > 0})]
    const fn words(self) -> usize {
        match self {
            Wide::Gray => 1,
            Wide::Color => 3,
            Wide::Alpha => 4,
        }
    }

    /// 一つの画素のバイト数。
    ///
    /// # 契約
    /// - 後: 2・6・8 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Self) -> usize{v: v > 0})]
    const fn bytes(self) -> usize {
        match self {
            Wide::Gray => 2,
            Wide::Color => 6,
            Wide::Alpha => 8,
        }
    }
}

/// 16 ビットの形式の一行の変換。
///
/// # 契約
/// - 後: 灰色から色へは線形の値を通り、色から灰色へは明るさ。無い透明度は 65535 @test(conversions_match_the_measured_rules)
/// - 変える: target
///
/// 篩型で絞らない: 全ての画素を受ける
#[flux_rs::spec(fn(Wide, Wide, &[u8], &mut [u8]))]
fn wide_row(from: Wide, to: Wide, source: &[u8], target: &mut [u8]) {
    let source = source.as_chunks::<2>().0;
    for (out, pixel) in target.chunks_exact_mut(to.bytes()).zip(source.chunks_exact(from.words())) {
        let color = match *pixel {
            [gray] => {
                let word = color_word(u16::from_le_bytes(gray)).to_le_bytes();
                [word, word, word, [u8::MAX; 2]]
            }
            [red, green, blue] => [red, green, blue, [u8::MAX; 2]],
            [red, green, blue, alpha, ..] => [red, green, blue, alpha],
            [] | [_, _] => continue,
        };
        let out = out.as_chunks_mut::<2>().0;
        if to == Wide::Gray {
            let [red, green, blue, _] = color.map(u16::from_le_bytes);
            out.fill(gray_word(red, green, blue).to_le_bytes());
        } else {
            for (word, value) in out.iter_mut().zip(color) {
                *word = value;
            }
        }
    }
}

impl Conversion {
    /// `from` から `to` への変換。`source` は元の絵のパレット、`target` は索引の形式へ変えるときのパレット。
    ///
    /// # 契約
    /// - 拒む: 要るパレットが無いか、CMYK との変換なら断る @test(missing_palettes_are_refused)
    /// - 後: 変換 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[flux_rs::spec(fn(Format, Option<&Palette>, Format, Option<&Palette>) -> Result<Self, Refused>)]
    pub fn new(from: Format, source: Option<&Palette>, to: Format, target: Option<&Palette>) -> Result<Conversion, Refused> {
        let route = if from == to {
            Route::Same
        } else if let (Some(from), Some(to)) = (Wide::of(from), Wide::of(to)) {
            Route::Wide(from, to)
        } else {
            Route::Through(Read::new(from, source)?, Write::new(to, target, from.is_small_gray())?)
        };
        Ok(Conversion { from, to, route })
    }

    /// 元の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの元の形式 @test(conversions_match_the_measured_rules)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Format)]
    pub const fn from(&self) -> Format {
        self.from
    }

    /// 先の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの先の形式 @test(conversions_match_the_measured_rules)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Format)]
    pub const fn to(&self) -> Format {
        self.to
    }

    /// 詰めた一行の `width` 個の画素を変える。
    ///
    /// # 契約
    /// - 後: 先の形式で詰めた画素。最後のバイトの端数のビットは変えず、同じ形式なら端数のビットも写す。足りない所は書かない @test(conversions_match_the_measured_rules)
    /// - 変える: target
    ///
    /// 篩型で絞らない: 幅はどの値でも (足りない所は書かない)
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
