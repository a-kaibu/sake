//! コードページと地域が使えるか (kernel32 の `IsValidCodePage`・`IsValidLocale`) と、ファイルの関数が名前を読むコードページ (`AreFileApisANSI`)。
//!
//! Windows 実機 (guest/sysmisc.golden の codepage.*) で測った番号の答えを表にする。既定の名前 (CP_ACP 0・CP_OEMCP 1・
//! CP_MACCP 2・CP_THREAD_ACP 3) は FALSE、入れてあるコードページは TRUE、入れていない番号 (1200・1201・51932・
//! 65535・12345) は FALSE。どの答えでも最後のエラーは変えない。測っていない番号は止める。
//!
//! IsValidLocale も guest/sysmisc.golden の locale.* で測った LCID の表を引く。旗 0・LCID_INSTALLED (1)・LCID_SUPPORTED (2)
//! はどれも同じ答え (入れてある地域は TRUE、LOCALE_SYSTEM_DEFAULT 0x800・LOCALE_USER_DEFAULT 0x400・0・中立の言語 1 と 0x11・
//! 0x9999・並べ方 1 の 0x10411 は FALSE、並べ方 4 の 0x40411 と LOCALE_INVARIANT 0x7F は TRUE)、旗 3 はどの LCID も FALSE。
//! 最後のエラーは変えない。

#[cfg(kani)]
mod proofs;

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// コードページが使えるかの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "AreFileApisANSI", are_file_apis_ansi),
    api!(Kernel32, "IsValidCodePage", is_valid_code_page),
    api!(Kernel32, "IsValidLocale", is_valid_locale),
];

/// 測ったコードページの番号と、IsValidCodePage の答え (番号の小さい順)。
const MEASURED: [(u32, bool); 35] = [
    (0, false),
    (1, false),
    (2, false),
    (3, false),
    (37, true),
    (437, true),
    (850, true),
    (874, true),
    (932, true),
    (936, true),
    (949, true),
    (950, true),
    (1200, false),
    (1201, false),
    (1250, true),
    (1251, true),
    (1252, true),
    (1253, true),
    (1254, true),
    (1255, true),
    (1256, true),
    (1257, true),
    (1258, true),
    (1361, true),
    (10000, true),
    (12345, false),
    (20127, true),
    (20932, true),
    (28591, true),
    (50220, true),
    (51932, false),
    (54936, true),
    (65000, true),
    (65001, true),
    (65535, false),
];

/// コードページ `page` が使えるかの、測った答え。
///
/// # 契約
/// - 拒む: Windows で測っていない番号なら `None`
/// - 後: 測った番号なら guest/sysmisc.golden の答え @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(valid_code_page_table)
/// - 変える: なし
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<bool>)]
#[must_use]
pub fn measured_validity(page: u32) -> Option<bool> {
    MEASURED.iter().find(|(measured, _)| *measured == page).map(|(_, valid)| *valid)
}

/// # 契約
/// - 拒む: Windows で測っていない番号なら `End`
/// - 後: 測った答え (TRUE か FALSE)。最後のエラーは変えない @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn is_valid_code_page(_ctx: &mut Ctx<'_, '_, Kernel32>, (page,): (u32,)) -> Result<Reply, End> {
    match measured_validity(page) {
        Some(true) => Ok(Reply::Return(TRUE)),
        Some(false) => Ok(Reply::Return(FALSE)),
        None => Err(unsupported("IsValidCodePage", Kernel32Case::UnmeasuredCodePage)),
    }
}

/// 測った LCID と、旗 0・1・2 の IsValidLocale の答え (番号の小さい順)。
const MEASURED_LOCALES: [(u32, bool); 14] = [
    (0x0, false),
    (0x1, false),
    (0x11, false),
    (0x7f, true),
    (0x400, false),
    (0x407, true),
    (0x409, true),
    (0x411, true),
    (0x412, true),
    (0x800, false),
    (0x804, true),
    (0x9999, false),
    (0x10411, false),
    (0x40411, true),
];

/// LCID_INSTALLED | LCID_SUPPORTED (どの LCID も FALSE)。
const BOTH_FLAGS: u32 = 3;

/// 地域 `locale` と旗 `flags` の IsValidLocale の、測った答え。
///
/// # 契約
/// - 拒む: 測っていない LCID か、0・1・2・3 でない旗なら `None`
/// - 後: 旗 3 は偽、旗 0・1・2 は guest/sysmisc.golden の答え @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(valid_locale_table)
/// - 変える: なし
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<bool>)]
#[must_use]
pub fn measured_locale_validity(locale: u32, flags: u32) -> Option<bool> {
    let valid = MEASURED_LOCALES.iter().find(|(measured, _)| *measured == locale).map(|(_, valid)| *valid)?;
    match flags {
        0..=2 => Some(valid),
        BOTH_FLAGS => Some(false),
        _ => None,
    }
}

/// # 契約
/// - 拒む: Windows で測っていない LCID か旗なら `End`
/// - 後: 測った答え (TRUE か FALSE)。最後のエラーは変えない @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn is_valid_locale(_ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags): (u32, u32)) -> Result<Reply, End> {
    match measured_locale_validity(locale, flags) {
        Some(true) => Ok(Reply::Return(TRUE)),
        Some(false) => Ok(Reply::Return(FALSE)),
        None => Err(unsupported("IsValidLocale", Kernel32Case::UnmeasuredLocaleValidity)),
    }
}

/// `AreFileApisANSI()`: ファイルの関数の A 版が ANSI コードページで名前を読むか。sake は SetFileApisToOEM を持たないので
/// いつも ANSI。
///
/// # 契約
/// - 拒む: なし
/// - 後: TRUE。最後のエラーは変えない (guest/sysmisc.golden の fileapis.ansi) @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn are_file_apis_ansi(_ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(file_names_are_ansi()))
}

/// AreFileApisANSI の答え。
///
/// # 契約
/// - 後: いつも TRUE @kani(file_names_stay_ansi) @test(sake::guests sysmisc::the_default_host_matches_windows)
#[flux_rs::sig(fn() -> u32{v: v == 1})]
const fn file_names_are_ansi() -> u32 {
    TRUE
}
