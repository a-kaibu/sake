//! GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の、画素の大きさ、字の送り幅、行の上がりと下がり。
//!
//! 決まりは Windows 実機 (guest/dwgdilay.golden と guest/dwgdiseg.golden) で測った。

use sake_font::bytecode::Ppem;
use sake_font::sysface::{Face, FontFile};
use std::ops::RangeInclusive;

/// GDI に合わせて測る画素の格子。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// 一つの単位の画素の数 (画素の比と縦の倍率の積)。
    per_dip: f32,
    /// 字の大きさの画素の数 (端数を含む)。
    pixels: f32,
    /// 字の大きさの画素の数を、半分を上へ丸めたもの。
    ppem: u16,
}

impl Grid {
    /// 字の大きさ `size`、画素の比 `ratio`、縦の倍率 `stretch` の格子。
    ///
    /// # 契約
    /// - 拒む: 大きさと比と倍率の積が有限の正の数でないか、丸めた画素の数が 1 から 65535 の外なら `None`
    /// - 後: 画素の数は積、ppem は積を半分を上へ丸めた整数 @test(the_grid_rounds_the_size_to_the_nearest_pixel)
    #[must_use]
    pub fn new(size: f32, ratio: f32, stretch: f32) -> Option<Grid> {
        let per_dip = ratio * stretch;
        let pixels = size * per_dip;
        if !(per_dip.is_finite() && per_dip > 0.0 && pixels.is_finite() && pixels > 0.0) {
            return None;
        }
        let rounded = (pixels + 0.5).floor();
        if !(1.0..=65535.0).contains(&rounded) {
            return None;
        }
        Some(Grid { per_dip, pixels, ppem: low_half(rounded) })
    }

    /// 丸めた画素の数。
    #[must_use]
    pub const fn ppem(self) -> u16 {
        self.ppem
    }

    /// 画素の数 `count` の、単位の長さ。
    ///
    /// # 契約
    /// - 後: 画素の数に、一つの単位の画素の数の逆数を掛けた値 (Windows の丸め) @test(a_pixel_count_comes_back_in_dips)
    #[must_use]
    pub fn dips(self, count: u16) -> f32 {
        f32::from(count) * (1.0 / self.per_dip)
    }
}

/// 0 から 65535 の整数の値の小数を、16 ビットの整数にする。範囲の外は呼ぶ側が除く。
fn low_half(value: f32) -> u16 {
    let mut bits = 16_u32;
    let (mut made, mut rest) = (0_u16, value);
    while bits > 0 {
        bits = bits.saturating_sub(1);
        let weight = f32::from(1_u16 << bits);
        if rest >= weight {
            rest -= weight;
            made |= 1 << bits;
        }
    }
    made
}

/// 書体の送り幅を画素に合わせる仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hinting {
    /// 画素の大きさごとの送り幅の表 (hdmx) の無い書体: em の単位の送り幅を比例させる。
    Scaled,
    /// hdmx の表を持つ書体 (Segoe UI): 字の命令の決める画素の数。命令を実行できない字は `None`。`natural` は自然な測り方を測った書体の字。
    Instructed {
        /// 字の命令の決める画素の数。
        classic: Option<u16>,
        /// 自然な測り方を測った書体なら、その字。
        natural: Option<Measured>,
    },
}

/// GDI に合わせて測る字の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// グリフの番号。
    pub glyph: u16,
    /// em の画素の数。
    pub ppem: u16,
}

/// gasp の GASP_GRIDFIT。
const GRIDFIT: u16 = 1;

impl Hinting {
    /// 面 `face` (ファイル `file` の `index` 番目) の字 `cell` の、幅の決め方。
    ///
    /// # 契約
    /// - 後: hdmx の書体と、MS PGothic と MS UI Gothic は字の命令の幅 (LTSH・ビットマップ・命令の順)、Meiryo は比例の幅、他は比例 @test(the_kana_of_pgothic_take_the_widths_of_windows) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn of(file: &FontFile, face: &Face, index: usize, Cell { glyph, ppem }: Cell) -> Self {
        let measured = MeasuredFace::named(&face.english).filter(|_| face.weight == 400).map(|measured| Measured {
            face: measured,
            glyph,
            gridfit: face.behavior(u32::from(ppem)).is_some_and(|behavior| behavior & GRIDFIT != 0),
        });
        // Meiryo の classic の幅は比例 (命令を実行しない)。
        if let Some(measured) = measured.filter(|measured| measured.face == MeasuredFace::Meiryo) {
            let classic = face.advances.get(usize::from(glyph)).or_else(|| face.advances.last()).and_then(|&units| scaled(units, ppem, face.upm));
            return Self::Instructed { classic, natural: Some(measured) };
        }
        if file.table(index, *b"hdmx").is_none() && measured.is_none_or(|measured| measured.face != MeasuredFace::Gothic) {
            return Self::Scaled;
        }
        Self::Instructed { classic: file.instructed_advance(face, glyph, Ppem { wide: u32::from(ppem), tall: u32::from(ppem) }), natural: measured }
    }
}

/// 面 `face` の字 `cell` が、どの書体でも自然な測り方の幅を [`unhinted_natural`] で決められる字なら、prep がこの大きさのグリフの命令を止めるか。
///
/// # 契約
/// - 拒む: 命令を持つグリフ、埋め込みのビットマップのある大きさ、読めないグリフか実行できない prep なら `None`
/// - 後: [`FontFile::inhibits_instructions`] の値 @test(glyphs_without_instructions_need_no_measured_table)
#[must_use]
pub fn unhinted(file: &FontFile, face: &Face, Cell { glyph, ppem }: Cell) -> Option<bool> {
    if face.has_strike(u32::from(ppem)) || !file.is_plain_glyph(face, glyph)? {
        return None;
    }
    file.inhibits_instructions(face, ppem)
}

/// em の単位の送り幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proportion {
    /// 送り幅 (em の単位)。
    pub units: u16,
    /// em の単位。
    pub upm: u16,
}

/// 命令で動かないグリフの、自然な測り方の送り幅の画素の数。`instructions_off` は prep がグリフの命令を止めるか。
///
/// 送り幅を 1/64 画素に丸め、prep が命令を止める 2 ppem 以上の他は 1/12 画素を経て、整数の画素に丸める (どの丸めも半分は上へ)。CI の Windows の
/// 全ての書体の、命令の無いグリフの、埋め込みのビットマップの無い大きさで一致する (docs/measured/dwrite.md)。
///
/// # 契約
/// - 拒む: em の単位が 0 か、画素の数が 16 ビットを越えれば `None`
/// - 後: 比例の幅と 1 画素より離れない整数の画素の数 @test(unhinted_widths_round_through_twelfths)
#[must_use]
pub fn unhinted_natural(Proportion { units, upm }: Proportion, ppem: u16, instructions_off: bool) -> Option<u16> {
    let upm = u64::from(upm);
    let fine = u64::from(units).checked_mul(u64::from(ppem))?.checked_mul(64)?.checked_add(upm / 2)?.checked_div(upm)?;
    let pixels = if instructions_off && ppem >= 2 {
        fine.checked_add(32)? / 64
    } else {
        (fine.checked_mul(12)?.checked_add(32)? / 64).checked_add(6)? / 12
    };
    u16::try_from(pixels).ok()
}

/// 自然な測り方を Windows 実機で測った書体の字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measured {
    /// 測った書体。
    pub face: MeasuredFace,
    /// グリフの番号。
    pub glyph: u16,
    /// この大きさの gasp が格子への合わせ (GASP_GRIDFIT) を許すか。
    pub gridfit: bool,
}

/// 自然な測り方の幅を Windows 実機で測った書体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasuredFace {
    /// Segoe UI。
    SegoeUi,
    /// Microsoft Sans Serif。
    SansSerif,
    /// MS PGothic と MS UI Gothic (ビットマップの無い大きさ)。
    Gothic,
    /// Meiryo と Meiryo UI。
    Meiryo,
}

impl MeasuredFace {
    /// 英語の家族の名前が `english` の書体が、測った書体ならそれ。
    ///
    /// # 契約
    /// - 後: 測った 6 つの家族の名前だけに答える @test(only_the_measured_families_are_named)
    #[must_use]
    pub fn named(english: &[u16]) -> Option<Self> {
        [("Segoe UI", Self::SegoeUi), ("Microsoft Sans Serif", Self::SansSerif), ("MS PGothic", Self::Gothic), ("MS UI Gothic", Self::Gothic), ("Meiryo", Self::Meiryo), ("Meiryo UI", Self::Meiryo)]
            .into_iter()
            .find(|(name, _)| name.encode_utf16().eq(english.iter().copied()))
            .map(|(_, face)| face)
    }

    /// 測った ppem の範囲。
    const fn sizes(self) -> RangeInclusive<u16> {
        match self {
            Self::SegoeUi | Self::SansSerif => 1..=128,
            Self::Gothic | Self::Meiryo => 6..=64,
        }
    }

    /// この大きさのグリフの幅を、字の命令が決めるか。`strike` は埋め込みのビットマップのある大きさか。
    fn instructed(self, glyph: u16, ppem: u16, strike: bool) -> bool {
        match self {
            Self::SegoeUi => ppem == 11 && O_FAMILY.contains(&glyph) || glyph == COMPOSED && (ppem > 64 || COMPOSED_SIZES.contains(&ppem)),
            Self::SansSerif => SANS_SIZES.contains(&ppem) && SANS_AT_SIZES.contains(&glyph),
            Self::Gothic => strike,
            Self::Meiryo => false,
        }
    }
}

/// 11 ppem で字の命令が自然な測り方の幅も決めるグリフ: 'o' (82) と、それを部品にして送り幅を使う合成の字。
const O_FAMILY: [u16; 42] = [
    82, 121, 122, 123, 124, 125, 281, 367, 369, 463, 472, 533, 644, 646, 648, 650, 652, 654, 656, 816, 818, 820, 822, 949, 950, 951, 952, 953, 954, 997, 998, 1276, 1329, 1331, 1352,
    1354, 1356, 1358, 1601, 1905, 3244, 4041,
];
/// 字の命令が自然な測り方の幅も決めるもう一つのグリフ (文字表に無い合成の字) と、そうなる ppem。
const COMPOSED: u16 = 3005;
/// [`COMPOSED`] の幅を字の命令が決める 64 以下の ppem (65 以上は全て)。
const COMPOSED_SIZES: [u16; 27] = [16, 19, 22, 25, 28, 31, 34, 37, 39, 40, 42, 43, 45, 46, 48, 49, 51, 52, 54, 55, 57, 58, 60, 61, 62, 63, 64];

/// Microsoft Sans Serif の [`SANS_SIZES`] で字の命令が自然な測り方の幅も決めるグリフ。
const SANS_AT_SIZES: [u16; 42] = [
    76, 77, 79, 116, 117, 213, 225, 353, 355, 360, 557, 559, 575, 739, 741, 1057, 1058, 1376, 1378, 1386, 1388, 1390, 1392, 1825, 1829, 1879, 1911, 1930, 1932, 1994, 1996, 1999, 2099, 2503, 2504, 2845, 2862, 2968, 2978, 3983, 3995, 4202,
];
/// [`SANS_AT_SIZES`] の幅を字の命令が決める ppem。
const SANS_SIZES: [u16; 4] = [28, 46, 72, 90];

/// 自然な測り方の、送り幅 `units` のグリフの画素の数。`classic` は字の命令の決める画素の数。
///
/// 送り幅を 1/64 画素に丸め、gasp が格子への合わせを許さない 2 から 8 ppem の他は 1/12 画素を経て、整数の画素に丸める (どの丸めも半分は上へ)。CI の
/// Windows の全てのグリフの幅と違う所は字の命令の幅になる ([`MeasuredFace::instructed`])。
fn natural_advance(Letter { units, upm, strike, .. }: Letter, ppem: u16, Measured { face, glyph, gridfit }: Measured, classic: Option<u16>) -> Option<u16> {
    if !face.sizes().contains(&ppem) {
        return None;
    }
    if face.instructed(glyph, ppem, strike) {
        return classic;
    }
    // 測った書体の prep が命令を止めるのは、gasp が格子への合わせを許さない 8 ppem までと同じ (Meiryo の gasp は 10 ppem まで合わせないが、prep は 9 と 10 を止めない)。
    unhinted_natural(Proportion { units, upm }, ppem, !gridfit && ppem <= 8)
}

/// 送り幅を決める書体と字の性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter {
    /// グリフの送り幅 (em の単位)。
    pub units: u16,
    /// em の単位。
    pub upm: u16,
    /// 等幅の書体の平均の幅 (等幅でなければ `None`)。
    pub fixed_average: Option<u16>,
    /// 送り幅を画素に合わせる仕方。
    pub hinting: Hinting,
    /// この大きさに埋め込みビットマップのある書体か。
    pub strike: bool,
}

/// 格子 `grid` の、字 `letter` の送り幅の画素の数。`natural` は自然な測り方。
///
/// # 契約
/// - 拒む: 命令を実行できない字と、溢れる幅と、値の決まらない自然な測り方 (測っていない書体と、測った大きさの外の、hdmx の表を持つ書体かビットマップの無い大きさの可変幅の書体) なら `None`
/// - 後: 等幅の書体の全角は半角の画素の数の 2 倍。ただし画素の数の端数がちょうど半分のときと、ビットマップの無い大きさの自然な測り方は比例。他は比例 (半分は上へ) @test(a_fixed_pitch_full_width_is_two_halves) @test(sake::guests dwgdilay::the_default_host_matches_windows)
/// - 後: hdmx の表を持つ書体の classic は、字の命令の決めた画素の数 @test(instructed_letters_take_the_width_of_their_instructions) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
/// - 後: 測った書体の自然な測り方は、1/64 画素 (格子への合わせを許す大きさは 1/12 画素も) を経た比例の幅か、命令の幅を使うグリフと大きさでは命令の幅 @test(measured_natural_widths_are_those_of_windows) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
#[must_use]
pub fn advance(letter: Letter, grid: Grid, natural: bool) -> Option<u16> {
    if let Hinting::Instructed { classic, natural: measured } = letter.hinting {
        if !natural {
            return classic;
        }
        return natural_advance(letter, grid.ppem, measured?, classic);
    }
    let linear = scaled(letter.units, grid.ppem, letter.upm)?;
    let smooth = natural && !letter.strike;
    let Some(average) = letter.fixed_average else { return (!smooth).then_some(linear) };
    let full = average.checked_mul(2) == Some(letter.units);
    if smooth || !full || grid.pixels.fract() == 0.5 {
        return Some(linear);
    }
    scaled(average, grid.ppem, letter.upm)?.checked_mul(2)
}

/// `units` を em の単位 `upm` の書体の `ppem` 画素の大きさの画素の数にする (半分は上へ)。
fn scaled(units: u16, ppem: u16, upm: u16) -> Option<u16> {
    let twice = u64::from(units).checked_mul(u64::from(ppem))?.checked_mul(2)?.checked_add(u64::from(upm))?;
    u16::try_from(twice.checked_div(u64::from(upm).checked_mul(2)?)?).ok()
}

/// 書体の設計の上がりと下がり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Design {
    /// 上がり。
    pub ascent: u16,
    /// 下がり。
    pub descent: u16,
    /// em の単位。
    pub upm: u16,
}

/// 行の基線から上と下の画素の数。
///
/// # 契約
/// - 拒む: 読めない VDMX か、溢れる値なら `None`
/// - 後: VDMX の表 `vdmx` の 1 対 1 の比の組に ppem があればその yMax と -yMin、なければ設計の上がりと下がり `design` を画素の数 (端数を含む) で比例させ半分を上へ丸めた値 @test(the_line_follows_the_vdmx_table) @test(sake::guests dwgdilay::the_default_host_matches_windows)
#[must_use]
pub fn line(vdmx: Option<&[u8]>, Design { ascent, descent, upm }: Design, grid: Grid) -> Option<(u16, u16)> {
    if let Some(table) = vdmx
        && let Device::Listed(above, below) = device_line(table, grid.ppem)?
    {
        return Some((above, below));
    }
    let rounded = |units: u16| {
        let value = (f32::from(units) * grid.pixels / f32::from(upm) + 0.5).floor();
        (0.0..=65535.0).contains(&value).then(|| low_half(value))
    };
    Some((rounded(ascent)?, rounded(descent)?))
}

/// VDMX の表が大きさに持つ値。
enum Device {
    /// その大きさの上がりと下がり。
    Listed(u16, u16),
    /// 1 対 1 の比の組か、その大きさの行が無い。
    Unlisted,
}

/// VDMX の表 `table` の 1 対 1 の比の組の、大きさ `ppem` の値。
///
/// # 契約
/// - 拒む: 表が途中で切れるか、下がりが正なら `None`
fn device_line(table: &[u8], ppem: u16) -> Option<Device> {
    let word = |at: usize| Some(u16::from_be_bytes(*table.get(at..at.checked_add(2)?)?.first_chunk()?));
    let ratios = usize::from(word(4)?);
    let mut group = None;
    for index in 0..ratios {
        let at = index.checked_mul(4)?.checked_add(6)?;
        let [_, across, from, to] = *table.get(at..at.checked_add(4)?)?.first_chunk()?;
        let square = across == 0 && from == 0 && to == 0 || across == 1 && from <= 1 && to >= 1;
        if square {
            let offset = ratios.checked_mul(4)?.checked_add(6)?.checked_add(index.checked_mul(2)?)?;
            group = Some(usize::from(word(offset)?));
            break;
        }
    }
    let Some(group) = group else { return Some(Device::Unlisted) };
    let records = usize::from(word(group)?);
    for index in 0..records {
        let at = group.checked_add(4)?.checked_add(index.checked_mul(6)?)?;
        if word(at)? == ppem {
            let above = u16::try_from(word(at.checked_add(2)?)?.cast_signed()).ok()?;
            let below = u16::try_from(word(at.checked_add(4)?)?.cast_signed().checked_neg()?).ok()?;
            return Some(Device::Listed(above, below));
        }
    }
    Some(Device::Unlisted)
}

#[cfg(test)]
mod tests;
