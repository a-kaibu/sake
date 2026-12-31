//! 実行ファイルを探すディレクトリ。

use sake::end::End;
use sake::host::HostPath;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::search_paths;

/// 名前 `name` を探すディレクトリ (区切りかドライブのある名前は現在のディレクトリだけ)。
pub(super) fn search_dirs(ctx: &Ctx<'_, '_, Kernel32>, name: &[u8]) -> Result<Vec<HostPath>, End> {
    if name.iter().any(|&byte| byte == b'\\' || byte == b'/' || byte == b':') {
        return Ok(vec![ctx.dll().current_dir.clone()]);
    }
    standard_dirs(ctx, "CreateProcessA")
}

/// 関数 `api` が、所を書いていない名前を探すディレクトリ (実行ファイルと、`SearchPathA` の既定の並び)。
///
/// # 契約
/// - 拒む: [`search_paths::standard_dirs`] の拒むものは `api` の誤り
/// - 後: [`search_paths::standard_dirs`] の列 @test(sake::guests mmioname::the_default_host_matches_windows)
pub fn standard_dirs(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<HostPath>, End> {
    search_paths::standard_dirs(ctx).map_err(|halt| sake::win::step::ended(api, halt))
}

/// システムのディレクトリと `PATH` のディレクトリ (32 ビットのシステム、16 ビットのシステム、Windows、`PATH` の順)。
///
/// # 契約
/// - 拒む: [`search_paths::system_dirs`] の拒むものは `api` の誤り
/// - 後: ディレクトリの列 @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests shellrun::the_default_host_matches_windows)
pub fn system_dirs(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<HostPath>, End> {
    search_paths::system_dirs(ctx).map_err(|halt| sake::win::step::ended(api, halt))
}
