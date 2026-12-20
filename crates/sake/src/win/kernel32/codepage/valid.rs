//! コードページが使えるか (kernel32 の `IsValidCodePage`)。
//!
//! Windows 実機 (guest/sysmisc.golden の codepage.*) で測った番号の答えを表にする。既定の名前 (CP_ACP 0・CP_OEMCP 1・
//! CP_MACCP 2・CP_THREAD_ACP 3) は FALSE、入れてあるコードページは TRUE、入れていない番号 (1200・1201・51932・
//! 65535・12345) は FALSE。どの答えでも最後のエラーは変えない。測っていない番号は止める。

#[cfg(kani)]
mod proofs;

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// コードページが使えるかの関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "IsValidCodePage", is_valid_code_page),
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
