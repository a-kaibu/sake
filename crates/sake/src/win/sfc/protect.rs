//! システムのファイルの保護の問い (`SfcIsFileProtected`)。
//!
//! 全て Windows 実機 (guest/instcalls.golden) で測った:
//! - LoadLibraryA("sfc.dll") は最後のエラーを変えない。
//! - C:\Windows の外の名前と、C:\Windows\System32 に無い DLL の名前は、ファイルが在っても無くても FALSE と ERROR_ACCESS_DENIED。
//! - C:\Windows\System32\kernel32.dll は TRUE で、最後のエラーを 0 にする。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::host::HostPath;
use crate::text::Wtf8;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{Reserved, TextIn, Wide};
use crate::win::cases::SfcCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::folders::Named;
use crate::win::sfc::Sfc;
use crate::win::{Reply, Windows};

/// システムのファイルの保護の関数。
pub static APIS: [Api; 1] = [
    api!(Sfc, "SfcIsFileProtected", sfc_is_file_protected),
];

/// 名前の指すファイルの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// C:\Windows の外。
    Outside,
    /// 保護されていると測ったファイル (C:\Windows\System32\kernel32.dll)。
    Kernel,
    /// C:\Windows\System32 の、Windows に無い DLL の名前。
    Absent,
    /// C:\Windows の下の、測っていないもの。
    Unmeasured,
}

/// 道筋 `path` の場所。
///
/// # 契約
/// - 後: 大文字と小文字を区別しない名前で分けた場所 @test(names_are_placed_without_case)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[must_use]
#[flux_rs::spec(fn(&HostPath) -> Place)]
fn place(path: &HostPath) -> Place {
    let path = path.folded();
    let names: Vec<Option<&str>> = path.parts().iter().map(Wtf8::as_str).collect();
    let is = |at: usize, name: &str| names.get(at).copied().flatten().is_some_and(|part| part.eq_ignore_ascii_case(name));
    if !is(0, "windows") {
        return Place::Outside;
    }
    if names.len() != 3 || !is(1, "system32") {
        return Place::Unmeasured;
    }
    if is(2, "kernel32.dll") {
        return Place::Kernel;
    }
    if names.get(2).copied().flatten().is_some_and(|name| name.to_ascii_lowercase().ends_with(".dll") && Windows::absent_dll(name).is_some()) { Place::Absent } else { Place::Unmeasured }
}

/// 場所 `place` のファイルの答えと最後のエラー。
///
/// # 契約
/// - 拒む: 測っていない場所は `None`
/// - 後: 保護されたファイルは TRUE と 0、他は FALSE と ERROR_ACCESS_DENIED @kani(sfc_protected)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
#[flux_rs::spec(fn(Place) -> Option<(u32, WinError)>)]
const fn protected(place: Place) -> Option<(u32, WinError)> {
    match place {
        Place::Kernel => Some((TRUE, WinError::SUCCESS)),
        Place::Outside | Place::Absent => Some((FALSE, WinError::ACCESS_DENIED)),
        Place::Unmeasured => None,
    }
}

/// `SfcIsFileProtected(RPC のハンドル, 名前)`。
///
/// # 契約
/// - 拒む: NULL でないハンドル、誤りのある名前、保護の有無を測っていない C:\Windows の下のファイルなら `End`
/// - 後: [`protected`] の答え。名前を読めなければ access violation @test(sake::guests instcalls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読んだ後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Sfc>, (Reserved, TextIn<Wide>)) -> Result<Reply, End>)]
fn sfc_is_file_protected(ctx: &mut Ctx<'_, '_, Sfc>, (server, name): (Reserved, TextIn<Wide>)) -> Result<Reply, End> {
    let (server, name) = (server.0, name.va().get());
    const API: &str = "SfcIsFileProtected";
    if server != 0 {
        return Err(unsupported(API, SfcCase::RemoteServer));
    }
    let path = match super::needs::read_path(ctx, API, name)? {
        Named::Path(path) => path,
        Named::Fail(_) => return Err(unsupported(API, SfcCase::InvalidProtectedName)),
        Named::Raise(reply) => return Ok(reply),
    };
    let (answer, error) = protected(place(&path)).ok_or(unsupported(API, SfcCase::UnmeasuredSystemFile))?;
    ctx.fail(error, answer)
}

#[cfg(test)]
mod tests {
    use crate::host::HostPath;
    use crate::text::Wtf8;
    use super::{Place, place};

    /// 場所は、大文字と小文字を区別しない名前で決まる。
    #[test]
    fn names_are_placed_without_case() {
        let of = |parts: &[&str]| place(&HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect()));
        assert_eq!(of(&[]), Place::Outside);
        assert_eq!(of(&["Program Files (x86)", "windows", "kernel32.dll"]), Place::Outside);
        assert_eq!(of(&["WINDOWS", "system32", "Kernel32.DLL"]), Place::Kernel);
        assert_eq!(of(&["Windows", "System32", "sakenosuch.dll"]), Place::Absent);
        for unmeasured in [&["Windows"][..], &["Windows", "System32"], &["Windows", "System32", "user32.dll"], &["Windows", "System32", "sakenosuch.txt"], &["Windows", "SysWOW64", "kernel32.dll"], &["Windows", "System32", "drivers", "kernel32.dll"]] {
            assert_eq!(of(unmeasured), Place::Unmeasured);
        }
    }
}
