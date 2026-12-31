//! 所を書いていない名前を探すディレクトリ。

use sake_core::end::Broken;
use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::names::NamePage;
use sake_num::{Absent, OrAbsent as _};
use sake_text::Wtf8;
use sake_winapi::step::Halt;

use super::SearchPaths;
use crate::directories::Directories;
use crate::path::{PathError, resolve};

/// 探すディレクトリの道筋を読めないときの止め方。
fn refused_dir(error: PathError) -> Halt {
    match error {
        PathError::Guest(_) => Halt::Refused(Kernel32Case::UnreadableSearchDirectory.into()),
        PathError::Unsupported(case) => Halt::Refused(case.into()),
    }
}

/// 所を書いていない名前を探すディレクトリ (実行ファイルと、`SearchPathA` の既定の並び)。
///
/// # 契約
/// - 拒む: 実行ファイルか `PATH` のディレクトリの名前を読めない
/// - 後: 親の実行ファイルのディレクトリ・現在のディレクトリ・`C:\Windows\SYSTEM32`・`C:\Windows\System`・`C:\Windows`・
///   `PATH` の空でない各ディレクトリ @test(names_are_found_in_the_standard_places) @test(sake::guests mmioname::the_default_host_matches_windows)
///
/// # Errors
/// 読めないディレクトリの名前。
pub fn standard_dirs(state: &dyn SearchPaths) -> Result<Vec<HostPath>, Halt> {
    let page = NamePage::ansi(state.code_page());
    let exe = resolve(state.exe_path(), page, &HostPath::new(Vec::new())).map_err(refused_dir)?;
    let exe_dir = HostPath::new(exe.parts().split_last().map(|(_, parents)| parents.to_vec()).absent_with(Absent::Empty, Vec::new));
    let mut dirs = vec![exe_dir, state.current_dir().clone()];
    dirs.extend(system_dirs(state)?);
    Ok(dirs)
}

/// システムのディレクトリと `PATH` のディレクトリ (32 ビットのシステム、16 ビットのシステム、Windows、`PATH` の順)。
///
/// # 契約
/// - 拒む: 道筋にできない `PATH` の項目
/// - 後: ディレクトリの列 @test(names_are_found_in_the_standard_places) @test(sake::guests childproc::the_default_host_matches_windows)
///
/// # Errors
/// 道筋にできない `PATH` の項目と、環境変数の表の誤り。
pub fn system_dirs(state: &(impl Directories + ?Sized)) -> Result<Vec<HostPath>, Halt> {
    let page = NamePage::ansi(state.code_page());
    let root = HostPath::new(Vec::new());
    let windows = |parts: &[&str]| HostPath::new(parts.iter().map(|&part| Wtf8::from(part)).collect());
    let mut dirs = vec![windows(&["Windows", "SYSTEM32"]), windows(&["Windows", "System"]), windows(&["Windows"])];
    let path = state.environment().value(b"PATH", state.code_page()).map_err(|what| Halt::Broken(Broken::State(what)))?;
    for dir in path.absent_default(Absent::Omitted).split(|&byte| byte == b';') {
        if dir.is_empty() {
            continue;
        }
        let mut text = dir.to_vec();
        if !text.ends_with(b"\\") {
            text.push(b'\\');
        }
        dirs.push(resolve(&text, page, &root).map_err(refused_dir)?);
    }
    Ok(dirs)
}
