//! IWICPalette。全て Windows 実機 (guest/wicpalette.golden) で測った。失敗した初期化は前の中身を残し、最後のエラーはどの方法も変えない。

use sake_image::{Census, Conversion, Format, Palette, Predefined};
use sake_winapi::args::{Bool32, ComObject, DataLength, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, foreign, given, settled};

use crate::converting::refusal;
use crate::refusal::Refusal;
use crate::source::pixels::row_len;

#[cfg(kani)]
mod proofs;
pub mod sampling;
#[cfg(test)]
mod tests;

/// 形式 `format` で幅 `width` の行を詰めた画素 `rows` の色から、`count` 色までのパレットを選ぶ。
///
/// # 契約
/// - 拒む: 変えられない色は [`refusal`] の答え
/// - 後: 全ての行を一度読んで選んだパレット @test(sake_windowscodecs_core::palette::tests::picked_colors_fit_the_count) @test(sake::guests wicoptimal::the_default_host_matches_windows) @test(sake::guests wicguestpal::the_default_host_matches_windows)
pub fn picked(format: Format, colors: Option<&Palette>, width: u32, rows: &[u8], count: usize, transparent: bool) -> Result<Palette, Refusal> {
    let conversion = Conversion::new(format, colors, Format::Bgra32, None).map_err(refusal)?;
    let mut line = vec![0; row_len(Format::Bgra32, width)?];
    let mut census = Census::default();
    for row in rows.chunks(row_len(format, width)?.max(1)) {
        conversion.row(width, row, &mut line);
        census.count_row(&line);
    }
    census.palette(count, transparent).ok_or(Refusal::InvalidArgument)
}

/// パレットの物を番地で引く。
pub trait Palettes {
    /// 番地 `at` のパレット。WIC のパレットでなければ `None`。
    fn palette(&self, at: u32) -> Option<&Palette>;

    /// [`Palettes::palette`] を書き換えられる形で。
    fn palette_mut(&mut self, at: u32) -> Option<&mut Palette>;
}

/// パレットの方法の借りる状態。
pub struct State<'a> {
    /// パレットの物。
    pub palettes: &'a mut dyn Palettes,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 引数のパレットの中身。
///
/// # 契約
/// - 拒む: NULL は E_INVALIDARG、パレットでなければ `NotWicObject` で止まる
/// - 後: パレットの中身 @test(sake_windowscodecs_core::palette::tests::other_objects_stop)
fn argument(palettes: &dyn Palettes, this: ComObject) -> Result<&Palette, Stop> {
    given(this.0)?;
    Ok(palettes.palette(this.0).ok_or_else(foreign)?)
}

/// パレット `this` の中身を `palette` にする。
///
/// # 契約
/// - 拒む: パレットでなければ `NotWicObject` で止まる
/// - 後: パレットの中身は `palette` @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
fn put(palettes: &mut dyn Palettes, this: ComObject, palette: Palette) -> Result<(), Stop> {
    *palettes.palette_mut(this.0).ok_or_else(foreign)? = palette;
    Ok(())
}

/// WICBitmapPaletteType の決まったパレット。
///
/// # 契約
/// - 拒む: 決まったパレットの番号 (2〜12) でなければ `None`
/// - 後: 番号のパレット。[`number_of`] で元に戻る @kani(wic_palette_types_round_trip) @test(sake::guests wicpalette::the_default_host_matches_windows)
#[must_use]
pub const fn predefined_of(number: u32) -> Option<Predefined> {
    match number {
        2 => Some(Predefined::BlackWhite),
        3 => Some(Predefined::Halftone8),
        4 => Some(Predefined::Halftone27),
        5 => Some(Predefined::Halftone64),
        6 => Some(Predefined::Halftone125),
        7 => Some(Predefined::Halftone216),
        8 => Some(Predefined::Halftone252),
        9 => Some(Predefined::Halftone256),
        10 => Some(Predefined::Gray4),
        11 => Some(Predefined::Gray16),
        12 => Some(Predefined::Gray256),
        _ => None,
    }
}

/// パレットの WICBitmapPaletteType。
///
/// # 契約
/// - 後: 決まったパレットなら 2〜12、色を渡したパレットは 0 (WICBitmapPaletteTypeCustom) @kani(wic_palette_types_round_trip) @test(sake::guests wicpalette::the_default_host_matches_windows)
const fn number_of(kind: Option<Predefined>) -> u32 {
    match kind {
        None => 0,
        Some(Predefined::BlackWhite) => 2,
        Some(Predefined::Halftone8) => 3,
        Some(Predefined::Halftone27) => 4,
        Some(Predefined::Halftone64) => 5,
        Some(Predefined::Halftone125) => 6,
        Some(Predefined::Halftone216) => 7,
        Some(Predefined::Halftone252) => 8,
        Some(Predefined::Halftone256) => 9,
        Some(Predefined::Gray4) => 10,
        Some(Predefined::Gray16) => 11,
        Some(Predefined::Gray256) => 12,
    }
}

/// IWICPalette::InitializePredefined。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる
/// - 後: 決まったパレットの番号でなければ E_INVALIDARG。他は中身をそのパレットにして S_OK (0 でない `transparent` なら透明な色を足す) @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::predefined_palettes_keep_their_number)
pub fn initialize_predefined(state: State<'_>, (this, number, transparent): (ComObject, EnumNumber, Bool32)) -> Result<Answer, Halt> {
    settled(match predefined_of(number.0) {
        None => Err(Refusal::InvalidArgument.into()),
        Some(kind) => put(state.palettes, this, Palette::predefined(kind, transparent.0 != 0)),
    })
}

/// IWICPalette::InitializeCustom。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる。色を読めなければ access violation
/// - 後: 257 色以上と、色があるのに NULL の並びは E_INVALIDARG。他は中身を渡した色にして S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
pub fn initialize_custom(mut state: State<'_>, (this, colors, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    settled(customized(&mut state, this, colors, count.0))
}

/// [`initialize_custom`] の中身。
///
/// # 契約
/// - 拒む: [`initialize_custom`] の拒むもの
/// - 後: パレットの中身は渡した色 @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
fn customized(state: &mut State<'_>, this: ComObject, colors: Va, count: u32) -> Result<(), Stop> {
    if count > 256 || (count > 0 && colors.get() == 0) {
        return Err(Refusal::InvalidArgument.into());
    }
    let mut held = Vec::new();
    let mut at = colors.get();
    for _ in 0..count {
        held.push(u32::from_le_bytes(state.guest.read(Va::new(at))?));
        at = at.wrapping_add(4);
    }
    put(state.palettes, this, Palette::custom(held).ok_or(Refusal::InvalidArgument)?)
}

/// IWICPalette::InitializeFromPalette。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる
/// - 後: NULL は E_INVALIDARG。他は中身を渡したパレットの写しにして S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
pub fn initialize_from_palette(state: State<'_>, (this, from): (ComObject, ComObject)) -> Result<Answer, Halt> {
    settled(argument(state.palettes, from).cloned().and_then(|palette| put(state.palettes, this, palette)))
}

/// パレットから求めた語を出力先へ書く。
///
/// # 契約
/// - 拒む: 出力先の NULL は E_INVALIDARG、書けなければ access violation、パレットでない物なら `NotWicObject` で止まる
/// - 後: 出力先に `of` の答え @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
fn told(mut state: State<'_>, this: ComObject, out: Va, of: fn(&Palette) -> u32) -> Result<Answer, Halt> {
    settled(given(out.get()).map_err(Stop::from).and_then(|()| {
        let word = of(argument(state.palettes, this)?);
        Ok(state.guest.write(out, &word.to_le_bytes())?)
    }))
}

/// IWICPalette::GetType。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は WICBitmapPaletteType を書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::predefined_palettes_keep_their_number)
pub fn get_type(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |palette| number_of(palette.kind()))
}

/// IWICPalette::GetColorCount。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は色の数を書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
pub fn get_color_count(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, Palette::count)
}

/// IWICPalette::GetColors。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: 並びか数の出力先の NULL は E_INVALIDARG。他は `count` 色までを書き、書いた数を書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
pub fn get_colors(mut state: State<'_>, (this, count, colors, actual): (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    settled(given(colors.get()).and(given(actual.get())).map_err(Stop::from).and_then(|()| {
        let mut bytes = Vec::new();
        let mut written = 0_u32;
        for (color, _) in argument(state.palettes, this)?.colors().iter().zip(0..count.0) {
            bytes.extend_from_slice(&color.to_le_bytes());
            written = written.saturating_add(1);
        }
        state.guest.write(colors, &bytes)?;
        Ok(state.guest.write(actual, &written.to_le_bytes())?)
    }))
}

/// IWICPalette::IsBlackWhite。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は黒と白の 2 色だけかを書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::predefined_palettes_keep_their_number)
pub fn is_black_white(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |palette| u32::from(palette.is_black_white()))
}

/// IWICPalette::IsGrayscale。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は不透明な灰色だけかを書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::predefined_palettes_keep_their_number)
pub fn is_grayscale(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |palette| u32::from(palette.is_gray()))
}

/// IWICPalette::HasAlpha。
///
/// # 契約
/// - 拒む: パレットでない物なら `NotWicObject` で止まる。書けなければ access violation
/// - 後: NULL は E_INVALIDARG。他は不透明でない色があるかを書いて S_OK @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake_windowscodecs_core::palette::tests::custom_colors_come_back)
pub fn has_alpha(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told(state, this, out, |palette| u32::from(palette.has_alpha()))
}
