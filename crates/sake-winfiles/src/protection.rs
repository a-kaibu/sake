//! システムのファイルの保護の問い (sfc の `SfcIsFileProtected`)。
//!
//! 全て Windows 実機 (guest/instcalls.golden) で測った:
//! - LoadLibraryA("sfc.dll") は最後のエラーを変えない。
//! - C:\Windows の外の名前と、C:\Windows\System32 に無い DLL の名前は、ファイルが在っても無くても FALSE と ERROR_ACCESS_DENIED。
//! - C:\Windows\System32\kernel32.dll は TRUE で、最後のエラーを 0 にする。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_host::HostPath;
use sake_kernel32_core::files::chars::Chars;
use sake_text::Wtf8;
use sake_winapi::args::{Reserved, TextIn, Wide};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use crate::directories::Directories;
use crate::path::reading::read_path;

sake_core::cases! {
    /// sfc の、扱わない使い方。
    SfcCase {
        InvalidProtectedName = "誤りのある名前の SfcIsFileProtected",
        RemoteServer = "NULL でない RPC のハンドル",
        UnmeasuredSystemFile = "保護の有無を測っていない C:\\Windows の下のファイル",
    }
}

/// Windows のシステムのディレクトリの、測った一覧。
pub trait SystemFiles {
    /// 名前 `name` のファイルが一覧に無いと言えるか。
    fn absent(&self, name: &str) -> bool;
}

/// 保護の問いの触る所。
pub struct Protection<'a> {
    /// 名前を道筋にする文脈。
    pub names: &'a mut dyn Directories,
    /// システムのディレクトリの一覧。
    pub system: &'a dyn SystemFiles,
}

/// 名前の指すファイルの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// C:\Windows の外。
    Outside,
    /// 保護されていると測ったファイル (C:\Windows\System32\kernel32.dll)。
    Kernel,
    /// C:\Windows\System32 の、Windows に無い DLL の名前。
    Absent,
    /// C:\Windows の下の、測っていないもの。
    Unmeasured,
}

/// 道筋 `path` の場所。大文字と小文字を区別しない名前で分ける。
fn place(path: &HostPath, system: &dyn SystemFiles) -> Place {
    let path = path.folded();
    let names: Vec<Option<&str>> = path.parts().iter().map(Wtf8::as_str).collect();
    let within = |at: usize, name: &str| names.get(at).copied().flatten().is_some_and(|part| part.eq_ignore_ascii_case(name));
    if !within(0, "windows") {
        return Place::Outside;
    }
    if names.len() != 3 || !within(1, "system32") {
        return Place::Unmeasured;
    }
    let Some(file) = names.get(2).copied().flatten() else { return Place::Unmeasured };
    if file.eq_ignore_ascii_case("kernel32.dll") {
        Place::Kernel
    } else if file.to_ascii_lowercase().ends_with(".dll") && system.absent(file) {
        Place::Absent
    } else {
        Place::Unmeasured
    }
}

/// 場所 `place` のファイルの答え。
///
/// # 契約
/// - 拒む: 測っていない場所は扱わない使い方 @kani(sfc_protected)
/// - 後: 保護されたファイルは TRUE と 0、他は FALSE と ERROR_ACCESS_DENIED @kani(sfc_protected)
const fn protected(place: Place) -> Result<Answer, SfcCase> {
    match place {
        Place::Kernel => Ok(Answer::fail(WinError::SUCCESS, 1)),
        Place::Outside | Place::Absent => Ok(Answer::fail(WinError::ACCESS_DENIED, 0)),
        Place::Unmeasured => Err(SfcCase::UnmeasuredSystemFile),
    }
}

/// `SfcIsFileProtected(RPC のハンドル, 名前)`。
///
/// # 契約
/// - 拒む: NULL でないハンドル、誤りのある名前、保護の有無を測っていない C:\Windows の下のファイル
/// - 後: 保護されたファイルは TRUE と 0、他は FALSE と ERROR_ACCESS_DENIED @test(names_are_placed_without_case) @test(sake::guests instcalls::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。名前を読めなければ [`Halt::Fault`]。
pub fn sfc_is_file_protected(state: Protection<'_>, (server, name): (Reserved, TextIn<Wide>)) -> Result<Answer, Halt> {
    if server.0 != 0 {
        return Err(Halt::Refused(SfcCase::RemoteServer.into()));
    }
    let Ok((path, _)) = read_path(state.names, name.va(), Chars::Wide)? else { return Err(Halt::Refused(SfcCase::InvalidProtectedName.into())) };
    protected(place(&path, state.system)).map_err(|case| Halt::Refused(case.into()))
}
