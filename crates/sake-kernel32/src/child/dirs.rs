//! 実行ファイルを探すディレクトリ。

use sake::end::End;
use sake::host::HostPath;
use sake::text::Wtf8;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::names::NamePage;
use sake::win::kernel32::path::{PathError, resolve};
use sake_num::{Absent, OrAbsent as _};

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
/// - 拒む: 実行ファイルか `PATH` のディレクトリの名前を読めなければ `api` の `Unsupported`
/// - 後: 親の実行ファイルのディレクトリ・現在のディレクトリ・`C:\Windows\SYSTEM32`・`C:\Windows\System`・`C:\Windows`・
///   `PATH` の空でない各ディレクトリ @test(sake::guests mmioname::the_default_host_matches_windows)
pub fn standard_dirs(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<HostPath>, End> {
    let current = ctx.dll().current_dir.clone();
    let page = NamePage::ansi(ctx.core().code_page);
    let exe = resolve(&ctx.dll().process_text.exe_ansi, page, &HostPath::new(Vec::new())).map_err(|error| refused_dir(api, error))?;
    let exe_dir = HostPath::new(exe.parts().split_last().map(|(_, parents)| parents.to_vec()).absent_with(Absent::Empty, Vec::new));
    let mut dirs = vec![exe_dir, current];
    dirs.extend(system_dirs(ctx, api)?);
    Ok(dirs)
}

/// 探すディレクトリの道筋を読めないときの止め方。
fn refused_dir(api: &'static str, error: PathError) -> End {
    match error {
        PathError::Guest(_) => unsupported(api, Kernel32Case::UnreadableSearchDirectory),
        PathError::Unsupported(case) => unsupported(api, case),
    }
}

/// システムのディレクトリと `PATH` のディレクトリ (32 ビットのシステム、16 ビットのシステム、Windows、`PATH` の順)。
///
/// # 契約
/// - 拒む: 道筋にできない `PATH` の項目は `api` の `Unsupported`
/// - 後: ディレクトリの列 @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests shellrun::the_default_host_matches_windows)
pub fn system_dirs(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<HostPath>, End> {
    let page = NamePage::ansi(ctx.core().code_page);
    let root = HostPath::new(Vec::new());
    let windows = |parts: &[&str]| HostPath::new(parts.iter().map(|&part| Wtf8::from(part)).collect());
    let mut dirs = vec![windows(&["Windows", "SYSTEM32"]), windows(&["Windows", "System"]), windows(&["Windows"])];
    if let Some(path) = ctx.dll().environment.value(b"PATH", ctx.core().code_page).map_err(sake::win::state)? {
        for dir in path.split(|&byte| byte == b';') {
            if dir.is_empty() {
                continue;
            }
            let mut text = dir.to_vec();
            if !text.ends_with(b"\\") {
                text.push(b'\\');
            }
            dirs.push(resolve(&text, page, &root).map_err(|error| refused_dir(api, error))?);
        }
    }
    Ok(dirs)
}
