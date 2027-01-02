//! 読み込んだモジュールを名前から引く (kernel32 の `GetModuleHandleA`・`GetModuleHandleW`・`GetModuleHandleExW`)。
//!
//! 名前は大文字と小文字を区別せずに、読み込んだモジュール (実行ファイルと、ゲストの中で動く DLL) のファイルの名前と比べる。拡張子の無い
//! 名前には ".dll" を足し、終わりの "." は拡張子が無い印として外す。見つからなければ NULL と ERROR_MOD_NOT_FOUND (guest/modules.golden)。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::names::module_stem;
use sake_kernel32_core::modules::names::{Folded, folded};
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Hinstance};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::known::{absent, known};
use crate::loading::{Loading, plain, read_name, refused};
use crate::spelling::with_extension;

pub mod ex;
pub mod procs;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 名前が、これ以上たどらずに一つのファイルを指す完全な名前か: `C:\` で始まり、区切りは `\` だけで、空・`.`・`..` の部分も
/// `.` か空白で終わるディレクトリも無く、システムのディレクトリ (`C:\Windows`) の外にある。
fn settled_path(name: &str) -> bool {
    let mut parts = name.split('\\');
    let drive = parts.next().absent_default(Absent::Empty);
    let rest: Vec<&str> = parts.collect();
    let Some((file, dirs)) = rest.split_last() else { return false };
    drive.eq_ignore_ascii_case("C:")
        && !name.contains('/')
        && !file.trim_end_matches('.').is_empty()
        && dirs.iter().all(|dir| !dir.is_empty() && !dir.ends_with(['.', ' ']))
        && !rest.first().is_some_and(|first| first.eq_ignore_ascii_case("Windows"))
}

/// 完全な名前 `path` の、実行ファイルか読み込んだゲストの DLL の基底。大文字と小文字は区別しない。
fn module_at(loads: &dyn Loading, path: &str) -> Option<Hinstance> {
    let exe = loads.exe();
    if exe.path.eq_ignore_ascii_case(path) { Some(exe.base) } else { loads.placed_path(path) }
}

/// 名前 `name` の読み込んだモジュールの基底。読み込んでいなければ `None`。
///
/// # Errors
///
/// [`settled_path`] でないパスを含む名前と、読み込まれているかを決められない DLL の名前は扱わない。表の DLL のページを置けなければ止まる。
pub fn module_named(loads: &mut dyn Loading, name: &str) -> Result<Option<Hinstance>, Halt> {
    if name.contains(['\\', '/']) {
        return if settled_path(name) { Ok(module_at(loads, &with_extension(name))) } else { Err(refused(Kernel32Case::NameWithPath)) };
    }
    let mut space = Folded::new();
    let wanted = folded(name, &mut space);
    if let Some(loaded) = loads.placed(&wanted) {
        return Ok(Some(Hinstance(loaded.base)));
    }
    let stem = module_stem(&wanted);
    if loads.ledger().class_dll_runtime(stem) {
        return Err(refused(Kernel32Case::ClassDllCompanionLookup));
    }
    let exe = loads.exe();
    if exe.file.eq_ignore_ascii_case(&wanted) {
        return Ok(Some(exe.base));
    }
    let beside = loads.beside_exe(&wanted);
    let loaded = loads.ledger().loaded(stem);
    // 他の DLL や動作と一緒に読み込まれた DLL (guest/procmods.golden の user32 の後の gdi32 など)。
    // C のランタイム (msvcrt.dll など) は、Windows では実行ファイルと同じ所でなく OS のディレクトリのものが一緒に読み込まれる。
    if (loads.runtime(&wanted) || !beside) && !loaded && loads.ledger().after(loads.deeds()).companion(stem) {
        return companion(loads, stem).map(Some);
    }
    if beside {
        return Ok(None);
    }
    // 読み込んだ後に全て放した表の DLL は、読み込んでいない。
    if loads.ledger().known(stem) {
        return if loaded { loads.page(stem).map(Some) } else { Ok(None) };
    }
    // 読み込んでいない DLL は、読み込んだ表の DLL が測った組だけか、読み込まれている DLL の集まりが分かれば無い
    // (guest/loadexw.golden の start.user32.dll、guest/procmods.golden の start など)。
    let case = if loads.served(stem) { Kernel32Case::UnloadedBuiltinDll } else { Kernel32Case::BuiltinDllName };
    let listed = loads.served(stem) || (known(&wanted) && !loads.runtime(&wanted));
    if listed && !loads.ledger().unloaded_is_absent(stem) && !loads.present_known() {
        return Err(refused(case));
    }
    if !listed && absent(&wanted).is_none() && loads.ledger().class_dll_may_load(stem) {
        return Err(refused(Kernel32Case::ClassDllCompanionLookup));
    }
    Ok(None)
}

/// 一緒に読み込まれた DLL `stem` のハンドル: ゲストの DLL ならその基底、他は表の DLL のページ。
fn companion(loads: &mut dyn Loading, stem: &str) -> Result<Hinstance, Halt> {
    match loads.placed_stem(stem) {
        Some(base) => Ok(base),
        None => loads.page(stem),
    }
}

/// `GetModuleHandleA(名前)`。NULL は実行ファイル。
///
/// # Errors
///
/// 名前に触れられなければ [`Halt::Fault`]。[`module_named`] の拒む名前は扱わない。
pub fn get_module_handle_a(loads: &mut dyn Loading, (name,): (Va,)) -> Result<Answer, Halt> {
    module_handle(loads, name, Encoding::Ansi)
}

/// `GetModuleHandleW(名前)`。NULL は実行ファイル。
///
/// # Errors
///
/// 名前に触れられなければ [`Halt::Fault`]。[`module_named`] の拒む名前は扱わない。
pub fn get_module_handle_w(loads: &mut dyn Loading, (name,): (Va,)) -> Result<Answer, Halt> {
    module_handle(loads, name, Encoding::Wide)
}

/// `GetModuleHandle` の A か W。
fn module_handle(loads: &mut dyn Loading, name: Va, chars: Encoding) -> Result<Answer, Halt> {
    if name.get() == 0 {
        return Ok(Answer::new(loads.exe().base.0));
    }
    let text = read_name(loads, name, chars)?;
    Ok(match module_named(loads, plain(&text)?)? {
        Some(base) => Answer::new(base.0),
        None => Answer::fail(WinError::MOD_NOT_FOUND, 0),
    })
}

/// LOAD_LIBRARY_SEARCH_APPLICATION_DIR
const SEARCH_APPLICATION_DIR: u32 = 0x200;

/// LOAD_LIBRARY_SEARCH_USER_DIRS
const SEARCH_USER_DIRS: u32 = 0x400;

/// LOAD_LIBRARY_SEARCH_SYSTEM32
const SEARCH_SYSTEM32: u32 = 0x800;

/// LOAD_LIBRARY_SEARCH_DEFAULT_DIRS (実行ファイルと同じ所・System32・足した所)
const SEARCH_DEFAULT_DIRS: u32 = 0x1000;

/// LOAD_LIBRARY_SAFE_CURRENT_DIRS (Windows 実機は受け付ける。guest/x64shell.golden)。
const SEARCH_SAFE_CURRENT_DIRS: u32 = 0x2000;

/// `SetDefaultDllDirectories(旗)`: 名前だけの読み込みで DLL を探す所を変える。APPLICATION_DIR も DEFAULT_DIRS も無ければ、実行ファイルと
/// 同じ所を探さない。0 と知らない旗は 0 と ERROR_INVALID_PARAMETER。
///
/// # Errors
///
/// 止まらない。
pub fn set_default_dll_directories(loads: &mut dyn Loading, (Flags(flags),): (Flags,)) -> Result<Answer, Halt> {
    let all = SEARCH_APPLICATION_DIR | SEARCH_USER_DIRS | SEARCH_SYSTEM32 | SEARCH_DEFAULT_DIRS | SEARCH_SAFE_CURRENT_DIRS;
    if flags == 0 || flags & !all != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    loads.search_exe_dir(flags & (SEARCH_APPLICATION_DIR | SEARCH_DEFAULT_DIRS) != 0);
    Ok(Answer::new(1))
}

/// `DisableThreadLibraryCalls(モジュール)`: ゲストの DLL に、以後スレッドの初めと終わりを知らせない。実行ファイルと読み込んだ表の DLL は
/// 何も変えずに TRUE、他は FALSE と ERROR_MOD_NOT_FOUND (guest/sysmisc.golden の threadcalls.*)。
///
/// # Errors
///
/// TLS の関数を持つ実行ファイルは、その知らせが止まるかを Windows で測っていないので扱わない。
pub fn disable_thread_library_calls(loads: &mut dyn Loading, (module,): (Hinstance,)) -> Result<Answer, Halt> {
    let exe = loads.exe();
    if module == exe.base {
        return if exe.notices { Err(refused(Kernel32Case::ExeWithTlsCallbacks)) } else { Ok(Answer::new(1)) };
    }
    if loads.placed_at(module).is_some() {
        loads.silence(module)?;
        return Ok(Answer::new(1));
    }
    let ledger = loads.ledger();
    let there = ledger.named(module).is_some_and(|stem| ledger.after(loads.deeds()).has(stem));
    Ok(if there { Answer::new(1) } else { Answer::fail(WinError::MOD_NOT_FOUND, 0) })
}
