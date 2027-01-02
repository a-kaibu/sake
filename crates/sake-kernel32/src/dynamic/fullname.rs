//! 完全な名前 (C:\Windows\system32\<名前>) の DLL の読み込み (kernel32 の `LoadLibraryA`)。

use sake_kernel32_core::ledger::naming::{backslashed, system32_file};
use sake_kernel32_core::ledger::routes::{FreshError, full_name_fresh};
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::library::{compared, module_stem, served};
use sake::win::{Reply, state};

/// 完全な名前の DLL を読み込む。体験版はシステムのディレクトリの DLL を完全な名前で読み込む (C:\Windows\system32\usp10.dll)。
/// 表に無い DLL は名前だけのときと同じく [`super::absent::unserved_or_missing`] が答える (Windows 実機にある DLL は止める)。
///
/// # 契約
/// - 拒む: システムのディレクトリの外の名前、初めて読み込むときの最後のエラーを測っていない表の DLL ([`full_name_fresh`]) は `Unsupported`
/// - 後: 表の DLL は名前だけのときと同じハンドルで読み込んだ数を一つ増やす。初めてなら覚えるパスは渡した綴り (`/` は `\` にする) で、最後のエラーは [`full_name_fresh`] のとおり。読み込んであれば最後のエラーを変えない。表に無い DLL は、Windows 実機に無ければ NULL と ERROR_MOD_NOT_FOUND、あれば `Unsupported` @test(sake::guests loadfull::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Reply, End>)]
pub(super) fn load_full_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, text: &str) -> Result<Reply, End> {
    let Some(file) = system32_file(text) else {
        return Err(unsupported(api, Kernel32Case::NameWithPath));
    };
    let stem = module_stem(&compared(file)).to_owned();
    if !served(&stem) {
        return crate::dynamic::absent::unserved_or_missing(ctx, api, &compared(file));
    }
    let error = match (!ctx.dll().ledger.loaded(&stem), full_name_fresh(&stem)) {
        (false, _) | (true, FreshError::Kept) => None,
        (true, FreshError::Set(error)) => Some(error),
        (true, FreshError::Unmeasured) => return Err(unsupported(api, Kernel32Case::ServedDllByFullName)),
    };
    ctx.dll_mut().ledger.count(&stem, Some(backslashed(text))).map_err(|case| unsupported(api, case))?;
    let handle = needs::table_handle(ctx, &stem)?.ok_or(state("読み込んだ表の DLL のハンドルが無い"))?;
    if let Some(error) = error {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(handle))
}
