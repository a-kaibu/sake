//! 完全な名前 (C:\Windows\system32\<名前>) の DLL の読み込み (kernel32 の `LoadLibraryA`)。

use super::{count_load, load_state};
use super::paths::system32_file;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::library::{compared, module_stem, served};
use crate::win::kernel32::needs;
use crate::win::{Reply, state};

/// 完全な名前の DLL を読み込む。体験版はシステムのディレクトリの DLL を完全な名前で読み込む (C:\Windows\system32\usp10.dll)。
/// 表に無い DLL は名前だけのときと同じく [`super::absent::unserved_or_missing`] が答える (Windows 実機にある DLL は止める)。
///
/// # 契約
/// - 拒む: システムのディレクトリの外の名前、初めて読み込むときの最後のエラーを測っていない表の DLL ([`full_name_fresh`]) は `Unsupported`
/// - 後: 表の DLL は名前だけのときと同じハンドルで読み込んだ数を一つ増やす。初めてなら覚えるパスは渡した綴り (`/` は `\` にする) で、最後のエラーは [`full_name_fresh`] のとおり。読み込んであれば最後のエラーを変えない。表に無い DLL は、Windows 実機に無ければ NULL と ERROR_MOD_NOT_FOUND、あれば `Unsupported` @test(sake::guests loadfull::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を増やした後、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 名前はどの長さでも (分けて表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Reply, End>)]
pub(super) fn load_full_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, text: &str) -> Result<Reply, End> {
    let Some(file) = system32_file(text) else {
        return Err(unsupported(api, Kernel32Case::NameWithPath));
    };
    let stem = module_stem(&compared(file)).to_owned();
    if !served(&stem) {
        return super::absent::unserved_or_missing(ctx, api, &compared(file));
    }
    let (fresh, _) = load_state(&ctx.dll().table_modules, &stem);
    let error = match (fresh, full_name_fresh(&stem)) {
        (false, _) | (true, FreshError::Kept) => None,
        (true, FreshError::Set(error)) => Some(error),
        (true, FreshError::Unmeasured) => return Err(unsupported(api, Kernel32Case::ServedDllByFullName)),
    };
    count_load(ctx.dll_mut(), api, &stem, Some(backslashed(text)))?;
    let handle = needs::table_handle(ctx, &stem)?.ok_or(state("読み込んだ表の DLL のハンドルが無い"))?;
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(handle))
}

/// 表の DLL を完全な名前で初めて読み込んだときの最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FreshError {
    /// 変えない。
    Kept,
    /// この値にする。
    Set(WinError),
    /// 測っていない。
    Unmeasured,
}

/// 表の DLL `stem` を完全な名前で初めて読み込んだときの最後のエラー。Windows 実機 (guest/loadfull.golden) は
/// version.dll と usp10.dll (guest/loadusp.golden) と sfc.dll (guest/loadsfc.golden) では変えず、user32.dll では ERROR_SXS_KEY_NOT_FOUND にする。
///
/// # 契約
/// - 後: sfc と version と usp10 は変えない、user32 は ERROR_SXS_KEY_NOT_FOUND、他は測っていない @test(sake::guests loadfull::the_default_host_matches_windows) @test(sake::guests loadusp::the_default_host_matches_windows) @test(sake::guests loadsfc::the_default_host_matches_windows) @kani(full_name_fresh_errors)
///
/// 篩型で絞らない: 名前はどの長さでも (表と比べるだけ)
pub(super) const fn full_name_fresh(stem: &str) -> FreshError {
    match stem.as_bytes() {
        b"sfc" | b"usp10" | b"version" => FreshError::Kept,
        b"user32" => FreshError::Set(WinError::SXS_KEY_NOT_FOUND),
        _ => FreshError::Unmeasured,
    }
}

/// 区切りの `/` を `\` にした名前。
///
/// # 契約
/// - 後: 各 `/` を `\` にし、他の文字はそのままの名前 @test(sake::guests loadfull::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (写すだけ)
fn backslashed(text: &str) -> String {
    text.chars().map(|c| if c == '/' { '\\' } else { c }).collect()
}
