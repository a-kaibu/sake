//! W の書体の列挙 `EnumFontFamiliesExW` (体験版 47d8)。
//!
//! 日本語の Windows (808 の PC、guest/widefont.ja-golden) の「ＭＳ ゴシック」: 文字集合ごとに一つの書体、DEFAULT_CHARSET は扱う
//! 七つの文字集合の順。OS/2 に無い中国語の文字集合 (0x86・0x88) も、頼んだ文字集合の書体が一つ来て、文字集合の名前だけが英語の
//! CHINESE_GB2312・CHINESE_BIG5 になる。止め方・答え・最後のエラーは A と同じ。測った文字集合と名前の組の他は断る。
//!
//! W の家族の列挙 `EnumFontFamiliesW` と `EnumFontsW` (CI の 1252 の Windows、guest/fontfamw.golden): 呼び戻しは (ENUMLOGFONTW、
//! NEWTEXTMETRICW (TrueType でなければ TEXTMETRICW)、FontType、lParam)。名前のある列挙と空の名前は二つの関数で同じで、名前 NULL は
//! EnumFontsW だけが、可変の書体 (Cascadia Code・Cascadia Mono) の形ごとの行も渡す。DC でないハンドルは ERROR_INVALID_HANDLE で 0。

use sake_num::{Absent, OrAbsent};
use sake::win::args::{Flags, Hdc, Param};
use sake::win::portable::{CodeAt, LongPtr};
use super::super::widths::is_no_dc;
use super::{FACE_ROOM, NOTHING, Table, WIDE_FAMILY_LISTS, FontWalk, measured_wide, name_matches, next};
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::{Reply, WinError};
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use crate::Gdi;
use crate::api::dc_ref_of;

const API: &str = "EnumFontFamiliesExW";
/// LOGFONTW の大きさ。
const LOGFONTW_LEN: usize = 92;

/// # 契約
/// - 拒む: DC でないハンドル、読めない LOGFONTW、NUL の無い名前、測っていない文字集合と名前の組なら `End`
/// - 後: 測った組の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1)。最後のエラーは変えない @test(sake::guests japan::widefont::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, CodeAt, LongPtr, Flags)) -> Result<Reply, End>)]
pub(super) fn enum_font_families_ex_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, font, proc_addr, data, _flags): (Hdc, Va, CodeAt, LongPtr, Flags)) -> Result<Reply, End> {
    let at = ctx.at();
    dc_ref_of(ctx.dll(), API, dc.0)?;
    let Ok(bytes) = ctx.read_or_raise::<[u8; LOGFONTW_LEN]>(font)? else {
        return Err(unsupported(API, Gdi32Case::UnreadableLogFont));
    };
    let charset = bytes.get(super::CHARSET_AT).copied().absent_default(Absent::PastEnd);
    let units: Vec<u16> = bytes.get(super::FACE_AT..).absent_default(Absent::PastEnd).as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let end = units.iter().position(|unit| *unit == 0).ok_or(unsupported(API, Gdi32Case::NameWithoutNul))?;
    let face = units.get(..end).absent_default(Absent::PastEnd);
    let (list, count) = measured_wide(ctx.core().code_page, charset, face).ok_or(unsupported(API, Gdi32Case::UnmeasuredCharsetAndName))?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr.at().get(), data.0), Table::Wide(list), 0..count);
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}

/// 測った W の家族の列挙の書体の番号の列 (渡す順)。`fonts` は EnumFontsW か。
///
/// # 契約
/// - 拒む: 1252 でないコードページ、測っていない名前なら `None`
/// - 後: 名前 (`None` は NULL) が大文字と小文字 (ASCII) を除いて同じ測った列挙の番号の列。NULL の他は二つの関数で同じ @test(sake::guests fontfamw::the_default_host_matches_windows)
fn measured_family(page: CodePage, fonts: bool, family: Option<&[u8]>) -> Option<&'static [u16]> {
    match page {
        CodePage::Western => {
            let same = |(only, known, _): &&(bool, Option<&str>, &[u16])| (family.is_some() || *only == fonts) && name_matches(known.map(str::as_bytes), family);
            WIDE_FAMILY_LISTS.iter().find(same).map(|(_, _, rows)| *rows)
        }
        CodePage::Japanese => None,
    }
}

/// `EnumFontFamiliesW(DC, 家族の名前, 呼び戻し, lParam)`。
///
/// # 契約
/// - 拒む: [`walk_families`] の拒むもの
/// - 後: [`walk_families`] の列挙 @test(sake::guests fontfamw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
pub(super) fn enum_font_families_w(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    walk_families(ctx, "EnumFontFamiliesW", false, args)
}

/// `EnumFontsW(DC, 書体の名前, 呼び戻し, lParam)`。
///
/// # 契約
/// - 拒む: [`walk_families`] の拒むもの
/// - 後: [`walk_families`] の列挙 @test(sake::guests fontfamw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
pub(super) fn enum_fonts_w(ctx: &mut Ctx<'_, '_, Gdi>, args: (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    walk_families(ctx, "EnumFontsW", true, args)
}

/// W の家族の列挙を `api` の名前で始める。`fonts` は EnumFontsW か。
///
/// # 契約
/// - 拒む: 読めないか 32 単位までに NUL の無い名前、測っていない名前かコードページなら `api` の `End`
/// - 後: DC でないハンドルは ERROR_INVALID_HANDLE で 0。他は測った名前の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1) @test(sake::guests fontfamw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, bool, (Hdc, Va, Va, Param)) -> Result<Reply, End>)]
fn walk_families(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, fonts: bool, (dc, family, proc_addr, data): (Hdc, Va, Va, Param)) -> Result<Reply, End> {
    if is_no_dc(ctx.dll(), dc.0) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let at = ctx.at();
    dc_ref_of(ctx.dll(), api, dc.0)?;
    let unmeasured = || unsupported(api, Gdi32Case::UnmeasuredCharsetAndName);
    let name = if family.get() == 0 {
        None
    } else {
        let read = abi::read_wide(ctx.core().process, ctx.env(), family, FACE_ROOM).or_unsupported(api, Gdi32Case::UnreadableName)?;
        let units = read.ok_or(unsupported(api, Gdi32Case::NameWithoutNul))?;
        // 測った名前は全て ASCII。
        let ascii = |unit: &u16| u8::try_from(*unit).ok().filter(u8::is_ascii);
        Some(units.units().iter().map(ascii).collect::<Option<Vec<u8>>>().ok_or_else(unmeasured)?)
    };
    let rows = measured_family(ctx.core().code_page, fonts, name.as_deref()).ok_or_else(unmeasured)?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr.get(), u64::from(data.0)), Table::WideFamilies, rows.iter().copied());
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}
