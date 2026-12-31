//! 列挙の六つの関数。

use core::marker::PhantomData;

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Flags, Hdc, Param};
use sake_winapi::error::WinError;
use sake_winapi::guest::{OrFault as _, Va};
use sake_winapi::portable::{CodeAt, LongPtr, PortableArgs};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::walk::{Callee, Table};
use super::{Enumerating, FontWalk, Visit, refused, resume};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::typeface::listed::{FAMILY_LISTS_932, WIDE_FAMILY_LISTS, measured, measured_wide, name_matches};

/// LOGFONTA の大きさ。
const LOGFONT_LEN: usize = 60;
/// LOGFONTW の大きさ。
const LOGFONTW_LEN: usize = 92;
/// LOGFONT の文字集合の位置。
const CHARSET_AT: usize = 23;
/// LOGFONT の名前の位置。
const FACE_AT: usize = 28;
/// LOGFONT の名前の欄の大きさ (終わりの NUL を含む)。
const FACE_ROOM: usize = 32;

/// `dc` が DC でなければ断る。
fn dc_of(state: &Enumerating<'_>, dc: Hdc) -> Result<(), Halt> {
    if state.table.is_dc(Hgdi(dc.0)) { Ok(()) } else { Err(refused(Gdi32Case::NotDc)) }
}

/// 測った家族の列挙の書体の番号の列 (渡す順)。
///
/// # 契約
/// - 拒む: 932 でないコードページ (家族の列挙を測っていない)、測っていない名前なら `None`
/// - 後: 名前 (`None` は NULL) が大文字と小文字 (ASCII) を除いて同じ測った列挙の番号の列 @test(sake::guests japan::fontfam::the_japanese_host_matches_windows)
pub(super) fn measured_family(page: CodePage, family: Option<&[u8]>) -> Option<&'static [u16]> {
    match page {
        CodePage::Japanese => FAMILY_LISTS_932.iter().find(|(known, _)| name_matches(*known, family)).map(|(_, rows)| *rows),
        CodePage::Western => None,
    }
}

/// 測った W の家族の列挙の書体の番号の列 (渡す順)。`fonts` は EnumFontsW か。
///
/// # 契約
/// - 拒む: 1252 でないコードページ、測っていない名前なら `None`
/// - 後: 名前 (`None` は NULL) が大文字と小文字 (ASCII) を除いて同じ測った列挙の番号の列。NULL の他は二つの関数で同じ @test(sake::guests fontfamw::the_default_host_matches_windows)
pub(super) fn measured_wide_family(page: CodePage, fonts: bool, family: Option<&[u8]>) -> Option<&'static [u16]> {
    match page {
        CodePage::Western => {
            let same = |(only, known, _): &&(bool, Option<&str>, &[u16])| (family.is_some() || *only == fonts) && name_matches(known.map(str::as_bytes), family);
            WIDE_FAMILY_LISTS.iter().find(same).map(|(_, _, rows)| *rows)
        }
        CodePage::Japanese => None,
    }
}

/// A の家族の列挙 (EnumFontFamiliesA と EnumFontsA) を始める。
fn families(mut state: Enumerating<'_>, (dc, family, proc_addr, data): (Hdc, Va, Va, Param)) -> Result<Step<Visit, FontWalk>, Halt> {
    dc_of(&state, dc)?;
    let name = if family.get() == 0 {
        None
    } else {
        let read = state.guest.c_string(family, FACE_ROOM).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableName))?;
        Some(read.ok_or_else(|| refused(Gdi32Case::NameWithoutNul))?)
    };
    let rows = measured_family(state.code_page, name.as_deref()).ok_or_else(|| refused(Gdi32Case::UnmeasuredCharsetAndName))?;
    let callee = Callee { target: proc_addr.get(), data: u64::from(data.0) };
    FontWalk::begin(&state, callee, Table::Families, rows.iter().copied()).start(state.code_page)
}

/// W の家族の列挙を始める。`fonts` は EnumFontsW か。
fn wide_families(mut state: Enumerating<'_>, fonts: bool, (dc, family, proc_addr, data): (Hdc, Va, Va, Param)) -> Result<Step<Visit, FontWalk>, Halt> {
    let object = Hgdi(dc.0);
    if dc.0 == 0 || (state.table.is_live(object) && !state.table.is_dc(object)) {
        return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0)));
    }
    dc_of(&state, dc)?;
    let unmeasured = || refused(Gdi32Case::UnmeasuredCharsetAndName);
    let name = if family.get() == 0 {
        None
    } else {
        let read = state.guest.wide_string(family, FACE_ROOM).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableName))?;
        let units = read.ok_or_else(|| refused(Gdi32Case::NameWithoutNul))?;
        // 測った名前は全て ASCII。
        let ascii = |unit: &u16| u8::try_from(*unit).ok().filter(u8::is_ascii);
        Some(units.iter().map(ascii).collect::<Option<Vec<u8>>>().ok_or_else(unmeasured)?)
    };
    let rows = measured_wide_family(state.code_page, fonts, name.as_deref()).ok_or_else(unmeasured)?;
    let callee = Callee { target: proc_addr.get(), data: u64::from(data.0) };
    FontWalk::begin(&state, callee, Table::WideFamilies, rows.iter().copied()).start(state.code_page)
}

/// 列挙の関数ごとの違い: 引数と、始めの一手。
pub trait Entry {
    /// 引数。
    type Args: PortableArgs;

    /// 始めの一手。
    ///
    /// # Errors
    ///
    /// 関数の拒むもの。
    fn start(state: Enumerating<'_>, args: Self::Args) -> Result<Step<Visit, FontWalk>, Halt>;
}

/// 関数 `E` の列挙。呼び戻しが戻った後は、どの関数も同じ。
pub struct Enumeration<E>(PhantomData<E>);

impl<E: Entry> Operation for Enumeration<E> {
    type Args = E::Args;
    type State<'a> = Enumerating<'a>;
    type Ask = Visit;
    type Next = FontWalk;

    fn start(state: Enumerating<'_>, args: E::Args) -> Result<Step<Visit, FontWalk>, Halt> {
        E::start(state, args)
    }

    fn resume(state: Enumerating<'_>, walk: FontWalk, result: u32) -> Result<Step<Visit, FontWalk>, Halt> {
        resume(&state, walk, result)
    }
}

/// `EnumFontFamiliesExA`。測った組の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1)。
/// 最後のエラーは変えない。拒むもの: DC でないハンドル、読めない LOGFONTA、NUL の無い名前、測っていない文字集合と名前の組。
pub struct EnumFontFamiliesExA;

impl Entry for EnumFontFamiliesExA {
    type Args = (Hdc, Va, Va, Param, Flags);

    fn start(mut state: Enumerating<'_>, (dc, font, proc_addr, data, _flags): Self::Args) -> Result<Step<Visit, FontWalk>, Halt> {
        dc_of(&state, dc)?;
        let bytes = state.guest.read::<LOGFONT_LEN>(font).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableLogFont))?;
        let unreadable = || refused(Gdi32Case::UnreadableLogFont);
        let (charset, face) = (bytes.get(CHARSET_AT).ok_or_else(unreadable)?, bytes.get(FACE_AT..).ok_or_else(unreadable)?);
        let end = face.iter().position(|&byte| byte == 0).ok_or_else(|| refused(Gdi32Case::NameWithoutNul))?;
        let name = face.get(..end).ok_or_else(|| refused(Gdi32Case::NameWithoutNul))?;
        let rows = measured(state.code_page, *charset, name).ok_or_else(|| refused(Gdi32Case::UnmeasuredCharsetAndName))?;
        let callee = Callee { target: proc_addr.get(), data: u64::from(data.0) };
        FontWalk::begin(&state, callee, Table::Fonts, rows.iter().copied()).start(state.code_page)
    }
}

/// `EnumFontFamiliesExW`。[`EnumFontFamiliesExA`] の W で、拒むものも同じ。
pub struct EnumFontFamiliesExW;

impl Entry for EnumFontFamiliesExW {
    type Args = (Hdc, Va, CodeAt, LongPtr, Flags);

    fn start(mut state: Enumerating<'_>, (dc, font, proc_addr, data, _flags): Self::Args) -> Result<Step<Visit, FontWalk>, Halt> {
        dc_of(&state, dc)?;
        let bytes = state.guest.read::<LOGFONTW_LEN>(font).or_fault()?.map_err(|_fault| refused(Gdi32Case::UnreadableLogFont))?;
        let charset = bytes.get(CHARSET_AT).copied().absent_default(Absent::PastEnd);
        let units: Vec<u16> = bytes.get(FACE_AT..).absent_default(Absent::PastEnd).as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        let end = units.iter().position(|unit| *unit == 0).ok_or_else(|| refused(Gdi32Case::NameWithoutNul))?;
        let name = units.get(..end).absent_default(Absent::PastEnd);
        let (list, count) = measured_wide(state.code_page, charset, name).ok_or_else(|| refused(Gdi32Case::UnmeasuredCharsetAndName))?;
        let callee = Callee { target: proc_addr.at().get(), data: data.0 };
        FontWalk::begin(&state, callee, Table::Wide(list), 0..count).start(state.code_page)
    }
}

/// `EnumFontFamiliesA(DC, 家族の名前, 呼び戻し, lParam)`。拒むもの: DC でないハンドル、読めないか 32 バイトまでに NUL の無い名前、
/// 測っていない名前かコードページ。
pub struct EnumFontFamiliesA;

/// `EnumFontsA(DC, 書体の名前, 呼び戻し, lParam)`。
///
/// 日本語の Windows 11 の 808 の PC (guest/fontsa.c) では、どの名前と DC
/// でも呼び戻しの引数 (FontType・LOGFONTA・TEXTMETRICA と NEWTEXTMETRICA の残り・lParam)・順・答え・最後のエラーが
/// 同じ引数の `EnumFontFamiliesA` と同じ (書体名の NUL より後ろは実機が前の中身を残すので比べない)。
pub struct EnumFontsA;

impl Entry for EnumFontFamiliesA {
    type Args = (Hdc, Va, Va, Param);

    fn start(state: Enumerating<'_>, args: Self::Args) -> Result<Step<Visit, FontWalk>, Halt> {
        families(state, args)
    }
}

impl Entry for EnumFontsA {
    type Args = (Hdc, Va, Va, Param);

    fn start(state: Enumerating<'_>, args: Self::Args) -> Result<Step<Visit, FontWalk>, Halt> {
        families(state, args)
    }
}

/// `EnumFontFamiliesW(DC, 家族の名前, 呼び戻し, lParam)`。DC でないハンドルは ERROR_INVALID_HANDLE で 0。拒むもの: 読めないか
/// 32 単位までに NUL の無い名前、測っていない名前かコードページ。
pub struct EnumFontFamiliesW;

impl Entry for EnumFontFamiliesW {
    type Args = (Hdc, Va, Va, Param);

    fn start(state: Enumerating<'_>, args: Self::Args) -> Result<Step<Visit, FontWalk>, Halt> {
        wide_families(state, false, args)
    }
}

/// `EnumFontsW(DC, 書体の名前, 呼び戻し, lParam)`。[`EnumFontFamiliesW`] と、名前 NULL の列挙の他は同じ。
pub struct EnumFontsW;

impl Entry for EnumFontsW {
    type Args = (Hdc, Va, Va, Param);

    fn start(state: Enumerating<'_>, args: Self::Args) -> Result<Step<Visit, FontWalk>, Halt> {
        wide_families(state, true, args)
    }
}
