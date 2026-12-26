//! crypt32 が他の DLL とプロセス全体に頼むこと。crypt32 の処理の関数が自分の状態 ([`super::Crypt32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::end::End;
use sake::win::api::unsupported;
use crate::crypt32::cases::Crypt32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::folders::{Chars, Named};
use sake::win::kernel32::codepage;

use super::Crypt32;

/// W の文字列 `units` の、既定のコードページのバイト。
///
/// # 契約
/// - 拒む: コードページに無い文字があれば `api` の `Unsupported`
/// - 後: 文字ごとのバイト @test(sake::guests cryptdec::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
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
pub(super) fn widened(ctx: &Ctx<'_, '_, Crypt32>, api: &'static str, bytes: &[u8]) -> Result<Vec<u16>, End> {
    codepage::wide(bytes, ctx.core().code_page).ok_or(unsupported(api, Crypt32Case::BytesOutsideCodePage))
}

/// 名前の引数 `name` (`chars` の文字) を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋。誤りのある名前は `Fail`、読めなければ access violation の `Raise` @test(sake::guests sigquery::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる (ゲストのメモリは読むだけ)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &str, u32, Chars) -> Result<Named, End>)]
pub(super) fn read_path(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, name: u32, chars: Chars) -> Result<Named, End> {
    sake::win::kernel32::folders::read_path_in(&mut ctx.base(), api, name, chars)
}
