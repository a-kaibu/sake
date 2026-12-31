//! 選んだフォントの、字とグリフの値。

use sake_font::bytecode::Ppem;
use sake_font::strike::StrikeError;
use sake_font::ttf::{self, Ttf};
use sake_kernel32_core::codepage::{CodePage, drawn_japanese, is_lead, wide};
use sake_num::{Absent, OrAbsent};
use sake_winapi::step::Halt;

use super::{Fonted, outline};
use crate::advances::{Advance, Columns, Inked, Reading, Shape, unit_of};
use crate::cases::Gdi32Case;
use crate::lettering::{refused, system_halt};
use crate::logfont::Font;
use crate::scaling;
use crate::smooth::Smooth;
use crate::stockraster::Raster;
use crate::typeface::metrics::{self, MemfontError};
use crate::typeface::system::{Sized, SystemError};
use crate::typeface::truetype;

/// メモリフォントの計測を止めた理由の止まり方。
///
/// # 契約
/// - 後: ASCII でない字は NonAsciiCharacter、大きさが決まらないなら FontSizeUndetermined、溢れれば TooWide、輪郭の無いグリフは GlyphWithoutOutline、つないだ字の高さは LinkedFontGlyph @test(the_memory_errors_keep_their_reasons)
#[must_use]
pub fn memfont_halt(error: MemfontError) -> Halt {
    refused(match error {
        MemfontError::NonAscii => Gdi32Case::NonAsciiCharacter,
        MemfontError::Unsized => Gdi32Case::FontSizeUndetermined,
        MemfontError::Overflow => Gdi32Case::TooWide,
        MemfontError::NoOutline => Gdi32Case::GlyphWithoutOutline,
        MemfontError::LinkedHeight => Gdi32Case::LinkedFontGlyph,
    })
}

/// GDI が 932 の字の無いバイトの代わりに使う字 (U+30FB)。
const KATAKANA_MIDDLE_DOT: u32 = 0x30FB;

/// 文字集合のバイトの番号 `code` の UTF-16 の字。
///
/// # 契約
/// - 拒む: 先のバイトだけの字と 0x80 (2 バイトの文字集合) は字にならないので `Ok(None)`、測っていない文字集合の 0x7F より上は断る
/// - 後: 上のバイトが 932 の先のバイトなら 2 バイトの字、他は下のバイトだけの字。字の無い組とバイト (0xA0・0xFD-0xFF) は U+30FB @test(sake::guests textwide::the_default_host_matches_windows)
fn byte_char(code: u32, double: bool, code_page: CodePage) -> Result<Option<u32>, Halt> {
    let [low, high, _, _] = code.to_le_bytes();
    let unread = || refused(Gdi32Case::NonAsciiCharacter);
    let units = if low.is_ascii() && high == 0 {
        return Ok(Some(u32::from(low)));
    } else if double {
        if is_lead(high) {
            drawn_japanese(&[high, low]).ok_or_else(unread)?
        } else if is_lead(low) || low == 0x80 {
            return Ok(None);
        } else if matches!(low, 0xA0 | 0xFD..=0xFF) {
            return Ok(Some(KATAKANA_MIDDLE_DOT));
        } else {
            drawn_japanese(&[low]).ok_or_else(unread)?
        }
    } else if code_page == CodePage::Western {
        wide(&[low], code_page).ok_or_else(unread)?
    } else {
        return Err(unread());
    };
    Ok(units.first().copied().map(u32::from))
}

impl Fonted<'_> {
    /// 行の高さ。
    ///
    /// # 契約
    /// - 拒む: 大きさの決まらないフォント、溢れる高さ、1252 の SYSTEM_FONT の他の点の文字のフォント、ファイルを添えていない SYSTEM_FONT なら断る
    /// - 後: 文字の上と下の高さの和 @test(sake::guests textspan::the_default_host_matches_windows)
    pub fn height(&self) -> Result<i32, Halt> {
        match self {
            Fonted::Memory(ttf, logical) => {
                let [height, ..] = truetype::metrics(ttf, logical).ok_or_else(|| refused(Gdi32Case::FontSizeUndetermined))?;
                i32::try_from(height).map_err(|_| refused(Gdi32Case::TooWide))
            }
            Fonted::Machine(found, _) => found.height().map_err(system_halt),
            Fonted::Raster(raster) if raster.is_western_system() => {
                let [height, ..] = raster.longs;
                i32::try_from(height).map_err(|_| refused(Gdi32Case::TooWide))
            }
            Fonted::Raster(_) | Fonted::Stock => Err(refused(Gdi32Case::UnmeasuredSystemFont)),
        }
    }

    /// 2 バイトの文字集合のフォントか。
    ///
    /// # 契約
    /// - 後: 文字集合が SHIFTJIS_CHARSET なら真。SYSTEM_FONT は測った表に 2 バイトの字があるので真 @test(sake::guests gditext::the_default_host_matches_windows)
    #[must_use]
    pub const fn doubles(&self) -> bool {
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
    /// - 拒む: [`byte_char`] の拒む番号、機械の面に無い字 (Windows は機械につないだ別のフォントの字を使う)、SYSTEM_FONT の測っていない字なら断る
    /// - 後: メモリのフォントに無い字は 0 番のグリフの値 @test(sake::guests textwide::the_default_host_matches_windows)
    pub fn char_values(&self, code: u32, reading: Reading, (shape, smooth): (Shape, Smooth), code_page: CodePage) -> Result<[i32; 3], Halt> {
        if matches!(self, Fonted::Stock) {
            let known = matches!(reading, Reading::Bytes) || (0x20..=0x7E).contains(&code);
            let width = metrics::charcode_width(code).filter(|_| known).ok_or_else(|| refused(Gdi32Case::UnmeasuredCharacter))?;
            return Ok([0, width.cast_signed(), 0]);
        }
        if let Fonted::Raster(raster) = self {
            return raster_values(raster, code, reading);
        }
        let code = match reading {
            Reading::Bytes => byte_char(code, self.doubles(), code_page)?,
            Reading::Units => Some(u32::from(unit_of(code))),
        };
        match self {
            Fonted::Memory(ttf, logical) => memory_values(ttf, logical, code.map(|code| ttf::glyph_of(ttf, code)).absent(Absent::NotFound, 0), (shape, smooth)),
            Fonted::Machine(found, _) => {
                let code = code.ok_or_else(|| refused(Gdi32Case::UnmeasuredCharacter))?;
                let (glyph, step) = found.placed(code).map_err(system_halt)?;
                machine_values(found, glyph, step, (shape, smooth)).map_err(system_halt)
            }
            Fonted::Raster(_) | Fonted::Stock => Err(refused(Gdi32Case::UnmeasuredCharacter)),
        }
    }

    /// 面が自分で持つ字 `code` の送り幅。
    ///
    /// # 契約
    /// - 拒む: 面に無い字 (Windows は機械につないだ別のフォントの字を使う)、SYSTEM_FONT、[`char_values`](Self::char_values) の拒むものなら断る
    /// - 後: [`char_values`](Self::char_values) の送り幅 @test(sake::guests textspan::the_default_host_matches_windows)
    pub fn own_width(&self, code: u32) -> Result<i32, Halt> {
        let [_, width, _] = match self {
            Fonted::Memory(ttf, logical) => match ttf::glyph_of(ttf, code) {
                0 => return Err(refused(Gdi32Case::LinkedFontGlyph)),
                glyph => memory_values(ttf, logical, glyph, (Shape::Whole, Smooth::Bilevel))?,
            },
            Fonted::Machine(found, _) => {
                let (glyph, step) = found.placed(code).map_err(system_halt)?;
                machine_values(found, glyph, step, (Shape::Whole, Smooth::Bilevel)).map_err(system_halt)?
            }
            Fonted::Raster(_) | Fonted::Stock => return Err(refused(Gdi32Case::UnmeasuredSystemFont)),
        };
        Ok(width)
    }

    /// グリフ `glyph` の値。
    ///
    /// # 契約
    /// - 拒む: SYSTEM_FONT (番号の順を測っていない)、[`Sized::stepped`] と [`sides`] の拒むグリフなら断る
    /// - 後: 無い番号は 0 番のグリフの値 @test(sake::guests textwide::the_default_host_matches_windows)
    pub fn glyph_values(&self, glyph: u16, (shape, smooth): (Shape, Smooth)) -> Result<[i32; 3], Halt> {
        match self {
            Fonted::Memory(ttf, logical) => {
                let glyph = if glyph < ttf.num_glyphs { glyph } else { 0 };
                memory_values(ttf, logical, glyph, (shape, smooth))
            }
            Fonted::Machine(found, _) => {
                let glyph = if glyph < found.face.glyph_count { glyph } else { 0 };
                let step = found.stepped(glyph, None).map_err(system_halt)?;
                machine_values(found, glyph, step, (shape, smooth)).map_err(system_halt)
            }
            Fonted::Raster(_) | Fonted::Stock => Err(refused(Gdi32Case::NonDefaultFont)),
        }
    }
}

/// 点の文字のフォントの番号 `code` の字の値。
///
/// # 契約
/// - 拒む: UTF-16 の単位は [`Raster::unit_width`] の拒むものなら `UnmeasuredCharacter`
/// - 後: 字の前後の隙間の無い [0, 送り幅, 0]。0xFF を超える番号は 2 バイトの字 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests japan::stockfont::the_japanese_host_matches_windows) @test(sake::guests westfont::the_default_host_matches_windows)
fn raster_values(raster: &Raster, code: u32, reading: Reading) -> Result<[i32; 3], Halt> {
    let step = match reading {
        Reading::Bytes => raster.code_step(code),
        Reading::Units => raster.unit_width(unit_of(code)),
    };
    let step = step.ok_or_else(|| refused(Gdi32Case::UnmeasuredCharacter))?;
    Ok([0, i32::from(step), 0])
}

/// メモリのフォントのグリフ `glyph` の値。
///
/// # 契約
/// - 拒む: 大きさの決まらないフォント、ABC で輪郭の無いグリフなら断る
/// - 後: 送り幅の関数なら [0, 送り幅, 0]、ABC の関数なら三つの幅 @test(sake::guests textwide::the_default_host_matches_windows)
fn memory_values(ttf: &Ttf, logical: &Font, glyph: u16, (shape, smooth): (Shape, Smooth)) -> Result<[i32; 3], Halt> {
    let whole = |pixels: i64| i32::try_from(pixels).map_err(|_| memfont_halt(MemfontError::Overflow));
    match shape {
        Shape::Whole | Shape::Sixteenth => {
            let width = truetype::glyph_width(ttf, logical, glyph).ok_or_else(|| memfont_halt(MemfontError::Unsized))?;
            Ok([0, whole(width)?, 0])
        }
        Shape::Sides | Shape::FloatSides => {
            let (before, width, after) = truetype::abc(ttf, logical, glyph, smooth).ok_or_else(|| memfont_halt(MemfontError::NoOutline))?;
            Ok([whole(before)?, whole(width)?, whole(after)?])
        }
    }
}

/// 機械のフォントの、送り幅 `step` のグリフ `glyph` の値。
///
/// # 契約
/// - 拒む: ABC で [`sides`] の拒むもの
/// - 後: 送り幅の関数なら [0, 送り幅, 0]、ABC の関数なら [`sides`] @test(sake::guests textwide::the_default_host_matches_windows)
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
/// - 後: 三つの和は `step` @test(sake::guests textwide::the_default_host_matches_windows) @test(sake::guests textink::the_default_host_matches_windows) @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
fn sides(found: &Sized<'_>, glyph: u16, step: i32, smooth: Smooth) -> Result<[i32; 3], SystemError> {
    let spread = |ink: Inked| Advance(step).split(ink).ok_or(SystemError::Unsized);
    let strikes = found.face.bitmaps.and_then(|index| found.file.strikes.get(index)).zip(found.size.square());
    match strikes.map(|(strikes, ppem)| strikes.dots(ppem, glyph)).absent(Absent::NotFound, Err(StrikeError::NoStrike)) {
        Ok(dots) => {
            let (left, width) = dots.inked();
            return spread(Inked { left, width: scaling::bolder(width, found.bold) });
        }
        Err(StrikeError::NoStrike | StrikeError::NoGlyph) => {}
        Err(error @ StrikeError::Unreadable) => return Err(SystemError::Strike(error)),
    }
    let (over, size) = if found.bold {
        let ppem = found.size.square().ok_or(SystemError::Unmeasured)?;
        let (over, shrunk) = scaling::shrunk(ppem).ok_or(SystemError::Unsized)?;
        (over, Ppem { wide: shrunk, tall: shrunk })
    } else {
        (0, found.size)
    };
    // 埋め込みのビットマップのある大きさは、ビットマップの無いグリフも白黒で描く。
    let smooth = if strikes.is_some_and(|(_, ppem)| found.face.has_strike(ppem)) { Smooth::Bilevel } else { smooth };
    let (least, most) = outline::extent(found, glyph, smooth, size)?;
    let (Some(least), Some(most)) = (least, most) else { return spread(Inked { left: 0, width: 1 }) };
    let (left, right) = smooth.columns(least..most).ok_or(SystemError::Unsized)?;
    spread(Columns { left, right }.inked(over).ok_or(SystemError::Unsized)?)
}
