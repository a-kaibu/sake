//! 8 ビットの画素の行の読み書き。

use super::*;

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

impl Read {
    /// 形式の読み方。
    ///
    /// # 契約
    /// - 拒む: 索引の形式でパレットが無ければ断る @test(missing_palettes_are_refused)
    /// - 後: 形式の読み方 @test(conversions_match_the_measured_rules)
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

/// `N` バイトずつの画素を読む。
///
/// # 契約
/// - 後: 先頭からの画素。`source` が足りない所は変えない @test(conversions_match_the_measured_rules)
#[flux_rs::spec(fn(&mut [[u8; _]], &[u8], F))]
pub(super) fn unpack_with<const N: usize, F: Fn([u8; N]) -> Pixel>(pixels: &mut [Pixel], source: &[u8], read: F) {
    for (pixel, &bytes) in pixels.iter_mut().zip(source.as_chunks::<N>().0) {
        *pixel = read(bytes);
    }
}

/// 画素を `N` バイトずつ書く。
///
/// # 契約
/// - 後: 先頭からの画素。`target` が足りない所は書かない @test(conversions_match_the_measured_rules)
#[flux_rs::spec(fn(&mut [u8], &[[u8; _]], F))]
pub(super) fn pack_with<const N: usize, F: Fn(Pixel) -> [u8; N]>(target: &mut [u8], pixels: &[Pixel], write: F) {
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

/// 灰色の画素の表 (`top` が白)。
///
/// # 契約
/// - 後: 番目を 0〜255 に等分した灰色の、256 個の画素。`top` を超える番目は不透明な黒 @test(conversions_match_the_measured_rules)
pub(super) fn grays(top: u8) -> Vec<Pixel> {
    let mut table = vec![BLACK; 256];
    let step = u8::MAX / top.at_least_one();
    for (pixel, at) in table.iter_mut().zip(0..=top) {
        let gray = at.wrapping_mul(step);
        *pixel = [gray, gray, gray, u8::MAX];
    }
    table
}
