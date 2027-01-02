//! GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の、画素の大きさ、字の送り幅、行の上がりと下がり。
//!
//! 決まりは Windows 実機 (guest/dwgdilay.golden と guest/dwgdiseg.golden) で測った。

use sake_font::bytecode::Ppem;
use sake_font::sysface::{Face, FontFile};

mod natural;
pub use natural::{MeasuredFace, Natural, Proportion, unhinted, unhinted_natural};

/// GDI に合わせて測る画素の格子。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// 一つの単位の画素の数 (画素の比と縦の倍率の積)。
    per_dip: f32,
    /// 字の大きさの画素の数 (端数を含む)。
    pixels: f32,
    /// 字の大きさの画素の数を、半分を上へ丸めたもの。
    ppem: u16,
    /// 縦の倍率。
    stretch: f32,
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
        Some(Grid { per_dip, pixels, ppem: low_half(rounded), stretch })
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
    /// hdmx の表を持つ書体 (Segoe UI): 字の命令の決める画素の数。命令を実行できない字は `None`。`natural` は自然な測り方を測った書体の幅。
    Instructed {
        /// 字の命令の決める画素の数。
        classic: Option<u16>,
        /// 自然な測り方で答えられる書体と大きさなら、その幅の決め方。
        natural: Option<Natural>,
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

impl Hinting {
    /// 面 `face` (ファイル `file` の `index` 番目) の字 `cell` の、幅の決め方。`natural` が偽なら自然な測り方の幅は求めない。
    ///
    /// # 契約
    /// - 後: hdmx の書体と、MS PGothic と MS UI Gothic と Verdana は字の命令の幅 (LTSH・ビットマップ・命令の順)、Meiryo は比例の幅、他は比例 @test(the_kana_of_pgothic_take_the_widths_of_windows) @test(verdana_takes_the_widths_of_its_instructions) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn of(file: &FontFile, face: &Face, index: usize, Cell { glyph, ppem }: Cell, natural: bool) -> Self {
        let measured = MeasuredFace::named(&face.english).filter(|_| face.weight == 400);
        let smooth = |classic| measured.filter(|_| natural).and_then(|measured| measured.natural(file, face, Cell { glyph, ppem }, classic));
        // Meiryo の classic の幅は比例 (命令を実行しない)。
        if measured == Some(MeasuredFace::Meiryo) {
            let classic = face.advances.get(usize::from(glyph)).or_else(|| face.advances.last()).and_then(|&units| scaled(units, ppem, face.upm));
            return Self::Instructed { classic, natural: smooth(classic) };
        }
        if file.table(index, *b"hdmx").is_none() && !matches!(measured, Some(MeasuredFace::Gothic | MeasuredFace::Verdana)) {
            return Self::Scaled;
        }
        let classic = file.instructed_advance(face, glyph, Ppem { wide: u32::from(ppem), tall: u32::from(ppem) });
        Self::Instructed { classic, natural: smooth(classic) }
    }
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
/// - 後: 測った書体の自然な測り方は、[`Natural`] の幅 @test(the_natural_widths_of_the_machine_fonts_are_those_of_windows) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
#[must_use]
pub fn advance(letter: Letter, grid: Grid, natural: bool) -> Option<u16> {
    if let Hinting::Instructed { classic, natural: measured } = letter.hinting {
        if !natural {
            return classic;
        }
        return match measured? {
            Natural::Proportional { instructions_off } => unhinted_natural(Proportion { units: letter.units, upm: letter.upm }, grid.ppem, instructions_off),
            Natural::Instructed(pixels) => Some(pixels),
        };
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

/// 機械のフォントの面一つ。
#[derive(Clone, Copy)]
pub struct Faced<'a> {
    /// ファイル。
    pub file: &'a FontFile,
    /// 面。
    pub face: &'a Face,
    /// ファイルの中の面の番号。
    pub index: usize,
}

/// 送り幅を求める字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    /// グリフの番号。
    pub glyph: u16,
    /// em の単位の送り幅。
    pub units: u16,
}

/// 面 `on` の字 `sent` の、格子 `grid` の送り幅の画素の数。
///
/// # 契約
/// - 拒む: [`advance`] の決められない字なら `None`
/// - 後: 命令を持たない自然な測り方の字は [`unhinted_natural`]、他は [`advance`] @test(tests::a_letter_takes_the_advance_of_its_face) @test(sake::guests dwgdilay::the_default_host_matches_windows) @test(sake::guests dwgca::the_default_host_matches_windows)
#[must_use]
pub fn letter_pixels(on: Faced<'_>, grid: Grid, natural: bool, Sent { glyph, units }: Sent) -> Option<u16> {
    let Faced { file, face, index } = on;
    let ppem = grid.ppem();
    if let Some(off) = if natural { unhinted(file, face, Cell { glyph, ppem }) } else { None } {
        return unhinted_natural(Proportion { units, upm: face.upm }, ppem, off);
    }
    let average = u16::try_from(face.average_width).ok().filter(|_| face.fixed_pitch);
    let hinting = Hinting::of(file, face, index, Cell { glyph, ppem }, natural);
    let letter = Letter { units, upm: face.upm, fixed_average: average, hinting, strike: face.has_strike(u32::from(ppem)) };
    advance(letter, grid, natural)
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
/// - 後: 画素の数に縦の倍率をもう一度掛けた大きさで、VDMX の表にあれば ([`listed_line`]) その値、なければ設計の値を比例させて半分を上へ丸めた画素の数を、em の単位へ戻して丸め、格子の画素の数の大きさで丸めた値 (Windows は行列の倍率を二度掛ける) @test(the_line_follows_the_vdmx_table) @test(a_stretched_line_is_hinted_twice_stretched_and_brought_back) @test(sake::guests dwgdiline::the_default_host_matches_windows)
#[must_use]
pub fn line(vdmx: Option<&[u8]>, Design { ascent, descent, upm }: Design, grid: Grid) -> Option<(u16, u16)> {
    let pixels = grid.pixels * grid.stretch;
    let listed = listed_line(vdmx, pixels).ok()?;
    let fitted = |design: u16, listed: Option<u16>| {
        let count = if let Some(count) = listed { count } else { pixels_of(design, pixels, upm)? };
        let units = whole((f32::from(count) * (f32::from(upm) / pixels) + 0.5).floor())?;
        pixels_of(units, grid.pixels, upm)
    };
    Some((fitted(ascent, listed.map(|(above, _)| above))?, fitted(descent, listed.map(|(_, below)| below))?))
}

/// VDMX の表が読めない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrokenTable;

/// VDMX の表 `vdmx` の 1 対 1 の比の組の、画素の数 `pixels` (端数を含む) を丸めた大きさの上がりと下がりの画素の数。
///
/// # 契約
/// - 拒む: 読めない VDMX なら [`BrokenTable`]
/// - 後: 表と、比の組と、大きさの行が揃えばその yMax と -yMin、他は `None` @test(the_line_follows_the_vdmx_table) @test(sake::guests dwgdiline::the_default_host_matches_windows)
pub fn listed_line(vdmx: Option<&[u8]>, pixels: f32) -> Result<Option<(u16, u16)>, BrokenTable> {
    let (Some(table), Some(ppem)) = (vdmx, whole((pixels + 0.5).floor()).filter(|ppem| *ppem > 0)) else { return Ok(None) };
    Ok(match device_line(table, ppem).ok_or(BrokenTable)? {
        Device::Listed(above, below) => Some((above, below)),
        Device::Unlisted => None,
    })
}

/// em の単位の数 `units` の、画素の数 `pixels` の大きさでの画素の数。
fn pixels_of(units: u16, pixels: f32, upm: u16) -> Option<u16> {
    whole((f32::from(units) * pixels / f32::from(upm) + 0.5).floor())
}

/// 整数の値の小数を 16 ビットの整数にする。収まらなければ `None`。
pub(crate) fn whole(value: f32) -> Option<u16> {
    (0.0..=65535.0).contains(&value).then(|| low_half(value))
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
