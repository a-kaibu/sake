//! 文字の幅と、字の前後の隙間を分けた幅 (ABC) の関数: 文字の範囲の A と W、グリフの番号の I。
//!
//! 規則は CI の Windows で、メモリのフォントと MS ゴシックの三つの面を測った (guest/textwide.golden、docs/measured/gdi32.md)。

use crate::text::TextDc;
use sake::win::args::{DataLength, Hdc, Number};
use super::font::Font;
use super::raster::{Raster, raster_of};
use super::strike::StrikeError;
use super::system::{self, Sized, SystemError, SHIFTJIS_CHARSET};
use super::ttf::{self, Ttf};
use super::metrics::MemfontError;
use super::smooth::{Smooth, Unsmooth};
use super::{cleartype, default_font, memfont_error, memfont_of, metrics, own_face_of, system_error, truetype, written_true};
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::text::bytecode::Ppem;
use crate::{Gdi, Hgdi, Object};
use sake::win::kernel32::codepage::cp932::is_lead;
use sake_kernel32::codepage::drawn_japanese;
use sake::win::kernel32::codepage::wide;

/// 文字の幅の関数。
pub static APIS: [Api; 12] = [
    api!(Gdi32, "GetCharWidthA", get_char_width_a),
    api!(Gdi32, "GetCharWidthW", get_char_width_w),
    api!(Gdi32, "GetCharWidth32A", get_char_width32_a),
    api!(Gdi32, "GetCharWidth32W", get_char_width32_w),
    api!(Gdi32, "GetCharWidthFloatA", get_char_width_float_a),
    api!(Gdi32, "GetCharWidthFloatW", get_char_width_float_w),
    api!(Gdi32, "GetCharWidthI", get_char_width_i),
    api!(Gdi32, "GetCharABCWidthsA", get_char_abc_widths_a),
    api!(Gdi32, "GetCharABCWidthsW", get_char_abc_widths_w),
    api!(Gdi32, "GetCharABCWidthsFloatA", get_char_abc_widths_float_a),
    api!(Gdi32, "GetCharABCWidthsFloatW", get_char_abc_widths_float_w),
    api!(Gdi32, "GetCharABCWidthsI", get_char_abc_widths_i),
];

/// 関数の書く値の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// 送り幅 (INT)。
    Whole,
    /// 送り幅の 16 分の 1 (FLOAT)。
    Sixteenth,
    /// 前の隙間・字の幅・後ろの隙間 (INT)。
    Sides,
    /// 前の隙間・字の幅・後ろの隙間 (FLOAT)。
    FloatSides,
}

/// 文字の範囲の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// 文字集合のバイト (0xFF を超える値は 2 バイトの字)。
    Bytes,
    /// UTF-16 の単位。
    Units,
}

/// 幅を引くフォント。
pub(super) enum Fonted<'a> {
    /// メモリのフォント。
    Memory(&'a Ttf, &'a Font),
    /// 機械のフォントと、文字集合が SHIFTJIS_CHARSET か、既定の ANSI コードページ。
    Machine(Sized<'a>, bool),
    /// 点の文字の標準のフォント。
    Raster(&'a Raster),
    /// DC を作ったときの SYSTEM_FONT (ファイルを添えていないので、測った表で答える)。
    Stock,
}

/// `dc` が DC でないと Windows の答えるハンドルか (NULL と、他の種類の生きたオブジェクト)。
///
/// # 契約
/// - 後: NULL か DC でない生きたオブジェクトなら真 @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn is_no_dc(gdi: &Gdi, dc: u32) -> bool {
    dc == 0 || gdi.get(Hgdi(dc)).is_some_and(|object| !matches!(object, Object::Dc(_)))
}

/// `dc` に選んだフォント。
///
/// # 契約
/// - 拒む: DC でないハンドル、MS Shell Dlg 2、名前の結べないフォント、[`system::sized`] の拒む形のフォントなら `End`
/// - 後: フォントと大きさ @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn fonted<'a>(ctx: &'a Ctx<'_, '_, Gdi>, api: &'static str, dc: u32) -> Result<Fonted<'a>, End> {
    if let Some((ttf, logical)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?) {
        return Ok(Fonted::Memory(ttf, logical));
    }
    let Some((face, logical)) = own_face_of(ctx.dll(), api, TextDc::new(ctx.dll(), api, dc)?)? else {
        if let Some(raster) = raster_of(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?) {
            return Ok(Fonted::Raster(raster));
        }
        default_font(ctx.dll(), api, TextDc::new(ctx.dll(), api, dc)?)?;
        return Ok(Fonted::Stock);
    };
    machine(ctx.dll(), api, face, logical)
}

/// 論理フォント `logical` の結んだ機械のフォントの面。
///
/// # 契約
/// - 拒む: [`system::sized`] の拒む形のフォントなら `End`
/// - 後: 面の大きさと、文字集合が SHIFTJIS_CHARSET か @test(sake::guests textwide::the_default_host_matches_windows)
pub(super) fn machine<'a>(gdi: &'a Gdi, api: &'static str, face: system::SystemFace, logical: &Font) -> Result<Fonted<'a>, End> {
    let found = system::sized(&gdi.system, face, logical).map_err(|error| system_error(api, error))?;
    let shiftjis = system::charset(logical.charset(), face.code_page) == Some(SHIFTJIS_CHARSET);
    Ok(Fonted::Machine(found, shiftjis))
}

/// A の関数の範囲が受け取れるか: 上のバイトの同じ範囲だけ。2 バイトの文字集合でなければ 0xFF まで。
///
/// # 契約
/// - 後: 逆でなく、上のバイトが同じで、`double` でなければそれが 0 @kani(gdi_width_ranges) @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn byte_range(first: u32, last: u32, double: bool) -> bool {
    first <= last && first >> 8 == last >> 8 && (last <= 0xFF || double && last <= 0xFFFF)
}

/// W の関数の範囲が受け取れるか。ABC の関数は 0xFFFF を超える番号も受け取り、下の 16 ビットの文字と読む。
///
/// # 契約
/// - 後: 逆でなく、送り幅の関数なら 0xFFFF まで @kani(gdi_width_ranges) @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn unit_range(first: u32, last: u32, shape: Shape) -> bool {
    first <= last && (last <= 0xFFFF || matches!(shape, Shape::Sides | Shape::FloatSides))
}

/// DC でないハンドルに答える最後のエラー。
///
/// Windows は、送り幅の関数では範囲が 1 バイトの字だけなら別の道を通り、エラーが違う。
///
/// # 契約
/// - 後: 受け取れない範囲と、A の送り幅と、0x7F までの W の送り幅は ERROR_INVALID_PARAMETER、他は ERROR_INVALID_HANDLE @kani(gdi_width_ranges) @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn no_dc_error((first, last): (u32, u32), reading: Reading, shape: Shape) -> WinError {
    let (taken, narrow) = match reading {
        Reading::Bytes => (byte_range(first, last, false), true),
        Reading::Units => (unit_range(first, last, shape), last < 0x80),
    };
    let sides = matches!(shape, Shape::Sides | Shape::FloatSides);
    if !taken || narrow && !sides { WinError::INVALID_PARAMETER } else { WinError::INVALID_HANDLE }
}

/// GDI が 932 の字の無いバイトの代わりに使う字 (U+30FB)。
const KATAKANA_MIDDLE_DOT: u32 = 0x30FB;

/// 文字集合のバイトの番号 `code` の UTF-16 の字。
///
/// # 契約
/// - 拒む: 先のバイトだけの字と 0x80 (2 バイトの文字集合) は字にならないので `Ok(None)`、測っていない文字集合の 0x7F より上は `End`
/// - 後: 上のバイトが 932 の先のバイトなら 2 バイトの字、他は下のバイトだけの字。字の無い組とバイト (0xA0・0xFD-0xFF) は U+30FB @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn byte_char(api: &'static str, code: u32, double: bool, code_page: CodePage) -> Result<Option<u32>, End> {
    let [low, high, _, _] = code.to_le_bytes();
    let refused = unsupported(api, Gdi32Case::NonAsciiCharacter);
    let units = if low.is_ascii() && high == 0 {
        return Ok(Some(u32::from(low)));
    } else if double {
        if is_lead(high) {
            drawn_japanese(&[high, low]).ok_or(refused)?
        } else if is_lead(low) || low == 0x80 {
            return Ok(None);
        } else if matches!(low, 0xA0 | 0xFD..=0xFF) {
            return Ok(Some(KATAKANA_MIDDLE_DOT));
        } else {
            drawn_japanese(&[low]).ok_or(refused)?
        }
    } else if code_page == CodePage::Western {
        wide(&[low], code_page).ok_or(refused)?
    } else {
        return Err(refused);
    };
    Ok(units.first().copied().map(u32::from))
}

impl Fonted<'_> {
    /// 行の高さ。
    ///
    /// # 契約
    /// - 拒む: 大きさの決まらないフォント、溢れる高さ、1252 の SYSTEM_FONT の他の点の文字のフォント、ファイルを添えていない SYSTEM_FONT なら `End`
    /// - 後: 文字の上と下の高さの和 @test(sake::guests textspan::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 高さはどの値でも (溢れれば断る)
    pub(super) fn height(&self, api: &'static str) -> Result<i32, End> {
        match self {
            Fonted::Memory(ttf, logical) => {
                let [height, ..] = truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
                i32::try_from(height).map_err(|_| unsupported(api, Gdi32Case::TooWide))
            }
            Fonted::Machine(found, _) => found.height().map_err(|error| system_error(api, error)),
            Fonted::Raster(raster) if raster.is_western_system() => {
                let [height, ..] = raster.longs;
                i32::try_from(height).map_err(|_| unsupported(api, Gdi32Case::TooWide))
            }
            Fonted::Raster(_) | Fonted::Stock => Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont)),
        }
    }

    /// 2 バイトの文字集合のフォントか。
    ///
    /// # 契約
    /// - 後: 文字集合が SHIFTJIS_CHARSET なら真。SYSTEM_FONT は測った表に 2 バイトの字があるので真 @test(sake::guests gditext::the_default_host_matches_windows)
    const fn doubles(&self) -> bool {
        match self {
            Fonted::Memory(_, logical) => logical.is_shiftjis(),
            Fonted::Machine(_, shiftjis) => *shiftjis,
            Fonted::Raster(raster) => raster.doubles(),
            Fonted::Stock => true,
        }
    }

    /// 範囲の番号 `code` の字の値。
    ///
    /// # 契約
    /// - 拒む: [`byte_char`] の拒む番号、機械の面に無い字 (Windows は機械につないだ別のフォントの字を使う)、SYSTEM_FONT の測っていない字なら `End`
    /// - 後: メモリのフォントに無い字は 0 番のグリフの値 @test(sake::guests textwide::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    fn char_values(&self, api: &'static str, code: u32, reading: Reading, (shape, smooth): (Shape, Smooth), code_page: CodePage) -> Result<[i32; 3], End> {
        if matches!(self, Fonted::Stock) {
            let known = matches!(reading, Reading::Bytes) || (0x20..=0x7E).contains(&code);
            let width = metrics::charcode_width(code).filter(|_| known).ok_or(unsupported(api, Gdi32Case::UnmeasuredCharacter))?;
            return Ok([0, width.cast_signed(), 0]);
        }
        if let Fonted::Raster(raster) = self {
            return raster_values(api, raster, code, reading);
        }
        let code = match reading {
            Reading::Bytes => byte_char(api, code, self.doubles(), code_page)?,
            Reading::Units => Some(code & 0xFFFF),
        };
        match self {
            Fonted::Memory(ttf, logical) => memory_values(api, ttf, logical, code.map_or(0, |code| ttf::glyph_of(ttf, code)), (shape, smooth)),
            Fonted::Machine(found, _) => {
                let code = code.ok_or(unsupported(api, Gdi32Case::UnmeasuredCharacter))?;
                let (glyph, step) = found.placed(code).map_err(|error| system_error(api, error))?;
                machine_values(found, glyph, step, (shape, smooth)).map_err(|error| system_error(api, error))
            }
            Fonted::Raster(_) | Fonted::Stock => Err(unsupported(api, Gdi32Case::UnmeasuredCharacter)),
        }
    }

    /// 面が自分で持つ字 `code` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 面に無い字 (Windows は機械につないだ別のフォントの字を使う)、SYSTEM_FONT、[`char_values`](Self::char_values) の拒むものなら `End`
    /// - 後: [`char_values`](Self::char_values) の送り幅 @test(sake::guests textspan::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn own_width(&self, api: &'static str, code: u32) -> Result<i32, End> {
        let [_, width, _] = match self {
            Fonted::Memory(ttf, logical) => match ttf::glyph_of(ttf, code) {
                0 => return Err(unsupported(api, Gdi32Case::LinkedFontGlyph)),
                glyph => memory_values(api, ttf, logical, glyph, (Shape::Whole, Smooth::Bilevel))?,
            },
            Fonted::Machine(found, _) => {
                let (glyph, step) = found.placed(code).map_err(|error| system_error(api, error))?;
                machine_values(found, glyph, step, (Shape::Whole, Smooth::Bilevel)).map_err(|error| system_error(api, error))?
            }
            Fonted::Raster(_) | Fonted::Stock => return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont)),
        };
        Ok(width)
    }

    /// グリフ `glyph` の値。
    ///
    /// # 契約
    /// - 拒む: SYSTEM_FONT (番号の順を測っていない)、[`Sized::stepped`] と [`sides`] の拒むグリフなら `End`
    /// - 後: 無い番号は 0 番のグリフの値 @test(sake::guests textwide::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn glyph_values(&self, api: &'static str, glyph: u16, (shape, smooth): (Shape, Smooth)) -> Result<[i32; 3], End> {
        match self {
            Fonted::Memory(ttf, logical) => {
                let glyph = if glyph < ttf.num_glyphs { glyph } else { 0 };
                memory_values(api, ttf, logical, glyph, (shape, smooth))
            }
            Fonted::Machine(found, _) => {
                let glyph = if glyph < found.face.glyph_count { glyph } else { 0 };
                let step = found.stepped(glyph, None).map_err(|error| system_error(api, error))?;
                machine_values(found, glyph, step, (shape, smooth)).map_err(|error| system_error(api, error))
            }
            Fonted::Raster(_) | Fonted::Stock => Err(unsupported(api, Gdi32Case::NonDefaultFont)),
        }
    }
}

/// DC `dc` のフォントで `shape` の値を測るときの、字の作り方。
///
/// # 契約
/// - 拒む: [`Gdi::smooth_of`] の決まらないものなら `End`。ただし送り幅は字の作り方で変わらないので、[`Unsmooth::Unsettled`] でも断らない
/// - 後: 今の字の作り方 @test(sake::gdi gdi::machine_font_traces_match_windows_until_kana_is_drawn) @test(sake::guests textkeep::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn smooth_for(gdi: &Gdi, api: &'static str, dc: u32, shape: Shape) -> Result<Smooth, End> {
    match (gdi.smooth_of(dc), shape) {
        (Ok(smooth), _) => Ok(smooth),
        (Err(Unsmooth::Unsettled), Shape::Whole | Shape::Sixteenth) => Ok(Smooth::Bilevel),
        (Err(Unsmooth::Unsettled), Shape::Sides | Shape::FloatSides) => Err(unsupported(api, Gdi32Case::UnsettledSmoothing)),
        (Err(Unsmooth::Unmeasured), _) => Err(unsupported(api, Gdi32Case::UnmeasuredWideFont)),
    }
}

/// 点の文字のフォントの番号 `code` の字の値。
///
/// # 契約
/// - 拒む: UTF-16 の単位は [`Raster::unit_width`] の拒むものなら `UnmeasuredCharacter`
/// - 後: 字の前後の隙間の無い [0, 送り幅, 0]。0xFF を超える番号は 2 バイトの字 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows) @test(sake::guests westfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn raster_values(api: &'static str, raster: &Raster, code: u32, reading: Reading) -> Result<[i32; 3], End> {
    let step = match reading {
        Reading::Bytes => raster.code_step(code),
        Reading::Units => {
            let [low, high, _, _] = code.to_le_bytes();
            raster.unit_width(u16::from_le_bytes([low, high]))
        }
    };
    let step = step.ok_or(unsupported(api, Gdi32Case::UnmeasuredCharacter))?;
    Ok([0, i32::from(step), 0])
}

/// メモリのフォントのグリフ `glyph` の値。
///
/// # 契約
/// - 拒む: 大きさの決まらないフォント、ABC で輪郭の無いグリフなら `End`
/// - 後: 送り幅の関数なら [0, 送り幅, 0]、ABC の関数なら三つの幅 @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn memory_values(api: &'static str, ttf: &Ttf, logical: &Font, glyph: u16, (shape, smooth): (Shape, Smooth)) -> Result<[i32; 3], End> {
    let whole = |pixels: i64| i32::try_from(pixels).map_err(|_| memfont_error(api, MemfontError::Overflow));
    match shape {
        Shape::Whole | Shape::Sixteenth => {
            let width = truetype::glyph_width(ttf, logical, glyph).ok_or(memfont_error(api, MemfontError::Unsized))?;
            Ok([0, whole(width)?, 0])
        }
        Shape::Sides | Shape::FloatSides => {
            let (before, width, after) = truetype::abc(ttf, logical, glyph, smooth).ok_or(memfont_error(api, MemfontError::NoOutline))?;
            Ok([whole(before)?, whole(width)?, whole(after)?])
        }
    }
}

/// 機械のフォントの、送り幅 `step` のグリフ `glyph` の値。
///
/// # 契約
/// - 拒む: ABC で [`sides`] の拒むもの
/// - 後: 送り幅の関数なら [0, 送り幅, 0]、ABC の関数なら [`sides`] @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn machine_values(found: &Sized<'_>, glyph: u16, step: i32, (shape, smooth): (Shape, Smooth)) -> Result<[i32; 3], SystemError> {
    match shape {
        Shape::Whole | Shape::Sixteenth => Ok([0, step, 0]),
        Shape::Sides | Shape::FloatSides => sides(found, glyph, step, smooth),
    }
}

/// 送り幅 `step` のグリフ `glyph` の、前の隙間・字の幅・後ろの隙間。
///
/// 埋め込みのビットマップのある大きさはその像の灯った列 ([`Dots::inked`](super::strike::Dots::inked))、他は `smooth` の灯す列 ([`Smooth::columns`]。ClearType は命令で合わせない輪郭、他は合わせた輪郭から)。点の無いグリフは幅 1 の字として答える。
/// 太字の合成は、縮めた輪郭 ([`cleartype::emboldening`]) を右へ重ねた幅になる。
///
/// # 契約
/// - 拒む: 溢れれば `Unsized`、読めないビットマップは `Strike`、命令を実行できなければ `Undrawable`、縦横の違う大きさの太字と、ClearType で命令の合わせる大きさは `Unmeasured`
/// - 後: 三つの和は `step` @test(sake::guests textwide::the_default_host_matches_windows) @test(sake::guests textink::the_default_host_matches_windows) @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn sides(found: &Sized<'_>, glyph: u16, step: i32, smooth: Smooth) -> Result<[i32; 3], SystemError> {
    let spread = |left: i32, width: i32| {
        let after = step.checked_sub(left).and_then(|rest| rest.checked_sub(width)).ok_or(SystemError::Unsized)?;
        Ok([left, width, after])
    };
    let strikes = found.face.bitmaps.and_then(|index| found.file.strikes.get(index)).zip(found.size.square());
    match strikes.map_or(Err(StrikeError::NoStrike), |(strikes, ppem)| strikes.dots(ppem, glyph)) {
        Ok(dots) => {
            let (left, width) = dots.inked();
            return spread(left, width.saturating_add(i32::from(found.bold)));
        }
        Err(StrikeError::NoStrike | StrikeError::NoGlyph) => {}
        Err(error @ StrikeError::Unreadable) => return Err(SystemError::Strike(error)),
    }
    let (over, size) = if found.bold {
        let ppem = found.size.square().ok_or(SystemError::Unmeasured)?;
        let (over, up) = cleartype::emboldening(ppem);
        let shrunk = ppem.checked_sub(up).ok_or(SystemError::Unsized)?;
        (i32::try_from(over).map_err(|_| SystemError::Unsized)?, Ppem { wide: shrunk, tall: shrunk })
    } else {
        (0, found.size)
    };
    // 埋め込みのビットマップのある大きさは、ビットマップの無いグリフも白黒で描く。
    let smooth = if strikes.is_some_and(|(_, ppem)| found.face.has_strike(ppem)) { Smooth::Bilevel } else { smooth };
    let (least, most) = if smooth == Smooth::Clear {
        if !found.size.square().is_some_and(|ppem| found.face.draws_plain_outlines(ppem)) {
            return Err(SystemError::Unmeasured);
        }
        let contours = found.file.contours(found.face, glyph).ok_or(SystemError::Undrawable)?;
        let columns = || contours.iter().flatten().map(|point| cleartype::placed(point.x, size.wide, found.face.upm));
        (columns().min(), columns().max())
    } else {
        let fitted = found.file.hinted(found.face, glyph, size).ok_or(SystemError::Undrawable)?;
        let columns = || fitted.contours.iter().flatten().map(|point| point.x);
        (columns().min(), columns().max())
    };
    let (Some(least), Some(most)) = (least, most) else { return spread(0, 1) };
    let (left, right) = smooth.columns(least, most).ok_or(SystemError::Unsized)?;
    let near = |at: i64| i32::try_from(at).map_err(|_| SystemError::Unsized);
    spread(near(left)?, near(right.saturating_sub(left).saturating_add(i64::from(over)))?)
}

/// 32 ビットの浮動小数点の値にした画素の数。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None`
/// - 後: 同じ値の IEEE 754 の 4 バイト @kani(gdi_pixels_as_float)
///
/// 篩型で絞らない: 値はどの値でも (範囲の外は断る)
fn float_bytes(pixels: i32) -> Option<[u8; 4]> {
    i16::try_from(pixels).ok().map(|pixels| f32::from(pixels).to_le_bytes())
}

/// 画素の数の 16 分の 1 の 32 ビットの浮動小数点の値。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None`
/// - 後: ちょうど 16 分の 1 の値の IEEE 754 の 4 バイト @kani(gdi_pixels_as_sixteenth) @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (範囲の外は断る)
fn sixteenth_bytes(pixels: i32) -> Option<[u8; 4]> {
    i16::try_from(pixels).ok().map(|pixels| (f32::from(pixels) / 16.0).to_le_bytes())
}

/// 一つの字の `values` を、関数の書く形のバイトにして `bytes` の後ろへ足す。
///
/// # 契約
/// - 拒む: 浮動小数点の関数で 16 ビットに収まらない値なら `End`
/// - 後: 送り幅の関数は 4 バイト、ABC の関数は 12 バイト @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: bytes
/// - 失敗: 変えうる bytes — 途中まで足す
///
/// 篩型で絞らない: 値はどの値でも (写すだけ)
#[flux_rs::spec(fn(&str, [i32; 3], Shape, &mut Vec<u8>) -> Result<(), End>)]
fn append(api: &'static str, values: [i32; 3], shape: Shape, bytes: &mut Vec<u8>) -> Result<(), End> {
    let wide = || unsupported(api, Gdi32Case::TooWide);
    let [_, width, _] = values;
    match shape {
        Shape::Whole => bytes.extend_from_slice(&width.to_le_bytes()),
        Shape::Sixteenth => bytes.extend_from_slice(&sixteenth_bytes(width).ok_or_else(wide)?),
        Shape::Sides => {
            for value in values {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        Shape::FloatSides => {
            for value in values {
                bytes.extend_from_slice(&float_bytes(value).ok_or_else(wide)?);
            }
        }
    }
    Ok(())
}

/// 文字の範囲の値を書く関数の答え。
///
/// # 契約
/// - 拒む: [`fonted`]・[`Fonted::char_values`]・[`append`] の拒むもの、書けない出力先なら `End`
/// - 後: DC でないハンドルは [`no_dc_error`] で FALSE、[`byte_range`] か [`unit_range`] の受け取らない範囲は ERROR_INVALID_PARAMETER で FALSE、他は両端を含む範囲の値を書いて TRUE (最後のエラーは変えない) @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 4], Reading, Shape) -> Result<Reply, End>)]
fn ranged(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, first, last, out]: [u32; 4], reading: Reading, shape: Shape) -> Result<Reply, End> {
    if is_no_dc(ctx.dll(), dc) {
        return ctx.fail(no_dc_error((first, last), reading, shape), 0);
    }
    let code_page = ctx.core().code_page;
    let font = fonted(ctx, api, dc)?;
    let taken = match reading {
        Reading::Bytes => byte_range(first, last, font.doubles()),
        Reading::Units => unit_range(first, last, shape),
    };
    if !taken {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let smooth = smooth_for(ctx.dll(), api, dc, shape)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        let values = font.char_values(api, code, reading, (shape, smooth), code_page)?;
        append(api, values, shape, &mut bytes)?;
    }
    ctx.dll_mut().font_used(dc);
    written_true(ctx, api, out, &bytes)
}

/// `first` から `at` 個先のグリフの番号。
///
/// # 契約
/// - 拒む: 16 ビットに収まらなければ `None`
/// - 後: 和 @kani(gdi_listed_glyphs) @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (収まらなければ断る)
fn numbered(first: u32, at: u32) -> Option<u16> {
    u16::try_from(first.checked_add(at)?).ok()
}

/// 0 個の並びの答え。
///
/// # 契約
/// - 後: 送り幅の関数は TRUE、ABC の関数は FALSE @kani(gdi_listed_glyphs) @test(sake::guests textwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(Shape) -> u32{v: v <= 1})]
const fn none_listed(shape: Shape) -> u32 {
    match shape {
        Shape::Whole => 1,
        Shape::Sixteenth | Shape::Sides | Shape::FloatSides => 0,
    }
}

/// グリフの番号の並びの値を書く関数の答え。`list` が NULL なら `first` から `count` 個の番号、他は `list` の番号の並び。
///
/// # 契約
/// - 拒む: [`fonted`]・[`Fonted::glyph_values`]・[`append`] の拒むもの、読めない並び、書けない出力先なら `End`
/// - 後: 0 個は何も書かずに、送り幅の関数は TRUE、ABC の関数は FALSE (最後のエラーは変えない。DC でないハンドルでも同じ)。DC でないハンドルは ERROR_INVALID_HANDLE で FALSE。他は値を書いて TRUE @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, [u32; 5], Shape) -> Result<Reply, End>)]
fn listed(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, [dc, first, count, list, out]: [u32; 5], shape: Shape) -> Result<Reply, End> {
    if count == 0 {
        return Ok(Reply::Return(none_listed(shape)));
    }
    if is_no_dc(ctx.dll(), dc) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let wide = || unsupported(api, Gdi32Case::TooWide);
    let mut glyphs = Vec::new();
    if list == 0 {
        for at in 0..count {
            glyphs.push(numbered(first, at).ok_or_else(wide)?);
        }
    } else {
        let bytes = usize::try_from(count).ok().and_then(|count| count.checked_mul(2)).ok_or_else(wide)?;
        let read = abi::read_vec(ctx.core().process, ctx.env(), Va::new(list), bytes).or_unsupported(api, Gdi32Case::UnreadableString)?;
        for pair in read.as_chunks::<2>().0 {
            glyphs.push(u16::from_le_bytes(*pair));
        }
    }
    let font = fonted(ctx, api, dc)?;
    let smooth = smooth_for(ctx.dll(), api, dc, shape)?;
    let mut bytes = Vec::new();
    for glyph in glyphs {
        let values = font.glyph_values(api, glyph, (shape, smooth))?;
        append(api, values, shape, &mut bytes)?;
    }
    if matches!(shape, Shape::Sides) {
        ctx.dll_mut().font_used(dc);
    }
    written_true(ctx, api, out, &bytes)
}

/// GetCharWidthA: バイトの字の範囲の送り幅 (INT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_width_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharWidthA", [dc.0, first.0, last.0, out.get()], Reading::Bytes, Shape::Whole)
}

/// GetCharWidthW: UTF-16 の単位の範囲の送り幅 (INT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_width_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharWidthW", [dc.0, first.0, last.0, out.get()], Reading::Units, Shape::Whole)
}

/// GetCharWidth32A: バイトの字の範囲の送り幅 (INT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_width32_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharWidth32A", [dc.0, first.0, last.0, out.get()], Reading::Bytes, Shape::Whole)
}

/// GetCharWidth32W: UTF-16 の単位の範囲の送り幅 (INT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_width32_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharWidth32W", [dc.0, first.0, last.0, out.get()], Reading::Units, Shape::Whole)
}

/// GetCharWidthFloatA: バイトの字の範囲の送り幅の 16 分の 1 (FLOAT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_width_float_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharWidthFloatA", [dc.0, first.0, last.0, out.get()], Reading::Bytes, Shape::Sixteenth)
}

/// GetCharWidthFloatW: UTF-16 の単位の範囲の送り幅の 16 分の 1 (FLOAT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_width_float_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharWidthFloatW", [dc.0, first.0, last.0, out.get()], Reading::Units, Shape::Sixteenth)
}

/// GetCharABCWidthsA: バイトの字の範囲の三つの幅 (INT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_abc_widths_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharABCWidthsA", [dc.0, first.0, last.0, out.get()], Reading::Bytes, Shape::Sides)
}

/// GetCharABCWidthsW: UTF-16 の単位の範囲の三つの幅 (INT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_abc_widths_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharABCWidthsW", [dc.0, first.0, last.0, out.get()], Reading::Units, Shape::Sides)
}

/// GetCharABCWidthsFloatA: バイトの字の範囲の三つの幅 (FLOAT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_abc_widths_float_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharABCWidthsFloatA", [dc.0, first.0, last.0, out.get()], Reading::Bytes, Shape::FloatSides)
}

/// GetCharABCWidthsFloatW: UTF-16 の単位の範囲の三つの幅 (FLOAT)。
///
/// # 契約
/// - 拒む: [`ranged`] の拒むもの
/// - 後: [`ranged`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`ranged`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va)) -> Result<Reply, End>)]
fn get_char_abc_widths_float_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (Hdc, Number, Number, Va)) -> Result<Reply, End> {
    ranged(ctx, "GetCharABCWidthsFloatW", [dc.0, first.0, last.0, out.get()], Reading::Units, Shape::FloatSides)
}

/// GetCharWidthI: グリフの番号の並びの送り幅 (INT)。
///
/// # 契約
/// - 拒む: [`listed`] の拒むもの
/// - 後: [`listed`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`listed`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_char_width_i(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, count, list, out): (Hdc, Number, DataLength, Va, Va)) -> Result<Reply, End> {
    listed(ctx, "GetCharWidthI", [dc.0, first.0, count.0, list.get(), out.get()], Shape::Whole)
}

/// GetCharABCWidthsI: グリフの番号の並びの三つの幅 (INT)。
///
/// # 契約
/// - 拒む: [`listed`] の拒むもの
/// - 後: [`listed`] の答え @test(sake::guests textwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`listed`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_char_abc_widths_i(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, count, list, out): (Hdc, Number, DataLength, Va, Va)) -> Result<Reply, End> {
    listed(ctx, "GetCharABCWidthsI", [dc.0, first.0, count.0, list.get(), out.get()], Shape::Sides)
}

#[cfg(kani)]
mod proofs;
