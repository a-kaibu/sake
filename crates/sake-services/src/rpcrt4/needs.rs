//! rpcrt4 が他の DLL に頼むこと。rpcrt4 の処理の関数が自分の状態 ([`super::Rpcrt4`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage;
pub(super) use sake_ole32_core::guid::{PLAIN_LEN, equality, plain_id, plain_text};

use super::Rpcrt4;

/// 次の版 4 の GUID (ole32 の CoCreateGuid と同じ列)。
///
/// # 契約
/// - 後: まだ渡していない GUID @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>) -> [u8; 16])]
pub(super) fn next_guid(ctx: &mut Ctx<'_, '_, Rpcrt4>) -> [u8; 16] {
    let (win, _) = ctx.whole();
    win.next_guid()
}

/// 既定のコードページのバイト `bytes` の、W の文字列。
///
/// # 契約
/// - 拒む: 文字にならないバイトがあれば `None`
/// - 後: 文字ごとの単位 @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
pub(super) fn widened(ctx: &Ctx<'_, '_, Rpcrt4>, bytes: &[u8]) -> Option<Vec<u16>> {
    codepage::wide(bytes, ctx.core().code_page)
}
