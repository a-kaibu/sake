//! GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の、画素の大きさ、字の送り幅、行の上がりと下がり。
//!
//! 決まりは Windows 実機 (guest/dwgdilay.golden と guest/dwgdiseg.golden) で測った。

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

/// 自然な測り方を Windows 実機で測った書体 (Segoe UI) の字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measured {
    /// グリフの番号。
    pub glyph: u16,
    /// この大きさの gasp が格子への合わせ (GASP_GRIDFIT) を許すか。
    pub gridfit: bool,
}

/// 自然な測り方を測った一番小さい ppem。
const SMALLEST_MEASURED: u16 = 6;
/// 自然な測り方を測った一番大きい ppem。
const LARGEST_MEASURED: u16 = 64;

/// 11 ppem で字の命令が自然な測り方の幅も決めるグリフ: 'o' (82) と、それを部品にして送り幅を使う合成の字。
const O_FAMILY: [u16; 42] = [
    82, 121, 122, 123, 124, 125, 281, 367, 369, 463, 472, 533, 644, 646, 648, 650, 652, 654, 656, 816, 818, 820, 822, 949, 950, 951, 952, 953, 954, 997, 998, 1276, 1329, 1331, 1352,
    1354, 1356, 1358, 1601, 1905, 3244, 4041,
];
/// 字の命令が自然な測り方の幅も決めるもう一つのグリフ (文字表に無い合成の字) と、そうなる ppem。
const COMPOSED: u16 = 3005;
/// [`COMPOSED`] の幅を字の命令が決める ppem。
const COMPOSED_SIZES: [u16; 27] = [16, 19, 22, 25, 28, 31, 34, 37, 39, 40, 42, 43, 45, 46, 48, 49, 51, 52, 54, 55, 57, 58, 60, 61, 62, 63, 64];

/// 自然な測り方の、送り幅 `letter.units` のグリフの画素の数。`classic` は字の命令の決める画素の数。
///
/// 送り幅を 1/64 画素に丸め、gasp が格子への合わせを許す大きさでは 1/12 画素を経て、整数の画素に丸める (どの丸めも半分は上へ)。CI の
/// Windows の segoeui.ttf の全てのグリフの 6 から 64 ppem (318,246 件) のうち、この式と違う 69 件は字の命令の幅になる。
fn natural_advance(units: u16, upm: u16, ppem: u16, Measured { glyph, gridfit }: Measured, classic: Option<u16>) -> Option<u16> {
    if !(SMALLEST_MEASURED..=LARGEST_MEASURED).contains(&ppem) {
        return None;
    }
    if ppem == 11 && O_FAMILY.contains(&glyph) || glyph == COMPOSED && COMPOSED_SIZES.contains(&ppem) {
        return classic;
    }
    let fine = scaled(units, ppem.checked_mul(64)?, upm)?;
    if !gridfit {
        return scaled(fine, 1, 64);
    }
    scaled(scaled(fine, 12, 64)?, 1, 12)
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
/// - 拒む: 命令を実行できない字と、溢れる幅と、値の決まらない自然な測り方 (hdmx の表を持つ書体のうち測っていない書体か 6 から 64 ppem の外の大きさと、ビットマップの無い大きさの可変幅の書体) なら `None`
/// - 後: 等幅の書体の全角は半角の画素の数の 2 倍。ただし画素の数の端数がちょうど半分のときと、ビットマップの無い大きさの自然な測り方は比例。他は比例 (半分は上へ) @test(a_fixed_pitch_full_width_is_two_halves) @test(sake::guests dwgdilay::the_default_host_matches_windows)
/// - 後: hdmx の表を持つ書体の classic は、字の命令の決めた画素の数 @test(instructed_letters_take_the_width_of_their_instructions) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
/// - 後: 測った書体の自然な測り方は、1/64 画素 (格子への合わせを許す大きさは 1/12 画素も) を経た比例の幅か、命令の幅を使うグリフと大きさでは命令の幅 @test(measured_natural_widths_are_those_of_windows) @test(sake::guests dwgdiseg::the_default_host_matches_windows)
#[must_use]
pub fn advance(letter: Letter, grid: Grid, natural: bool) -> Option<u16> {
    if let Hinting::Instructed { classic, natural: measured } = letter.hinting {
        if !natural {
            return classic;
        }
        return natural_advance(letter.units, letter.upm, grid.ppem, measured?, classic);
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

/// 行の基線から上と下の画素の数。
///
/// # 契約
/// - 拒む: 読めない VDMX か、溢れる値なら `None`
/// - 後: VDMX の表 `vdmx` の 1 対 1 の比の組に ppem があればその yMax と -yMin、なければ設計の上がりと下がり `[ascent, descent]` を画素の数 (端数を含む) で比例させ半分を上へ丸めた値 @test(the_line_follows_the_vdmx_table) @test(sake::guests dwgdilay::the_default_host_matches_windows)
#[must_use]
pub fn line(vdmx: Option<&[u8]>, [ascent, descent]: [u16; 2], upm: u16, grid: Grid) -> Option<(u16, u16)> {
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
