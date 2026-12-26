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

/// 元の形式の読み方。
#[derive(Clone, Debug, Save)]
pub(crate) enum Read {
    /// 8 ビット以下の画素を、値から画素への表で読む。
    #[save(1)]
    Table(#[save(1)] Depth, #[save(2)] Vec<Pixel>),
    /// 16 ビットの灰色。
    #[save(2)]
    Gray16(#[save(1)] Box<Curve>),
    /// 青と赤が 5 ビットずつの 16 ビット。
    #[save(3)]
    Packed(#[save(1)] Green),
    /// 3 バイト。真なら赤から並ぶ。
    #[save(4)]
    Three { #[save(1)] red_first: bool },
    /// 4 バイト。
    #[save(5)]
    Four { #[save(1)] red_first: bool, #[save(2)] alpha: AlphaIn },
    /// 16 ビットの三色。
    #[save(6)]
    Rgb48,
    /// 16 ビットの三色と透明度。
    #[save(7)]
    Rgba64,
    /// 四つのインク。
    #[save(8)]
    Cmyk(#[save(1)] Box<Inks>),
}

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
    ///
    /// 篩型で絞らない: 列挙の値だけ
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
    const fn red_at(self) -> u32 {
        match self {
            Green::Five => 10,
            Green::Six => 11,
        }
    }
}

/// 先の形式の書き方。
#[derive(Clone, Debug, Save)]
pub(crate) enum Write {
    /// 8 ビット以下の画素の値を求めて詰める。
    #[save(1)]
    Small(#[save(1)] Depth, #[save(2)] Value),
    /// 16 ビットの灰色。
    #[save(2)]
    Gray16,
    /// 青と赤が 5 ビットずつの 16 ビット。
    #[save(3)]
    Packed(#[save(1)] Green),
    /// 3 バイト。
    #[save(4)]
    Three { #[save(1)] red_first: bool },
    /// 4 バイト。
    #[save(5)]
    Four { #[save(1)] red_first: bool, #[save(2)] alpha: AlphaOut },
    /// 16 ビットの三色。
    #[save(6)]
    Rgb48,
    /// 16 ビットの三色と透明度。
    #[save(7)]
    Rgba64,
    /// 四つのインク。
    #[save(8)]
    Cmyk(#[save(1)] Box<Inking>),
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

/// 16 ビットの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Wide {
    #[save(1)]
    Gray,
    #[save(2)]
    Color,
    #[save(3)]
    Alpha,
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
///
/// 篩型で絞らない: 全ての値を受ける
fn divided(value: u8, alpha: u8) -> u8 {
    let reciprocal = 0x00ff_0000_u32.checked_div(u32::from(alpha)).absent(Absent::DividedByZero, 0);
    let [byte, ..] = (u32::from(value).wrapping_mul(reciprocal) >> 16).min(0xff).to_le_bytes();
    byte
}

/// 透明度を掛けた値。
///
/// # 契約
/// - 後: 積の 1/255 を最も近い整数に丸めた値 @kani(alpha_multiplies_and_divides)
///
/// 篩型で絞らない: 全ての値を受ける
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
const fn widened(word: u16, at: u32, bits: u32) -> u8 {
    let [byte, _] = word.unbounded_shr(at).to_le_bytes();
    let high = byte.unbounded_shl(8_u32.saturating_sub(bits));
    high | high.unbounded_shr(bits)
}

impl Steps {
    /// 灰色の段の番目。
    ///
    /// # 契約
    /// - 後: 段の数より小さい番目 @kani(gray_steps_fit_their_depth)
    ///
    /// 篩型で絞らない: 全ての値を受ける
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
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    pub(crate) fn of(&self, pixel: Pixel) -> u8 {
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
fn grays(top: u8) -> Vec<Pixel> {
    let mut table = vec![BLACK; 256];
    let step = u8::MAX / top.at_least_one();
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
    /// - 拒む: 索引の形式でパレットが無ければ断る @test(missing_palettes_are_refused)
    /// - 後: 形式の読み方 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    pub(crate) fn new(format: Format, palette: Option<&Palette>) -> Result<Read, Refused> {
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
            Format::Cmyk32 => Read::Cmyk(Box::new(Inks::new())),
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
    pub(crate) fn row(&self, source: &[u8], pixels: &mut [Pixel]) {
        match self {
            Read::Table(depth, table) => {
                let (bits, mask) = (u32::from(depth.bits()), depth.mask());
                for (group, &byte) in pixels.chunks_mut(depth.pixels()).zip(source) {
                    let mut byte = byte;
                    for pixel in group {
                        byte = byte.rotate_left(bits);
                        *pixel = table.get(usize::from(byte & mask)).copied().absent(Absent::PastEnd, BLACK);
                    }
                }
            }
            Read::Gray16(curve) => {
                unpack_with(pixels, source, |word: [u8; 2]| {
                    let gray = curve.byte_of_word(u16::from_le_bytes(word));
                    [gray, gray, gray, u8::MAX]
                });
            }
            Read::Packed(green) => {
                unpack_with(pixels, source, |word: [u8; 2]| {
                    let word = u16::from_le_bytes(word);
                    [widened(word, 0, 5), widened(word, 5, green.bits()), widened(word, green.red_at(), 5), u8::MAX]
                });
            }
            Read::Three { red_first } => {
                unpack_with(pixels, source, |[a, b, c]: [u8; 3]| if *red_first { [c, b, a, u8::MAX] } else { [a, b, c, u8::MAX] });
            }
            Read::Four { red_first, alpha } => {
                unpack_with(pixels, source, |[a, b, c, d]: [u8; 4]| {
                    let [blue, green, red] = if *red_first { [c, b, a] } else { [a, b, c] };
                    match alpha {
                        AlphaIn::Opaque => [blue, green, red, u8::MAX],
                        AlphaIn::Straight => [blue, green, red, d],
                        AlphaIn::Multiplied => [divided(blue, d), divided(green, d), divided(red, d), d],
                    }
                });
            }
            Read::Rgb48 => unpack_with(pixels, source, |[_, red, _, green, _, blue]: [u8; 6]| [blue, green, red, u8::MAX]),
            Read::Rgba64 => unpack_with(pixels, source, |[_, red, _, green, _, blue, _, alpha]: [u8; 8]| [blue, green, red, alpha]),
            Read::Cmyk(inks) => unpack_with(pixels, source, |ink: [u8; 4]| inks.pixel(ink)),
        }
    }
}

/// `N` バイトずつの画素を読む。
///
/// # 契約
/// - 後: 先頭からの画素。`source` が足りない所は変えない @test(conversions_match_the_measured_rules)
/// - 変える: pixels
///
/// 篩型で絞らない: 全ての画素を受ける
#[flux_rs::spec(fn(&mut [[u8; _]], &[u8], F))]
fn unpack_with<const N: usize, F: Fn([u8; N]) -> Pixel>(pixels: &mut [Pixel], source: &[u8], read: F) {
    for (pixel, &bytes) in pixels.iter_mut().zip(source.as_chunks::<N>().0) {
        *pixel = read(bytes);
    }
}

/// 画素を `N` バイトずつ書く。
///
/// # 契約
/// - 後: 先頭からの画素。`target` が足りない所は書かない @test(conversions_match_the_measured_rules)
/// - 変える: target
///
/// 篩型で絞らない: 全ての画素を受ける
#[flux_rs::spec(fn(&mut [u8], &[[u8; _]], F))]
fn pack_with<const N: usize, F: Fn(Pixel) -> [u8; N]>(target: &mut [u8], pixels: &[Pixel], write: F) {
    for (out, &pixel) in target.chunks_mut(N).zip(pixels) {
        if out.len() == N {
            out.copy_from_slice(&write(pixel));
        }
    }
}

/// 8 ビット以下の画素の値を詰める。
///
/// # 契約
/// - 後: 上の画素から順に詰めたバイト。`target` が足りない所は書かず、最後のバイトの端数のビットは変えない @test(conversions_match_the_measured_rules)
/// - 変える: target
///
/// 篩型で絞らない: 値はどれでも (呼ぶ側が深さに収める)
#[flux_rs::spec(fn(Depth, &[u8], &mut [u8]))]
pub(crate) fn pack(depth: Depth, values: &[u8], target: &mut [u8]) {
    let bits = u32::from(depth.bits());
    for (byte, group) in target.iter_mut().zip(values.chunks(depth.pixels())) {
        let mut out = *byte;
        let mut left = depth.pixels();
        for &value in group {
            // 上の画素から順に、下から入れて回す。
            out = (out.rotate_left(bits) & !depth.mask()) | value;
            left = left.saturating_sub(1);
        }
        for _ in 0..left {
            out = out.rotate_left(bits);
        }
        *byte = out;
    }
}

impl Write {
    /// 緑が 6 ビットの、16 ビットに詰めた三色か。
    ///
    /// # 契約
    /// - 後: 緑が 6 ビットの形式だけ真 @test(patterns_follow_the_place)
    pub(crate) const fn has_wide_green(&self) -> bool {
        matches!(self, Write::Packed(Green::Six))
    }

    /// 形式の書き方。
    ///
    /// # 契約
    /// - 拒む: 索引の形式でパレットが無ければ断る @test(missing_palettes_are_refused)
    /// - 後: 形式の書き方 @test(conversions_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    pub(crate) fn new(format: Format, palette: Option<&Palette>) -> Result<Write, Refused> {
        Ok(match format {
            Format::BlackWhite => Write::Small(Depth::One, Value::Gray(Box::new(Curve::new()), Steps::Two)),
            Format::Gray2 => Write::Small(Depth::Two, Value::Gray(Box::new(Curve::new()), Steps::Four)),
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
            Format::Cmyk32 => Write::Cmyk(Box::new(Inking::new())),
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
    pub(crate) fn row(&self, pixels: &[Pixel], target: &mut [u8]) {
        match self {
            Write::Small(depth, value) => {
                let mut values = [0; BATCH];
                for (pixels, target) in pixels.chunks(BATCH).zip(target.chunks_mut((BATCH / depth.pixels().at_least_one()).max(1))) {
                    for (out, &pixel) in values.iter_mut().zip(pixels) {
                        *out = value.of(pixel);
                    }
                    pack(*depth, values.get(..pixels.len()).absent(Absent::PastEnd, &[]), target);
                }
            }
            Write::Gray16 => {
                pack_with(target, pixels, |[blue, green, red, _]| {
                    let word = |value: u8| u16::from_le_bytes([value, value]);
                    gray_word(word(red), word(green), word(blue)).to_le_bytes()
                });
            }
            Write::Packed(wide) => {
                let (red_at, drop) = (wide.red_at(), 8_u32.wrapping_sub(wide.bits()));
                pack_with(target, pixels, |[blue, green, red, _]| (u16::from(red >> 3).wrapping_shl(red_at) | u16::from(green.wrapping_shr(drop)) << 5 | u16::from(blue >> 3)).to_le_bytes());
            }
            Write::Three { red_first } => {
                pack_with(target, pixels, |[blue, green, red, _]| if *red_first { [red, green, blue] } else { [blue, green, red] });
            }
            Write::Four { red_first, alpha } => {
                pack_with(target, pixels, |[blue, green, red, clear]| {
                    let [blue, green, red] = match alpha {
                        AlphaOut::Opaque | AlphaOut::Straight => [blue, green, red],
                        AlphaOut::Multiplied => [multiplied(blue, clear), multiplied(green, clear), multiplied(red, clear)],
                    };
                    let last = if *alpha == AlphaOut::Opaque { u8::MAX } else { clear };
                    if *red_first { [red, green, blue, last] } else { [blue, green, red, last] }
                });
            }
            Write::Rgb48 => pack_with(target, pixels, |[blue, green, red, _]| [red, red, green, green, blue, blue]),
            Write::Rgba64 => pack_with(target, pixels, |[blue, green, red, alpha]| [red, red, green, green, blue, blue, alpha, alpha]),
            Write::Cmyk(inking) => pack_with(target, pixels, |pixel| inking.pixel(pixel)),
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
    for (out, pixel) in target.chunks_mut(to.bytes()).zip(source.chunks_exact(from.words())) {
        let color = match *pixel {
            [gray] => {
                let word = color_word(u16::from_le_bytes(gray)).to_le_bytes();
                [word, word, word, [u8::MAX; 2]]
            }
            [red, green, blue] => [red, green, blue, [u8::MAX; 2]],
            [red, green, blue, alpha, ..] => [red, green, blue, alpha],
            [] | [_, _] => continue,
        };
        let color = if to == Wide::Gray {
            let [red, green, blue, _] = color.map(u16::from_le_bytes);
            [gray_word(red, green, blue).to_le_bytes(); 4]
        } else {
            color
        };
        for (byte, value) in out.iter_mut().zip(color.as_flattened()) {
            *byte = *value;
        }
    }
}

impl Conversion {
    /// `from` から `to` への変換。`source` は元の絵のパレット、`target` は索引の形式へ変えるときのパレット。
    ///
    /// # 契約
    /// - 拒む: 要るパレットが無ければ断る @test(missing_palettes_are_refused)
    /// - 後: 変換。白黒と 256 段の灰色から、同じ色を並べたパレットの索引へは、同じ形式と同じくバイトをそのまま写す @test(conversions_match_the_measured_rules) @test(gray_palettes_keep_the_bytes)
    ///
    /// 篩型で絞らない: 列挙の値だけ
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
