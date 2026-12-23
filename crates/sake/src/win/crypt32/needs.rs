//! crypt32 が他の DLL とプロセス全体に頼むこと。crypt32 の処理の関数が自分の状態 ([`super::Crypt32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Crypt32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::codepage;

use super::Crypt32;

/// W の文字列 `units` の、既定のコードページのバイト。
///
/// # 契約
/// - 拒む: コードページに無い文字があれば `api` の `Unsupported`
/// - 後: 文字ごとのバイト @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Crypt32>, &str, &[u16]) -> Result<Vec<u8>, End>)]
pub(super) fn narrowed(ctx: &Ctx<'_, '_, Crypt32>, api: &'static str, units: &[u16]) -> Result<Vec<u8>, End> {
    codepage::ansi(units, ctx.core().code_page).ok_or(unsupported(api, Crypt32Case::TextOutsideCodePage))
}

/// 既定のコードページのバイト `bytes` の、W の文字列。
///
/// # 契約
/// - 拒む: 文字にならないバイトがあれば `api` の `Unsupported`
/// - 後: 文字ごとの単位 @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Crypt32>, &str, &[u8]) -> Result<Vec<u16>, End>)]
pub(super) fn widened(ctx: &Ctx<'_, '_, Crypt32>, api: &'static str, bytes: &[u8]) -> Result<Vec<u16>, End> {
    codepage::wide(bytes, ctx.core().code_page).ok_or(unsupported(api, Crypt32Case::BytesOutsideCodePage))
}
