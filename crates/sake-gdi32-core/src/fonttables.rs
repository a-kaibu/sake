//! フォントのファイルの表をそのまま答える関数: GetFontData・GetFontUnicodeRanges・GetGlyphIndicesW・GetKerningPairsA/W・
//! GetTextCharset・GetTextCharsetInfo・GetTextFaceW。
//!
//! 規則は CI の Windows で、メモリのフォントと MS ゴシックの三つの面を測った (guest/texttable.golden、docs/measured/gdi32.md)。

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent, host_len};
use sake_winapi::args::{DataLength, Flags, Hdc, Number, Offset};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::fontdata::{Part, glyph_set, share};
use crate::lettering::{Lettering, Source, count, is_no_dc, read_units, refused, source, written};

pub use self::naming::{get_text_charset, get_text_charset_info, get_text_face_w};

mod naming;

/// 処理の関数の引数のほかに借りるもの。
pub struct Lettered<'a> {
    /// フォントの表。
    pub fonts: &'a mut dyn Lettering,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
}

/// GetFontData と GetGlyphIndicesW の失敗の答え (GDI_ERROR)。
const GDI_ERROR: u32 = u32::MAX;
/// 面に無い字に 0xFFFF を答えさせる GetGlyphIndicesW の旗。
const GGI_MARK_NONEXISTING_GLYPHS: u32 = 1;

/// 書体が字形を置き換えると言う (GSUB の表に札のある) 文字の種類。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reshaped {
    /// OS/2 の表の無い書体。札を見ない。
    Every,
    /// GSUB の ScriptList の札。
    Listed(Vec<u32>),
}

/// GSUB の表 `table` の ScriptList の札。
///
/// # 契約
/// - 後: 表の終わりの前まで、並びの順の札 @test(the_gothic_faces_reshape_three_scripts)
fn script_tags(table: &sake_font::ttf::Reader<'_>) -> Vec<u32> {
    let mut tags = Vec::new();
    let Some(list) = table.u16(4).map(usize::from) else { return tags };
    let Some(count) = table.u16(list) else { return tags };
    let mut at = list.saturating_add(2);
    for _ in 0..count {
        let Some(tag) = table.u32(at) else { return tags };
        tags.push(tag);
        at = at.saturating_add(6);
    }
    tags
}

/// DC `dc` に選んだフォントが字形を置き換えると言う、文字の種類。
///
/// # 契約
/// - 拒む: DC でないハンドルと、表を引けないフォント
/// - 後: OS/2 の表が無ければ [`Reshaped::Every`]、他は GSUB の札 (表が無ければ空) @test(the_table_functions_answer_without_a_dc) @test(sake::guests uspjoin::the_default_host_matches_windows)
pub fn reshaped(fonts: &dyn Lettering, dc: u32) -> Result<Reshaped, Halt> {
    let found = source(fonts, dc)?;
    if found.table(*b"OS/2").is_none() {
        return Ok(Reshaped::Every);
    }
    let tags = match found.table(*b"GSUB") {
        Some(table) => script_tags(&table),
        None => Vec::new(),
    };
    Ok(Reshaped::Listed(tags))
}

/// GetFontData: フォントのファイルの表のバイト列。
///
/// DC でないハンドルは ERROR_INVALID_HANDLE で GDI_ERROR。表 0 は面の目録からファイルの終わりまで、表 ttcf は TTC のファイルの
/// 全体。無い表と、表の終わりを過ぎる位置は (最後のエラーを変えずに) GDI_ERROR。出力先が NULL か大きさ 0 なら `offset` からの残りの
/// 長さ、他は残りと大きさの小さい方を写して、写した長さ。
///
/// # Errors
///
/// 表を引けないフォントと、書けない出力先。
pub fn get_font_data(mut lent: Lettered<'_>, (dc, table, offset, out, size): (Hdc, Number, Offset, Va, DataLength)) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    if is_no_dc(lent.fonts, dc.0) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, GDI_ERROR));
    }
    let found = source(lent.fonts, dc.0)?;
    let (file, directory) = found.file();
    let bytes = match table.0.to_le_bytes() {
        [0, 0, 0, 0] => file.get(directory..),
        [b't', b't', b'c', b'f'] => file.starts_with(b"ttcf").then_some(file),
        tag => found.table(tag).map(|table| table.bytes),
    };
    let whole = out.get() == 0 || size.0 == 0;
    let offset = host_len(offset.0);
    let Some((bytes, copied)) = bytes.and_then(|bytes| Some((bytes, share(Part { len: bytes.len(), offset, size: host_len(size.0) }, whole)?))) else {
        return Ok(Answer::new(GDI_ERROR));
    };
    if !whole {
        let part = bytes.get(offset..).and_then(|rest| rest.get(..copied)).absent_default(Absent::PastEnd);
        written(&mut lent.guest, out, part)?;
    }
    count(copied)
}

/// GetFontUnicodeRanges: 面にある字の範囲 (GLYPHSET)。
///
/// DC でないハンドルは最後のエラーを変えずに 0。他は GLYPHSET (長さ、旗 0、字の数、範囲の数、文字対応表の区間ごとの初めの字と数) を、
/// 出力先が NULL でなければ書いて、その長さ。
///
/// # Errors
///
/// 表を引けないフォント、文字対応表の読めないフォント、書けない出力先。
pub fn get_font_unicode_ranges(mut lent: Lettered<'_>, (dc, out): (Hdc, Va)) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    if is_no_dc(lent.fonts, dc.0) {
        return Ok(Answer::new(0));
    }
    let runs = source(lent.fonts, dc.0)?.table(*b"cmap").and_then(sake_font::ttf::segments).ok_or_else(|| refused(Gdi32Case::UnmeasuredFontFacts))?;
    let head = glyph_set(runs.iter().map(|run| run.1)).ok_or_else(|| refused(Gdi32Case::TooWide))?;
    let [size, ..] = head;
    if out.get() != 0 {
        let mut bytes = Vec::new();
        for word in head {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for (first, count) in runs {
            bytes.extend_from_slice(&first.to_le_bytes());
            bytes.extend_from_slice(&count.to_le_bytes());
        }
        written(&mut lent.guest, out, &bytes)?;
    }
    Ok(Answer::new(size))
}

/// 字のグリフの番号 `glyph` (面に無ければ 0) の、旗 `flags` での答え。
///
/// # 契約
/// - 後: 面に無い字は GGI_MARK_NONEXISTING_GLYPHS なら 0xFFFF、他は番号のまま @kani(gdi_told_glyph) @test(sake::guests texttable::the_default_host_matches_windows)
const fn told_glyph(glyph: u16, flags: u32) -> u16 {
    if glyph == 0 && flags & GGI_MARK_NONEXISTING_GLYPHS != 0 { u16::MAX } else { glyph }
}

/// GetGlyphIndicesW: 字ごとのグリフの番号。
///
/// DC でないハンドル、NULL の文字列か出力先、0 個は、最後のエラーを変えずに GDI_ERROR。他は番号 (面に無い字は 0、
/// GGI_MARK_NONEXISTING_GLYPHS なら 0xFFFF) を書いて、字の数。
///
/// # Errors
///
/// 負の長さ、読めない文字列、表を引けないフォント、書けない出力先。
pub fn get_glyph_indices_w(mut lent: Lettered<'_>, (dc, text, len, out, flags): (Hdc, Va, DataLength, Va, Flags)) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    if is_no_dc(lent.fonts, dc.0) || text.get() == 0 || out.get() == 0 || len.0 == 0 {
        return Ok(Answer::new(GDI_ERROR));
    }
    let units = read_units(&mut lent.guest, text, len.0)?;
    let found = source(lent.fonts, dc.0)?;
    let bytes: Vec<u8> = units.into_iter().flat_map(|unit| {
        let glyph = match &found {
            Source::Registered(ttf, ..) => sake_font::ttf::glyph_of(ttf, u32::from(unit)),
            Source::Machine(_, face, ..) => face.cmap.binary_search_by_key(&u32::from(unit), |(code, _)| *code).ok().and_then(|at| face.cmap.get(at)).map(|(_, glyph)| *glyph).absent(Absent::NotFound, 0),
        };
        told_glyph(glyph, flags.0).to_le_bytes()
    }).collect();
    written(&mut lent.guest, out, &bytes)?;
    Ok(Answer::new(len.0))
}

/// 詰める字の組の出力先 `out` が、NULL でないのに置ける数 `count` が 0 か。
///
/// # 契約
/// - 後: 出力先があって 0 個のときだけ真 @kani(gdi_kerning_room) @test(sake::guests texttable::the_default_host_matches_windows)
const fn roomless(count: u32, out: u32) -> bool {
    count == 0 && out != 0
}

/// GetKerningPairsA と GetKerningPairsW: 詰める字の組の数。
///
/// 0 個の出力先が NULL でなければ ERROR_INVALID_PARAMETER で 0。DC でないハンドルと表の無いフォントは、最後のエラーを変えずに 0。
///
/// # Errors
///
/// 表を引けないフォントと、詰め幅の表 (kern) のあるフォント。
pub fn get_kerning_pairs(lent: Lettered<'_>, (dc, count, out): (Hdc, DataLength, Va)) -> Result<Answer, Halt> {
    lent.fonts.used(Hgdi(dc.0));
    if roomless(count.0, out.get()) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    if !is_no_dc(lent.fonts, dc.0) && source(lent.fonts, dc.0)?.table(*b"kern").is_some() {
        return Err(refused(Gdi32Case::UnmeasuredFontFacts));
    }
    Ok(Answer::new(0))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
