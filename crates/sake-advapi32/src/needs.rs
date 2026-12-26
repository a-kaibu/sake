//! advapi32 が他の DLL とプロセス全体に頼むこと。advapi32 の処理の関数が自分の状態 ([`super::Advapi32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::win::ctx::Ctx;

use super::Advapi32;

/// 既定の ANSI コードページのバイト `bytes` の文字 (A 版の関数の文字列)。
///
/// # 契約
/// - 拒む: 変換できなければ `None`
/// - 後: MultiByteToWideChar(CP_ACP, 0) と同じ単位の並び @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (変換するだけ)
pub(super) fn wide(ctx: &Ctx<'_, '_, Advapi32>, bytes: &[u8]) -> Option<Vec<u16>> {
    sake::win::kernel32::codepage::wide(bytes, ctx.core().code_page)
}
