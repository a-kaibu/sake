//! W の書体の列挙 `EnumFontFamiliesExW` (体験版 47d8)。
//!
//! 日本語の Windows (808 の PC、guest/widefont.ja-golden) の「ＭＳ ゴシック」: 文字集合ごとに一つの書体、DEFAULT_CHARSET は扱う
//! 七つの文字集合の順。OS/2 に無い中国語の文字集合 (0x86・0x88) も、頼んだ文字集合の書体が一つ来て、文字集合の名前だけが英語の
//! CHINESE_GB2312・CHINESE_BIG5 になる。止め方・答え・最後のエラーは A と同じ。測った文字集合と名前の組の他は断る。
//!
//! W の家族の列挙 `EnumFontFamiliesW` と `EnumFontsW` (CI の 1252 の Windows、guest/fontfamw.golden): 呼び戻しは (ENUMLOGFONTW、
//! NEWTEXTMETRICW (TrueType でなければ TEXTMETRICW)、FontType、lParam)。名前のある列挙と空の名前は二つの関数で同じで、名前 NULL は
//! EnumFontsW だけが、可変の書体 (Cascadia Code・Cascadia Mono) の形ごとの行も渡す。DC でないハンドルは ERROR_INVALID_HANDLE で 0。

use super::super::widths::is_no_dc;
use super::{FACE_ROOM, NOTHING, Table, WIDE_FAMILY_LISTS, WIDE_LISTS_932, FontWalk, name_matches, next};
use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::run::CodePage;
use crate::win::{Reply, WinError};
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::api::dc_ref_of;

const API: &str = "EnumFontFamiliesExW";
/// LOGFONTW の大きさ。
const LOGFONTW_LEN: usize = 92;

/// 測った W の列挙の一つの書体 (guest/widefont.ja-golden の一行)。
#[derive(Debug)]
pub(super) struct WideListed {
    /// FontType。
    pub(super) kind: u32,
    /// LOGFONTW の名前。
    pub(super) face: &'static [u16],
    /// 全体の名前 (elfFullName)。
    pub(super) full: &'static [u16],
    /// 形の名前 (elfStyle)。
    pub(super) style: &'static [u16],
    /// 文字集合の名前 (elfScript)。
    pub(super) script: &'static [u16],
    /// LOGFONTW の名前の前の 7 語。
    pub(super) font: [u32; 7],
    /// NEWTEXTMETRICEXW の 25 語。
    pub(super) metric: [u32; 25],
}

/// `ROOM` 単位の名前の欄。
///
/// # 契約
/// - 後: 名前の単位を前から置き、残りは 0。収まらない単位は落とす @kani(gdi_wide_name_field) @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[u16]) -> [u16; _])]
fn field<const ROOM: usize>(name: &[u16]) -> [u16; ROOM] {
    let mut units = [0; ROOM];
    for (slot, unit) in units.iter_mut().zip(name) {
        *slot = *unit;
    }
    units
}

/// ENUMLOGFONTW の 284 バイト: LOGFONTW の名前の前の 7 語と、名前・全体の名前・形の名前。
///
/// # 契約
/// - 後: 名前は各々の欄の NUL の後ろが 0 @test(sake::guests widefont_matches_japanese_windows) @test(sake::guests fontfamw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[u32; 7], (&[u16], &[u16], &[u16])) -> Vec<u8>)]
fn log_font_bytes(font: &[u32; 7], (face, full, style): (&[u16], &[u16], &[u16])) -> Vec<u8> {
    let mut bytes = le_bytes(font);
    let mut put = |units: &[u16]| bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    put(&field::<32>(face));
    put(&field::<64>(full));
    put(&field::<32>(style));
    bytes
}

impl WideListed {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTEXW の 348 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTW の名前の前の 7 語、名前、全体の名前、形の名前、文字集合の名前 (各々 NUL の後ろは 0) @test(sake::guests widefont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn enum_log_font(&self) -> Vec<u8> {
        let mut bytes = log_font_bytes(&self.font, (self.face, self.full, self.style));
        bytes.extend(field::<32>(self.script).iter().flat_map(|unit| unit.to_le_bytes()));
        bytes
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICEXW の 100 バイト)。
    ///
    /// # 契約
    /// - 後: 25 語 @test(sake::guests widefont_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn metrics(&self) -> Vec<u8> {
        self.metric.iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

/// 番号 `list` の列挙の `index` 番目の書体。
///
/// # 契約
/// - 拒む: 表に無い番号なら `None`
/// - 後: 表の書体 @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(usize, u16) -> Option<&WideListed>)]
pub(super) fn listed(list: usize, index: u16) -> Option<&'static WideListed> {
    WIDE_LISTS_932.get(list).and_then(|(_, _, rows)| rows.get(usize::from(index)))
}

/// 測った W の列挙の番号と書体の数。
///
/// # 契約
/// - 拒む: 932 でない画面、測っていない文字集合と名前の組なら `None`
/// - 後: 文字集合と名前の同じ列挙の番号と、その書体の数 @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(CodePage, u8, &[u16]) -> Option<(usize, u16)>)]
fn measured(page: CodePage, charset: u8, face: &[u16]) -> Option<(usize, u16)> {
    match page {
        CodePage::Japanese => {
            let same = |(known_charset, known_face, _): &(u8, &str, &[WideListed])| *known_charset == charset && known_face.encode_utf16().eq(face.iter().copied());
            let list = WIDE_LISTS_932.iter().position(same)?;
            let (_, _, rows) = WIDE_LISTS_932.get(list)?;
            Some((list, u16::try_from(rows.len()).ok()?))
        }
        CodePage::Western => None,
    }
}

/// # 契約
/// - 拒む: DC でないハンドル、読めない LOGFONTW、NUL の無い名前、測っていない文字集合と名前の組なら `End`
/// - 後: 測った組の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1)。最後のエラーは変えない @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_font_families_ex_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, font, proc_addr, data, _flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    dc_ref_of(ctx.dll(), API, dc)?;
    let Ok(bytes) = ctx.read_or_raise::<[u8; LOGFONTW_LEN]>(Va::new(font))? else {
        return Err(unsupported(API, Gdi32Case::UnreadableLogFont));
    };
    let charset = bytes.get(super::CHARSET_AT).copied().unwrap_or_default();
    let units: Vec<u16> = bytes.get(super::FACE_AT..).unwrap_or_default().as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let end = units.iter().position(|unit| *unit == 0).ok_or(unsupported(API, Gdi32Case::NameWithoutNul))?;
    let face = units.get(..end).unwrap_or_default();
    let (list, count) = measured(ctx.core().code_page, charset, face).ok_or(unsupported(API, Gdi32Case::UnmeasuredCharsetAndName))?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr, data), Table::Wide(list), 0..count);
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}

/// 測った W の家族の列挙の一つの書体 (guest/fontfamw.golden の一行)。
#[derive(Debug)]
pub(super) struct WideFamily {
    /// FontType。
    pub(super) kind: u32,
    /// 名前、全体の名前 (elfFullName)、形の名前 (elfStyle)。
    pub(super) names: [&'static str; 3],
    /// LOGFONTW の名前の前の 7 語。
    pub(super) font: [u32; 7],
    /// TrueType なら NEWTEXTMETRICW の 19 語、他は TEXTMETRICW の 15 語。
    pub(super) metric: &'static [u32],
}

impl WideFamily {
    /// 呼び戻しの 1 つ目の引数 (ENUMLOGFONTW の 284 バイト)。
    ///
    /// # 契約
    /// - 後: LOGFONTW の名前の前の 7 語、名前、全体の名前、形の名前 (各々 NUL の後ろは 0) @test(sake::guests fontfamw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn enum_log_font(&self) -> Vec<u8> {
        let [face, full, style] = self.names.map(|name| name.encode_utf16().collect::<Vec<u16>>());
        log_font_bytes(&self.font, (&face, &full, &style))
    }

    /// 呼び戻しの 2 つ目の引数 (NEWTEXTMETRICW の 76 バイトか TEXTMETRICW の 60 バイト)。
    ///
    /// # 契約
    /// - 後: 測った語 @test(sake::guests fontfamw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn metrics(&self) -> Vec<u8> {
        self.metric.iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

/// 測った W の家族の列挙の書体の番号の列 (渡す順)。`fonts` は EnumFontsW か。
///
/// # 契約
/// - 拒む: 1252 でないコードページ、測っていない名前なら `None`
/// - 後: 名前 (`None` は NULL) が大文字と小文字 (ASCII) を除いて同じ測った列挙の番号の列。NULL の他は二つの関数で同じ @test(sake::guests fontfamw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(CodePage, bool, Option<&[u8]>) -> Option<&[u16]>)]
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_font_families_w(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    walk_families(ctx, "EnumFontFamiliesW", false, args)
}

/// `EnumFontsW(DC, 書体の名前, 呼び戻し, lParam)`。
///
/// # 契約
/// - 拒む: [`walk_families`] の拒むもの
/// - 後: [`walk_families`] の列挙 @test(sake::guests fontfamw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_fonts_w(ctx: &mut Ctx<'_, '_, Gdi>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    walk_families(ctx, "EnumFontsW", true, args)
}

/// W の家族の列挙を `api` の名前で始める。`fonts` は EnumFontsW か。
///
/// # 契約
/// - 拒む: 読めないか 32 単位までに NUL の無い名前、測っていない名前かコードページなら `api` の `End`
/// - 後: DC でないハンドルは ERROR_INVALID_HANDLE で 0。他は測った名前の書体を順に呼び戻しへ渡す (呼び戻しが 0 なら 0、全て渡せば最後の答え、書体が無ければ呼ばずに 1) @test(sake::guests fontfamw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, bool, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn walk_families(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, fonts: bool, (dc, family, proc_addr, data): (u32, u32, u32, u32)) -> Result<Reply, End> {
    if is_no_dc(ctx.dll(), dc) {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let at = ctx.at();
    dc_ref_of(ctx.dll(), api, dc)?;
    let unmeasured = || unsupported(api, Gdi32Case::UnmeasuredCharsetAndName);
    let name = if family == 0 {
        None
    } else {
        let read = abi::read_wide(ctx.core().process, ctx.env(), Va::new(family), FACE_ROOM).or_unsupported(api, Gdi32Case::UnreadableName)?;
        let units = read.ok_or(unsupported(api, Gdi32Case::NameWithoutNul))?;
        // 測った名前は全て ASCII。
        let ascii = |unit: &u16| u8::try_from(*unit).ok().filter(u8::is_ascii);
        Some(units.units().iter().map(ascii).collect::<Option<Vec<u8>>>().ok_or_else(unmeasured)?)
    };
    let rows = measured_family(ctx.core().code_page, fonts, name.as_deref()).ok_or_else(unmeasured)?;
    let (gdi, core, _) = ctx.parts();
    let walk = FontWalk::begin(gdi, core.code_page, (proc_addr, data), Table::WideFamilies, rows.iter().copied());
    next(gdi, core.code_page, at.thread, walk, NOTHING)
}

#[cfg(kani)]
mod proofs;
