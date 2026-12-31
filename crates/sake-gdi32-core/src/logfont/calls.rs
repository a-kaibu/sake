//! 論理フォントを作る関数: `CreateFontA`・`CreateFontW`・`CreateFontIndirectA`・`CreateFontIndirectW`・`CreateFontIndirectExW`。

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

use kome::Resource;
use sake_kernel32_core::codepage::{self, CodePage, cp932, cp932::Invalid};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Bool32, Extent, Number};
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use super::written::{DESIGN_STAMP, NAME_UNITS, Written};
use super::{Bound, FACE_LEN, Font, Glyphs, HEADER_LEN, before_nul, header_words};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

/// 論理フォントを作れる表。
pub trait Fonts {
    /// `font` の名前 (既定の ANSI コードページ `code_page` のバイト) の対応づく実体: 名前の一致する登録したメモリのフォント、
    /// 無ければ機械のフォントの面 (機械に無い名前の代わりの面も)、無ければビットマップの書体。
    fn bind(&self, font: &Font, code_page: CodePage) -> Bound;

    /// フォントのオブジェクトを足してハンドルを返す。ハンドルが尽きれば `None`。
    fn add_font(&mut self, font: Font) -> Option<Hgdi>;
}

/// 処理の関数の引数のほかに借りるもの。
pub struct Making<'a> {
    /// フォントの表。
    pub table: &'a mut dyn Fonts,
    /// 引数を読むゲストのメモリ。
    pub guest: Guest<'a>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
}

/// LOGFONTW の大きさ。
pub const LOGFONTW_LEN: usize = 92;
/// 軸の無い ENUMLOGFONTEXDVW の大きさ。
const RECORD_LEN: usize = 356;
/// LOGFONT の後ろの 8 バイト (設計の欄) の始まり。
const DESIGN_AT: usize = RECORD_LEN - 8;
/// 名前の欄の、NUL の前に置けるバイト数。
const NAME_ROOM: usize = FACE_LEN - 1;
/// ENUMLOGFONTEXDVW の軸の数の位置 (LOGFONTW、三つの名前、DESIGNVECTOR の印の後)。
const AXES_AT: u32 = 352;
/// DESIGNVECTOR の軸の数の上限。
const MOST_AXES: u32 = 16;

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// CreateFont の引数: 高さ、幅、傾き 2 つ、太さ、斜体、下線、打ち消し線、文字集合、出力と切り取りの精度、品質、形、名前の番地。
type Arguments = (Extent, Extent, Number, Number, Number, Bool32, Bool32, Bool32, Number, Number, Number, Number, Number, Va);

/// LOGFONTW の名前の欄の UTF-16 の単位 `units` (最初の NUL まで) を既定の ANSI コードページ `code_page` の名前の欄にする。
fn wide_face(units: &[u16], code_page: CodePage) -> Result<[u8; FACE_LEN], Gdi32Case> {
    let name = before_nul(units);
    let bytes = codepage::ansi(name, code_page).ok_or(Gdi32Case::WideNameNotInAnsi)?;
    padded(&bytes).ok_or(Gdi32Case::WideNameOver32AnsiBytes)
}

/// ANSI の名前 `bytes` を名前の欄 (32 バイト) に置く。
///
/// # 契約
/// - 拒む: 32 バイトを超えれば `None`
/// - 後: `bytes` を前に置き、後ろを 0 で埋めた 32 バイト @kani(gdi_font_padded)
fn padded(bytes: &[u8]) -> Option<[u8; FACE_LEN]> {
    if bytes.len() > FACE_LEN {
        return None;
    }
    let mut face = [0u8; FACE_LEN];
    for (slot, byte) in face.iter_mut().zip(bytes) {
        *slot = *byte;
    }
    Some(face)
}

/// 軸の数 `axes` のフォントを作れるか。
///
/// # 契約
/// - 拒む: 最上位のビットの立つ数 (Windows は構造体の外を写して止まる) は `None`
/// - 後: [`MOST_AXES`] までなら真 @kani(gdi_font_axes) @test(sake::guests fontexw::the_default_host_matches_windows)
const fn axes_fit(axes: u32) -> Option<bool> {
    if axes & 0x8000_0000 != 0 { None } else { Some(axes <= MOST_AXES) }
}

/// CreateFont の引数の LOGFONT の名前の前の 7 語。
///
/// # 契約
/// - 後: 高さ・幅・傾き 2 つ・太さはそのまま、斜体から文字集合までと、精度 2 つ・品質・形は引数の下位のバイトを並べた語 @kani(gdi_font_header) @test(sake::guests createfont::the_default_host_matches_windows)
fn header_of((height, width, escapement, orientation, weight, italic, underline, strike_out, char_set, out_precision, clip_precision, quality, pitch_and_family, _): Arguments) -> [u32; 7] {
    let bytes = |values: [u32; 4]| u32::from_le_bytes(values.map(|value| value.to_le_bytes()[0]));
    [height.0.cast_unsigned(), width.0.cast_unsigned(), escapement.0, orientation.0, weight.0, bytes([italic.0, underline.0, strike_out.0, char_set.0]), bytes([out_precision.0, clip_precision.0, quality.0, pitch_and_family.0])]
}

/// 名前の実体に結んで新しいハンドルにする。最後のエラーは変えない。
fn add(lent: &mut Making<'_>, mut font: Font) -> Result<Answer, Halt> {
    font.bound = lent.table.bind(&font, lent.code_page);
    let handle = lent.table.add_font(font).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(Answer::new(handle.0))
}

/// LOGFONTW の 28 バイトと名前の欄 (ENUMLOGFONTEXDVW なら後ろの 3 つの欄も) を持つ `bytes` と、DESIGNVECTOR の印 `stamp`
/// のフォント。名前は `code_page` の ANSI にする。
///
/// # Errors
///
/// 28 バイトより短い並びと、ANSI にできないか 32 バイトを超える名前。
pub fn wide_font(bytes: &[u8], stamp: u32, code_page: CodePage) -> Result<Font, Gdi32Case> {
    let (head, names) = bytes.split_at_checked(HEADER_LEN).ok_or(Gdi32Case::UnreadableLogFont)?;
    let units: Vec<u16> = names.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).take(NAME_UNITS).collect();
    let face = wide_face(units.get(..FACE_LEN).absent(Absent::PastEnd, &units), code_page)?;
    Ok(Font { header: header_words(head), face, bound: Bound::Nothing, written: Some(Written::new(units, stamp)), glyphs: Glyphs::Measured })
}

/// [`wide_font`] のフォントを足す。
fn add_wide(lent: &mut Making<'_>, bytes: &[u8], stamp: u32) -> Result<Answer, Halt> {
    let font = wide_font(bytes, stamp, lent.code_page).map_err(refused)?;
    add(lent, font)
}

/// `CreateFontIndirectA`: NULL なら NULL (最後のエラーは変えない)。他は LOGFONTA を [`Font::from_logfont`] で覚えた新しい
/// フォントのハンドル。
///
/// # Errors
///
/// 読めない LOGFONTA と、ハンドルの尽き。
pub fn create_font_indirect_a(mut lent: Making<'_>, (logfont,): (Va,)) -> Result<Answer, Halt> {
    if logfont.get() == 0 {
        return Ok(Answer::new(0));
    }
    let bytes = lent.guest.read::<60>(logfont)?;
    add(&mut lent, Font::from_logfont(&bytes))
}

/// `CreateFontIndirectW`: NULL なら NULL (最後のエラーは変えない)。他は名前の前の 28 バイトと ANSI にした名前を覚えた新しい
/// フォントのハンドル。
///
/// # Errors
///
/// 読めない LOGFONTW、ANSI にできない名前、ハンドルの尽き。
pub fn create_font_indirect_w(mut lent: Making<'_>, (logfont,): (Va,)) -> Result<Answer, Halt> {
    if logfont.get() == 0 {
        return Ok(Answer::new(0));
    }
    let bytes = lent.guest.read::<LOGFONTW_LEN>(logfont)?;
    add_wide(&mut lent, &bytes, DESIGN_STAMP)
}

/// `CreateFontIndirectExW`: ENUMLOGFONTEXDVW から論理フォントを作る。
///
/// Windows (guest/fontexw.golden): 前の LOGFONTW だけが面を決め、全体の名前・形の名前・文字集合の名前・DESIGNVECTOR の印と
/// 軸の値は、可変でない面の結び方を変えない。軸の数が 16 を超えれば作らず NULL。
///
/// # Errors
///
/// 読めない構造体、上位のビットの立つ軸の数 (Windows は構造体の外を写して止まる)、ANSI にできない名前、ハンドルの尽き。
pub fn create_font_indirect_ex_w(mut lent: Making<'_>, (font,): (Va,)) -> Result<Answer, Halt> {
    let axes = u32::from_le_bytes(lent.guest.read::<4>(font.wrapping_add(AXES_AT))?);
    match axes_fit(axes) {
        None => Err(refused(Gdi32Case::NegativeLength)),
        Some(false) => Ok(Answer::new(0)),
        Some(true) => {
            let bytes = lent.guest.read::<RECORD_LEN>(font)?;
            let (record, design) = bytes.split_at(DESIGN_AT);
            let stamp = design.first_chunk::<4>().map(|word| u32::from_le_bytes(*word)).absent(Absent::Omitted, DESIGN_STAMP);
            add_wide(&mut lent, record, stamp)
        }
    }
}

/// `CreateFontA`: 引数から作る論理フォント。高さ・幅・傾き 2 つ・太さの語、BYTE の欄の 8 つの引数の下位のバイト、名前の最初の
/// NUL の前の多くても 31 バイト (NULL は空)。
///
/// # Errors
///
/// 読めない名前、932 の画面で CP932 として正しくない名前、ハンドルの尽き。
pub fn create_font_a(mut lent: Making<'_>, arguments: Arguments) -> Result<Answer, Halt> {
    let mut face = [0u8; FACE_LEN];
    let name = arguments.13;
    if name.get() != 0 {
        let mut at = name;
        for slot in face.iter_mut().take(NAME_ROOM) {
            let [byte] = lent.guest.read::<1>(at).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableName))?;
            if byte == 0 {
                break;
            }
            *slot = byte;
            at = at.wrapping_add(1);
        }
    }
    if lent.code_page == CodePage::Japanese && cp932::decode(before_nul(&face), Invalid::Fail).is_err() {
        return Err(refused(Gdi32Case::NameInvalidCp932));
    }
    add(&mut lent, Font { header: header_of(arguments), face, bound: Bound::Nothing, written: None, glyphs: Glyphs::Measured })
}

/// `CreateFontW`: 引数から作る論理フォント (W の名前)。NULL の名前は空の名前 (guest/objectw.golden の font.none)。
///
/// # Errors
///
/// 読めない名前、32 単位までに NUL の無い名前、ANSI にできない名前、ハンドルの尽き。
pub fn create_font_w(mut lent: Making<'_>, arguments: Arguments) -> Result<Answer, Halt> {
    let name = arguments.13;
    let units = if name.get() == 0 {
        Vec::new()
    } else {
        let read = lent.guest.wide_string(name, FACE_LEN).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableName))?;
        read.ok_or(refused(Gdi32Case::NameWithoutNul))?
    };
    let face = wide_face(&units, lent.code_page).map_err(refused)?;
    add(&mut lent, Font { header: header_of(arguments), face, bound: Bound::Nothing, written: Some(Written::new(units, DESIGN_STAMP)), glyphs: Glyphs::Measured })
}
