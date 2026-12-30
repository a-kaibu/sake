//! ディレクトリを作る・消す関数とファイルを消す関数 (kernel32 の `CreateDirectoryA`・`RemoveDirectoryA`・
//! `DeleteFileA`) と、現在のディレクトリを移る `SetCurrentDirectoryA`。
//!
//! 名前は `CreateFileA` と同じく [`crate::win::kernel32::path::resolve`] で記憶域の道筋にし、変更は記憶域
//! ([`crate::host::Storage::change`]) に任せる。記憶域の失敗を Windows のエラーへ写す表は関数ごとに違う
//! (guest/folders.golden)。

pub mod tree;

#[cfg(test)]
mod tests;

pub use sake_kernel32_core::files::chars::Chars;
use sake::end::End;
use sake::host::{FoldedPath, Change, HostPath};
use sake::win::ctx::Ctx;
use sake::win::portable::SecurityIn;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::changing::changing as changing_view;
use sake::win::step;
use sake_winfiles::changing::{self, create_directory_a, create_directory_w, delete_file_a, delete_file_w, remove_directory_a, remove_directory_w};
use sake_winfiles::changing::current::{set_current_directory_a, set_current_directory_w};
use sake::win::cases::Kernel32Case;
use sake::win::{Env, Reply, Windows, abi, access_violation, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, At, api, unsupported};
use sake::win::error::WinError;
use crate::names::name_page;
use sake::win::kernel32::path::{Ending, MAX_PATH_CHARS, PathError, decode, ending_of, resolve_ending};
use crate::path::resolve_wide;
use kome::ProcessId;
use sake::guest::Va;
use sake::text::Wide;
use sake::svc::attributes;
pub(crate) use sake_winfiles::info::layout::{directory_bits, file_bits};

/// ディレクトリとファイルを作る・消す関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "CreateDirectoryA", pure(changing_view) create_directory_a),
    api!(Kernel32, "CreateDirectoryW", pure(changing_view) create_directory_w),
    api!(Kernel32, "RemoveDirectoryA", pure(changing_view) remove_directory_a),
    api!(Kernel32, "RemoveDirectoryW", pure(changing_view) remove_directory_w),
    api!(Kernel32, "DeleteFileA", pure(changing_view) delete_file_a),
    api!(Kernel32, "DeleteFileW", pure(changing_view) delete_file_w),
    api!(Kernel32, "SetCurrentDirectoryA", pure(changing_view) set_current_directory_a),
    api!(Kernel32, "SetCurrentDirectoryW", pure(changing_view) set_current_directory_w),
];

/// ディレクトリの属性。
pub(crate) const FILE_ATTRIBUTE_DIRECTORY: u32 = attributes::DIRECTORY;

/// 根 (C:\) の属性: 隠し・システム・ディレクトリ (guest/widefiles.golden の attr.root・attr.root_a)。
pub(super) const ROOT_ATTRIBUTES: u32 = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_DIRECTORY;

/// FILE_ATTRIBUTE_HIDDEN。
const FILE_ATTRIBUTE_HIDDEN: u32 = attributes::HIDDEN;

/// FILE_ATTRIBUTE_SYSTEM。
const FILE_ATTRIBUTE_SYSTEM: u32 = attributes::SYSTEM;

/// 属性を得られなかった。
pub(crate) const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

/// ゲストの名前を読んで記憶域の道筋にした結果。
pub enum Named {
    /// 記憶域の根からの道筋。
    Path(HostPath),
    /// ゲストへ返すエラー。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` を読み、記憶域の道筋にする。
///
/// # 契約
/// - 拒む: `read_path_ending` の拒むもの
/// - 後: `read_path_ending` の道筋 (終わり方は捨てる) @test(sake::guests widefiles::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Named, End>)]
pub fn read_path_in(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Named, End> {
    Ok(read_path_ending(ctx, api, name, chars)?.0)
}

/// 読んで解釈した名前。
pub(super) enum Spelled {
    /// `resolve` の答え (道筋と名前の終わり方か、道筋を作れなかった理由)。
    Name(Result<(HostPath, Ending), PathError>),
    /// 読めなかったときの、呼び出し元のスレッドの access violation。
    Raise(Reply),
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` を読んで解釈する。
///
/// # 契約
/// - 拒む: NULL の名前、MAX_PATH を超える名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: `resolve` の答えと、名前 (文字にしたもの) の終わり方。読めなければ `Raise` @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Spelled, End>)]
pub(super) fn spelled(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Spelled, End> {
    let at = ctx.at();
    Ok(match chars {
        Chars::Ansi => match read_name(ctx.process(), ctx.env(), at, api, name)? {
            Ok(text) => Spelled::Name(resolve_ending(&text, name_page(ctx), &ctx.dll().current_dir)),
            Err(reply) => Spelled::Raise(reply),
        },
        Chars::Wide => match read_name_units(ctx, api, name)? {
            Ok(text) => Spelled::Name(resolve_wide(&text, &ctx.dll().current_dir).map(|path| (path, ending_of(text.units())))),
            Err(reply) => Spelled::Raise(reply),
        },
    })
}

/// 解釈した名前 `path` の終わり方 (根には名前の部分が無いので、区切りで終わっても名前の終わり)。
///
/// # 契約
/// - 後: 部分があれば `ending`、根なら `Name` @test(sake::guests fileattr::the_default_host_matches_windows)
pub(super) fn part_ending(path: &HostPath, ending: Ending) -> Ending {
    if path.parts().is_empty() { Ending::Name } else { ending }
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` を読み、記憶域の道筋と名前の終わり方にする。
///
/// # 契約
/// - 拒む: [`spelled`] の拒むもの、`resolve` の扱わない道筋なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 道筋と、名前 (文字にしたもの) が名前の部分の後の区切りで終わるか。`resolve` の拒む名前はそのエラーの `Fail`、読めなければ呼び出し元のスレッドの access violation の `Raise` @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<(Named, Ending), End>)]
pub(crate) fn read_path_ending(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<(Named, Ending), End> {
    match spelled(ctx, api, name, chars)? {
        Spelled::Name(Ok((path, ending))) => {
            let ending = part_ending(&path, ending);
            Ok((Named::Path(path), ending))
        }
        Spelled::Name(Err(PathError::Guest(error))) => Ok((Named::Fail(error), Ending::Name)),
        Spelled::Name(Err(PathError::Unsupported(case))) => Err(unsupported(api, case)),
        Spelled::Raise(reply) => Ok((Named::Raise(reply), Ending::Name)),
    }
}

/// ANSI 版のファイルの関数 `api` の名前の引数 `name` のバイト (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: NULL の名前、MAX_PATH を超える名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前のバイト。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests folders::the_default_host_matches_windows)
/// - 失敗: 変えうる env — kome の失敗
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub fn read_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    // 名前の変換は呼び出し元のスレッドの中で行うので、読めなければ例外になる。
    abi::read_name(process, env, Va::new(name), MAX_PATH_CHARS, unsupported(api, Kernel32Case::NameOverMaxPath)).or_raise(at)
}

/// W 版のファイルの関数 `api` の名前の引数 `name` の単位 (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: NULL の名前、MAX_PATH を超える名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前の単位。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kome の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Result<Wide, Reply>, End>)]
pub fn read_name_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Result<Wide, Reply>, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    let eip = ctx.at().eip;
    match abi::read_wide(ctx.process(), ctx.env(), Va::new(name), MAX_PATH_CHARS.saturating_add(1)).or_fault()? {
        Ok(Some(text)) => Ok(Ok(text)),
        Ok(None) => Err(unsupported(api, Kernel32Case::NameOverMaxPath)),
        Err(fault) => Ok(Err(Reply::Raise(access_violation(eip, fault)))),
    }
}

/// A 版か W 版の関数 `api` の名前の引数 `name` を、UTF-16 の文字にして読む (ドライブの名前のように、道筋にする前の綴りで決まる関数)。
///
/// # 契約
/// - 拒む: NULL の名前、MAX_PATH を超える名前、[`decode`] の扱わない名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前の単位 (A 版は受け取る名前のコードページ [`name_page`] から [`decode`] したもの)。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Result<Wide, Reply>, End>)]
pub fn read_text(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Result<Wide, Reply>, End> {
    if chars == Chars::Wide {
        return read_name_units(ctx, api, name);
    }
    let at = ctx.at();
    let text = match read_name(ctx.process(), ctx.env(), at, api, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(Err(reply)),
    };
    match decode(&text, name_page(ctx)) {
        Ok(units) => Ok(Ok(Wide::new(units))),
        Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
        Err(PathError::Guest(_)) => Err(state("名前を文字にする変換がゲストのエラーを返した")),
    }
}

/// 名前 `name` の道筋を `change` で変える ([`changing::change_name`])。
///
/// # Errors
/// [`changing::change_name`] の拒むもの。
pub fn change(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars, change: Change) -> Result<Reply, End> {
    let outcome = changing::change_name(changing_view(ctx), Va::new(name), chars, change);
    step::concluded(ctx, api, outcome)
}

/// 道筋 `path` を `change` で変える ([`changing::change_path`])。
///
/// # Errors
/// [`changing::change_path`] の拒むもの。
pub fn change_path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: HostPath, change: Change) -> Result<Reply, End> {
    let outcome = changing::change_path(changing_view(ctx), &path, change);
    step::concluded(ctx, api, outcome)
}

/// 道筋 `path` のファイルが記憶域から消えたことを伝える ([`changing::file_removed`])。
///
/// # Errors
/// 合図を送れない。
pub fn file_removed(ctx: &mut Ctx<'_, '_, Kernel32>, path: &FoldedPath, now: u64) -> Result<(), End> {
    changing::file_removed(changing_view(ctx), path, now).map_err(|halt| step::ended("DeleteFile", halt))
}

/// 一覧の DLL のうち、システムのディレクトリでなく `C:\Windows` にあるもの (TWAIN のデータソースの管理者)。
const IN_WINDOWS: &str = "twain_32.dll";

/// 道筋 `path` が、Windows 実機のシステムのディレクトリに在る DLL ([`Windows::present_dll`]) か。
///
/// # 契約
/// - 後: `C:\Windows\System32` か `C:\Windows\SysWOW64` のすぐ下の、[`IN_WINDOWS`] でない一覧の名前か、`C:\Windows` のすぐ下の [`IN_WINDOWS`] なら真 (どれも大文字と小文字を区別しない) @test(sake::guests searchpath::the_default_host_matches_windows) @test(system_dlls_live_in_their_directories)
pub fn is_system_dll(path: &HostPath) -> bool {
    let Some(parts) = path.parts().iter().map(|part| part.as_str().map(str::to_ascii_lowercase)).collect::<Option<Vec<String>>>() else { return false };
    match parts.iter().map(String::as_str).collect::<Vec<&str>>().as_slice() {
        ["windows", file] => *file == IN_WINDOWS,
        ["windows", "system32" | "syswow64", file] => *file != IN_WINDOWS && Windows::present_dll(file),
        _ => false,
    }
}

/// ディレクトリかスレッドを作る関数のセキュリティ属性を確かめる ([`sake_winfiles::changing::rules::plain_security`])。
///
/// # Errors
/// 記述子のある属性と、読めない属性。
pub(crate) fn plain_security(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: SecurityIn) -> Result<(), End> {
    let process = ctx.process();
    sake_winfiles::changing::rules::plain_security(sake::win::step::Guest::new(ctx.env(), process), security).map_err(|halt| step::ended(api, halt))
}
