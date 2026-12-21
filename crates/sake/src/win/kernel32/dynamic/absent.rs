//! 互換層が作らない DLL の名前での読み込みの答え: Windows 実機にある DLL は止め、無い DLL だけ ERROR_MOD_NOT_FOUND。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::modules::AbsentDll;
use crate::win::{Reply, Windows};

/// 互換層が作らない DLL の読み込み: Windows 実機のシステムのディレクトリにも無ければ NULL と ERROR_MOD_NOT_FOUND。
///
/// # 契約
/// - 拒む: Windows 実機にある名前 ([`Windows::absent_dll`] が証を返さない) は `Unsupported` (Windows では読める DLL を無いと答えない)
/// - 後: 無い名前は NULL と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Reply, End>)]
pub(super) fn unserved_or_missing(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, wanted: &str) -> Result<Reply, End> {
    let Some(absent) = Windows::absent_dll(wanted) else {
        return Err(unsupported(api, Kernel32Case::UnservedSystemDll));
    };
    missing(ctx, absent)
}

/// 無いことの証を受け取って NULL と ERROR_MOD_NOT_FOUND を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書く途中で止まれば `End`
/// - 後: NULL と ERROR_MOD_NOT_FOUND @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, AbsentDll) -> Result<Reply, End>)]
fn missing(ctx: &mut Ctx<'_, '_, Kernel32>, _absent: AbsentDll) -> Result<Reply, End> {
    ctx.fail(WinError::MOD_NOT_FOUND, 0)
}
