//! Windows の種類を答える関数の表 (序数 437 の `IsOS` と `DllGetVersion`)。`IsOS` の処理は `sake_shlwapi_core::identity`。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::dllversion::{self, DllVersion};

use sake_shlwapi_core::identity::is_os;

use super::Shlwapi;
use crate::needs::asked;

/// 種類を答える関数。
pub static APIS: [Api; 2] = [
    api!(Shlwapi, "DllGetVersion", dll_get_version),
    api!(Shlwapi, "IsOS", narrow pure(asked) is_os),
];

/// shlwapi.dll の版 (808 の Windows 11)。
const VERSION: DllVersion = DllVersion { file: [10, 0, 0x295A, 0x2754], platform: 1 };

/// # 契約
/// - 拒む: [`dllversion::answer`] の拒むもの
/// - 後: 版 [`VERSION`] の [`dllversion::answer`] @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`dllversion::answer`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va,)) -> Result<Reply, End>)]
fn dll_get_version(ctx: &mut Ctx<'_, '_, Shlwapi>, (info,): (Va,)) -> Result<Reply, End> {
    dllversion::answer(ctx, info, VERSION)
}
