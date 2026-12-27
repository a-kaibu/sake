//! 字の並びの大きさ (gdi32 の `GetTextExtentPoint32A`・`GetTextExtentPointA` と、user32 の DrawTextW が使う一文字の幅)。
//!
//! Windows 実機で測った規則:
//! - GetTextExtentPointA は GetTextExtentPoint32A と同じ答え (808 の guest/wiztext.ja-golden)。
//! - 空でない並びを測ると最後のエラーが 0 になる。空の並びは変えない (同じ出力)。
//! - ビットマップの書体の ASCII だけの並びは、Windows が覚えた幅で答えられると最後のエラーを変えない。プロセスで初めてなら必ず覚えて
//!   いないので 0 になる (guest/extfirst.ja-golden)。先に他の測り方をした後は、覚えているかがハンドルの値で決まり、実行のたびに変わる
//!   (docs/measured/gdi32.md)。sake は覚えていたときの答えを選ぶ。
//! - 日本語版 Windows の ＭＳ Ｐゴシック は CP932 の文字の幅の和。対応の無い二バイトと、終わりの第一バイトだけは U+30FB の幅。

use sake_save::Save;
use crate::text::TextDc;
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::args::{DataLength, Hdc};
use sake::win::api::{Api, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Gdi;
use crate::api::dc_ref_of;
use sake::win::kernel32::codepage::{self, cp932::{self, Encoded, Invalid}};

use super::encoding::{Unit, is_trail, units};
use super::font::Font;
use super::raster::{self, raster_of};
use sake_num::{Absent, OrAbsent};
use super::smooth::bytes_trace;
use super::system::SystemFace;
use super::{control, default_font, linked, memfont_error, memfont_of, metrics, raster_ends, sansserif, sans_serif_of, sysfont_of, system, system_advance, system_codes, system_error, truetype, wire};

/// 字の並びの大きさの関数。
pub static APIS: [Api; 2] = [
    api!(Gdi32, "GetTextExtentPoint32A", portable get_text_extent_point32_a),
    api!(Gdi32, "GetTextExtentPointA", get_text_extent_point_a),
];

/// CP932 の対応の無いバイトが置き換わる文字 (U+30FB)。
const REPLACEMENT: u16 = 0x30FB;

/// プロセスが字の並びを測ったか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub(crate) struct Measured(bool);

impl Measured {
    /// 空でない字の並びを測ったことにし、その測り方が最後のエラーを 0 にするかを返す。
    ///
    /// # 契約
    /// - 後: `cached` (覚えた幅で答えられる並び) でないか、プロセスで初めてなら真。測った後になる @kani(gdi_extent_first) @test(sake::wizard extfirst_matches_japanese_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 真偽はどの値でも (組み合わせるだけ)
    #[flux_rs::spec(fn(&mut Self, bool) -> bool)]
    pub(crate) const fn clears_error(&mut self, cached: bool) -> bool {
        let first = !self.0;
        self.0 = true;
        !cached || first
    }
}

/// 字の幅を測る書体: 機械のフォントの面かビットマップの書体。
#[derive(Clone, Copy)]
enum Ruler<'a> {
    /// 機械のフォントの面と論理フォント。
    System(SystemFace, &'a Font),
    /// ビットマップの書体。
    Raster,
}

/// CP932 の文字の単位 `unit` (ASCII でない) の Unicode の符号位置。
///
/// # 契約
/// - 拒む: 測っていない単位 (第一バイト 0x85-0x87 と 0xEB 以上、第二バイトの範囲の外 (0x7F は測った)、0x80・0xA0・0xFD 以上の一バイト) は `None`
/// - 後: 対応の文字。対応の無い組と、第一バイトだけの終わりは U+30FB @test(sake::wizard wiztext_matches_japanese_windows)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Unit) -> Option<u32>)]
fn japanese_code(unit: Unit) -> Option<u32> {
    let first = unit.first();
    let decoded = match unit.trail() {
        Some(trail) if is_measured_pair(first, trail) => cp932::decode(&[first, trail], Invalid::Fail),
        None if is_measured_lead(first) => return Some(u32::from(REPLACEMENT)),
        None if matches!(first, 0xA1..=0xDF) => cp932::decode(&[first], Invalid::Fail),
        Some(_) | None => return None,
    };
    let found = decoded.ok().and_then(|units| units.first().copied());
    Some(u32::from(found.unwrap_or(REPLACEMENT)))
}

/// 幅を測った第一バイトか。
///
/// # 契約
/// - 後: 0x81-0x84・0x88-0x9F・0xE0-0xEA なら真 @kani(gdi_extent_measured_pair)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8) -> bool)]
const fn is_measured_lead(first: u8) -> bool {
    matches!(first, 0x81..=0x84 | 0x88..=0x9F | 0xE0..=0xEA)
}

/// 幅を測った二バイトの組か。
///
/// # 契約
/// - 後: [`is_measured_lead`] と 0x40 から 0xFC の組なら真 @kani(gdi_extent_measured_pair)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u8, u8) -> bool)]
const fn is_measured_pair(first: u8, trail: u8) -> bool {
    is_measured_lead(first) && (is_trail(trail) || trail == 0x7F)
}

impl Ruler<'_> {
    /// DC に選んだフォントの測り方。
    ///
    /// # 契約
    /// - 拒む: 測っていない形のビットマップの書体と、文字の間隔のある DC は UnmeasuredSystemFont の `End`
    /// - 後: 機械のフォントかビットマップの書体の測り方。他のフォントは `None` @test(sake::wizard wiztext_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Gdi, &str, u32) -> Result<Option<Ruler>, End>)]
    fn of<'a>(gdi: &'a Gdi, api: &'static str, dc: u32) -> Result<Option<Ruler<'a>>, End> {
        let ruler = if let Some((face, logical)) = sysfont_of(gdi, TextDc::new(gdi, api, dc)?) {
            Ruler::System(face, logical)
        } else if let Some(logical) = sans_serif_of(gdi, dc) {
            if !sansserif::is_measured(logical) {
                return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
            }
            Ruler::Raster
        } else {
            return Ok(None);
        };
        if dc_ref_of(gdi, api, dc)?.attributes.extra != 0 {
            return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
        }
        Ok(Some(ruler))
    }

    /// 文字の列の高さと平均の幅 (tmHeight と tmAveCharWidth)。
    ///
    /// # 契約
    /// - 拒む: 機械のフォントの [`system::metrics`] の拒むもの
    /// - 後: 高さと平均の幅 @test(sake::wizard drawcalc_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 名前と借りた状態だけを受ける (整数の引数が無い)
    #[flux_rs::spec(fn(&Self, &Gdi, &str) -> Result<(i32, i32), End>)]
    fn cell(&self, gdi: &Gdi, api: &'static str) -> Result<(i32, i32), End> {
        match *self {
            Ruler::System(face, logical) => {
                let found = system::metrics(&gdi.system, face, logical).map_err(|error| system_error(api, error))?;
                Ok((found.height, found.average))
            }
            Ruler::Raster => Ok((sansserif::HEIGHT, sansserif::AVERAGE)),
        }
    }

    /// 制御文字の幅の表での大きさと合成の太字。
    ///
    /// # 契約
    /// - 拒む: 機械のフォントの [`system::japanese::japanese_scale`] の拒むもの
    /// - 後: 機械のフォントは em の画素の数と合成の太字、ビットマップの書体は 0 と偽 @test(sake::wizard wiztext_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 名前と借りた状態だけを受ける (整数の引数が無い)
    #[flux_rs::spec(fn(&Self, &Gdi, &str) -> Result<(u32, bool), End>)]
    fn scale(&self, gdi: &Gdi, api: &'static str) -> Result<(u32, bool), End> {
        match *self {
            Ruler::System(face, logical) => system::japanese::japanese_scale(&gdi.system, face, logical).map_err(|error| system_error(api, error)),
            Ruler::Raster => Ok((0, false)),
        }
    }

    /// 文字の列の高さ (tmHeight)。
    ///
    /// # 契約
    /// - 拒む: 機械のフォントの [`system::height`] の拒むもの
    /// - 後: 高さ @test(sake::wizard wiztext_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 名前と借りた状態だけを受ける (整数の引数が無い)
    #[flux_rs::spec(fn(&Self, &Gdi, &str) -> Result<i32, End>)]
    fn height(&self, gdi: &Gdi, api: &'static str) -> Result<i32, End> {
        match *self {
            Ruler::System(face, logical) => system::height(&gdi.system, face, logical).map_err(|error| system_error(api, error)),
            Ruler::Raster => Ok(sansserif::HEIGHT),
        }
    }

    /// ANSI の字の並び `bytes` の幅。
    ///
    /// # 契約
    /// - 拒む: 制御文字は ControlCharacter、測っていない文字は NonAsciiCharacter、機械のフォントの拒むもの、溢れは TooWide
    /// - 後: 文字の幅の和 (機械のフォントは CP932 の文字か [`system_codes`] の文字、ビットマップの書体はバイト) @test(sake::wizard wiztext_matches_japanese_windows) @test(sake::guests sysfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 並びはどの長さでも (溢れは断る)
    #[flux_rs::spec(fn(&Self, &Gdi, &str, &[u8]) -> Result<i32, End>)]
    fn width(&self, gdi: &Gdi, api: &'static str, bytes: &[u8]) -> Result<i32, End> {
        let too_wide = || unsupported(api, Gdi32Case::TooWide);
        let mut width = 0i32;
        match *self {
            Ruler::System(face, logical) if face.code_page == CodePage::Japanese => {
                let mut rest = units(bytes);
                while let Some(unit) = rest.read() {
                    let advance = if unit.first().is_ascii() {
                        system_advance(gdi, api, face, logical, u32::from(unit.first()))?
                    } else {
                        let code = japanese_code(unit).ok_or_else(|| unsupported(api, Gdi32Case::NonAsciiCharacter))?;
                        system::advance(&gdi.system, face, logical, code).map_err(|error| system_error(api, error))?
                    };
                    width = width.checked_add(advance).ok_or_else(too_wide)?;
                }
            }
            Ruler::System(face, logical) => return western_width(gdi, api, face, logical, bytes),
            Ruler::Raster => {
                for &byte in bytes {
                    width = width.checked_add(raster_width(api, byte)?).ok_or_else(too_wide)?;
                }
            }
        }
        Ok(width)
    }
}

/// 1252 で動くプロセスの、機械のフォント `logical` での `bytes` の幅。
///
/// # 契約
/// - 拒む: [`system_codes`] と [`system::advance`] の拒むもの、溢れは TooWide
/// - 後: 文字の送り幅の和 @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (溢れは断る)
#[flux_rs::spec(fn(&Gdi, &str, SystemFace, &Font, &[u8]) -> Result<i32, End>)]
fn western_width(gdi: &Gdi, api: &'static str, face: SystemFace, logical: &Font, bytes: &[u8]) -> Result<i32, End> {
    let mut width = 0i32;
    for code in system_codes(api, face, logical, bytes)? {
        let advance = system::advance(&gdi.system, face, logical, code).map_err(|error| system_error(api, error))?;
        width = width.checked_add(advance).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    }
    Ok(width)
}

/// ビットマップの書体のバイト `byte` の幅。
///
/// # 契約
/// - 拒む: 制御文字は ControlCharacter (0x7F は測った)、他の測っていないバイトは NonAsciiCharacter
/// - 後: [`sansserif::advance`] の幅 @test(sake::wizard wiztext_matches_japanese_windows)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&str, u8) -> Result<i32, End>)]
fn raster_width(api: &'static str, byte: u8) -> Result<i32, End> {
    let case = if byte.is_ascii_control() { Gdi32Case::ControlCharacter } else { Gdi32Case::NonAsciiCharacter };
    sansserif::advance(byte).ok_or_else(|| unsupported(api, case))
}

/// DrawTextW が使う、DC に選んだフォントの文字の列の高さと平均の幅。
///
/// # 契約
/// - 拒む: DC でないハンドルは NotDc、機械のフォントでもビットマップの書体でもなければ NonDefaultFont、[`Ruler::of`] と [`Ruler::cell`] の拒むもの
/// - 後: tmHeight と tmAveCharWidth @test(sake::wizard drawcalc_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32) -> Result<(i32, i32), End>)]
pub fn cell(gdi: &Gdi, api: &'static str, dc: u32) -> Result<(i32, i32), End> {
    dc_ref_of(gdi, api, dc)?;
    if let Some(ruler) = Ruler::of(gdi, api, dc)? {
        return ruler.cell(gdi, api);
    }
    let [height, _, _, _, _, average, ..] = dotted(gdi, api, dc)?.longs;
    let narrow = |value: i64| i32::try_from(value).map_err(|_| unsupported(api, Gdi32Case::TooWide));
    Ok((narrow(height)?, narrow(average)?))
}

/// DC に選んだ点の文字のフォント (文字の間隔が 0 のもの)。
///
/// # 契約
/// - 拒む: 点の文字のフォントでなければ NonDefaultFont、文字の間隔が 0 でなければ UnmeasuredSystemFont
/// - 後: [`raster_of`] のフォント @test(sake::guests ctlwrap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn dotted<'a>(gdi: &'a Gdi, api: &'static str, dc: u32) -> Result<&'a raster::Raster, End> {
    let font = raster_of(gdi, TextDc::new(gdi, api, dc)?).ok_or_else(|| unsupported(api, Gdi32Case::NonDefaultFont))?;
    if dc_ref_of(gdi, api, dc)?.attributes.extra != 0 {
        return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
    }
    Ok(font)
}

/// 幅を測った日本語の文字 `unit` か (CP932 の半角カナか [`is_measured_pair`] の二バイトになる)。
///
/// # 契約
/// - 後: 測った文字なら真 @test(sake::wizard linkdraw_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> bool)]
pub(super) fn is_measured_letter(unit: u16) -> bool {
    match cp932::encode(unit, false) {
        Encoded::One(byte) => matches!(byte, 0xA1..=0xDF),
        Encoded::Two(first, trail) => is_measured_pair(first, trail),
        Encoded::Default => false,
    }
}

/// DrawTextW が使う、UTF-16 の文字 `unit` の幅。
///
/// # 契約
/// - 拒む: [`cell`] の拒むもの、日本語版 Windows で測っていない制御文字は ControlCharacter、測っていない文字は NonAsciiCharacter
/// - 後: 印字できる ASCII は ANSI の同じ文字の幅、制御文字は [`control::advance`]、日本語の文字は機械のフォントなら [`system::advance`]、ビットマップの書体なら結んだ書体の [`linked::advance`] @test(sake::wizard wiztext_matches_japanese_windows) @test(sake::wizard linkdraw_matches_japanese_windows) @test(sake::wizard wizlines_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (範囲の外は断る)
#[flux_rs::spec(fn(&Gdi, &str, u32, CodePage, u16) -> Result<i32, End>)]
pub fn letter(gdi: &Gdi, api: &'static str, dc: u32, code_page: CodePage, unit: u16) -> Result<i32, End> {
    let Some(ruler) = Ruler::of(gdi, api, dc)? else {
        let font = dotted(gdi, api, dc)?;
        let bytes = codepage::ansi(&[unit], code_page).ok_or_else(|| unsupported(api, Gdi32Case::NonAsciiCharacter))?;
        let end = raster_ends(font, api, &bytes, 0)?.last().copied().absent(Absent::PastEnd, 0);
        return i32::try_from(end).map_err(|_| unsupported(api, Gdi32Case::TooWide));
    };
    let japanese = code_page == CodePage::Japanese;
    if let Ok(byte) = u8::try_from(unit)
        && byte.is_ascii()
    {
        if !byte.is_ascii_control() {
            return ruler.width(gdi, api, &[byte]);
        }
        let (ppem, bold) = ruler.scale(gdi, api)?;
        return control::advance(ppem, bold, unit).filter(|_| japanese).ok_or_else(|| unsupported(api, Gdi32Case::ControlCharacter));
    }
    // 機械のフォントでは、NEC の特殊文字の ① と Ⅳ の幅も測った (guest/wizlines.ja-golden)。
    let measured = is_measured_letter(unit) || matches!(ruler, Ruler::System(..)) && matches!(unit, 0x2460 | 0x2163);
    if !japanese || !measured {
        return Err(unsupported(api, Gdi32Case::NonAsciiCharacter));
    }
    match ruler {
        Ruler::System(face, logical) => system::advance(&gdi.system, face, logical, u32::from(unit)),
        Ruler::Raster => linked::advance(&gdi.system, unit),
    }
    .map_err(|error| system_error(api, error))
}

/// 既定のフォント (SYSTEM_FONT) の文字の列の高さと、文字 `letters` ごとの幅。
///
/// # 契約
/// - 拒む: コードページに無い文字と、制御文字は `None`
/// - 後: 高さと、文字と同じ数の幅 (GetTextExtentPoint32A の幅) @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(CodePage, &[u16]) -> Option<(i32, Vec<i32>)>)]
#[must_use]
pub fn stock(code_page: CodePage, letters: &[u16]) -> Option<(i32, Vec<i32>)> {
    let mut widths = Vec::with_capacity(letters.len());
    for letter in letters {
        let bytes = codepage::ansi(core::slice::from_ref(letter), code_page)?;
        widths.push(metrics::measure_system(&bytes, false)?.width.cast_signed());
    }
    Some((super::default_height(code_page), widths))
}

/// DC `dc` の選んだフォントでの文字列 `bytes` の幅と、文字の高さ (TEXTMETRICA の tmHeight)。
///
/// # 契約
/// - 拒む: DC でないハンドル、既定でもメモリのフォントでも機械のフォントでもビットマップの書体でもないフォント、制御文字 (0x00-0x1F・0x7F)、
///   [`Ruler::of`]・[`Ruler::width`] の拒むものなら `End`
/// - 後: 幅は、機械のフォントとビットマップの書体は [`Ruler::width`] (Windows 実機 guest/sysfont.golden の letters)、既定のフォントは ASCII の幅の表の和
///   (cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表。文字の間隔が 0 でなければ文字ごとに間隔を足す)。空の文字列は 0。高さは文字列に依らない @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests drawtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32, &[u8]) -> Result<(i32, i32), End>)]
pub fn size(gdi: &Gdi, api: &'static str, dc: u32, bytes: &[u8]) -> Result<(i32, i32), End> {
    let narrow = |value: i64| i32::try_from(value).map_err(|_| unsupported(api, Gdi32Case::TooWide));
    if let Some((ttf, logical)) = memfont_of(gdi, TextDc::new(gdi, api, dc)?) {
        let extra = i64::from(dc_ref_of(gdi, api, dc)?.attributes.extra);
        let width = if bytes.is_empty() { 0 } else {
            metrics::measure_memfont(ttf, logical, bytes, extra, false).map_err(|error| memfont_error(api, error))?.width
        };
        let measured = truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
        return Ok((narrow(width)?, narrow(measured.first().copied().unwrap_or(0))?));
    }
    if let Some(ruler) = Ruler::of(gdi, api, dc)? {
        let width = if bytes.is_empty() { 0 } else { ruler.width(gdi, api, bytes)? };
        return Ok((width, ruler.height(gdi, api)?));
    }
    let extra = dc_ref_of(gdi, api, dc)?.attributes.extra;
    if let Some(font) = raster_of(gdi, TextDc::new(gdi, api, dc)?) {
        let ends = raster_ends(font, api, bytes, extra)?;
        let [height, ..] = font.longs;
        return Ok((ends.last().copied().map_or(Ok(0), narrow)?, narrow(height)?));
    }
    default_font(gdi, api, TextDc::new(gdi, api, dc)?)?;
    let (width, chars) = if bytes.is_empty() { (0, 0) } else {
        let measured = metrics::measure_system(bytes, false).ok_or(unsupported(api, Gdi32Case::ControlCharacter))?;
        (measured.width, measured.chars)
    };
    let spaced = width.wrapping_add(u32::from_le_bytes(extra.to_le_bytes()).wrapping_mul(chars));
    Ok((spaced.cast_signed(), metrics::HEIGHT.cast_signed()))
}

/// 字の並びの大きさの共通の処理 (GetTextExtentPoint32A と GetTextExtentPointA)。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、負の長さ、読めない文字列、[`size`] の拒むもの、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は [`size`] の幅と高さ (空の文字列なら高さも 0) を SIZE に書いて TRUE。長さは `len` の文字まで。
///   空でない並びを測ると、機械のフォントに使った跡 ([`bytes_trace`]) が残り、最後のエラーは [`Measured::clears_error`] のとき 0、他は変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, Va, DataLength, Va)) -> Result<Reply, End>)]
fn text_extent(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, text, len, out): (Hdc, Va, DataLength, Va)) -> Result<Reply, End> {
    let (dc, len) = (dc.0, len.0);
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::NegativeLength));
    }
    let (gdi, core, env) = ctx.parts();
    let len = usize::try_from(len).map_err(|_| unsupported(api, Gdi32Case::TooWide))?;
    let bytes = if len == 0 { Vec::new() } else { abi::read_vec(core.process, env, text, len).or_unsupported(api, Gdi32Case::UnreadableString)? };
    if !bytes.is_empty() {
        gdi.text_used(dc, bytes_trace(&bytes));
    }
    let (width, line) = size(gdi, api, dc, &bytes)?;
    let height = if len == 0 { 0 } else { line };
    abi::write_bytes(core.process, env, out, &wire::size_bytes(width, height)).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    if len == 0 {
        return Ok(Reply::Return(1));
    }
    let cached = memfont_of(gdi, TextDc::new(gdi, api, dc)?).is_none() && bytes.is_ascii() && matches!(Ruler::of(gdi, api, dc)?, Some(Ruler::Raster));
    if gdi.measured(cached) { ctx.fail(WinError::SUCCESS, 1) } else { Ok(Reply::Return(1)) }
}

/// `GetTextExtentPoint32A(DC, 文字列, 長さ, SIZE)`。
///
/// # 契約
/// - 拒む: [`text_extent`] の拒むもの
/// - 後: [`text_extent`] の答え @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`text_extent`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_text_extent_point32_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, DataLength, Va)) -> Result<Reply, End> {
    text_extent(ctx, "GetTextExtentPoint32A", args)
}

/// `GetTextExtentPointA(DC, 文字列, 長さ, SIZE)`。
///
/// # 契約
/// - 拒む: [`text_extent`] の拒むもの
/// - 後: [`text_extent`] の答え @test(sake::wizard wiztext_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`text_extent`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_text_extent_point_a(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, DataLength, Va)) -> Result<Reply, End> {
    text_extent(ctx, "GetTextExtentPointA", args)
}

#[cfg(kani)]
mod proofs;
