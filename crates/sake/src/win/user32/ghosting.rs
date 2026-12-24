//! 応答しない窓の幽霊: DisableProcessWindowsGhosting。
//!
//! Windows は応答しない (メッセージを取りに来ない) トップレベルの窓を、動かせる幽霊の窓に替える。この関数はプロセスで
//! それを止める。sake は幽霊の窓を作らない (窓が応答するかを時間で決めない) ので、止める働きは何も変えない。Windows 実機
//! (guest/noghost.golden、808) では何度呼んでも最後のエラーを変えない。

use crate::end::End;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::Reply;

/// 幽霊の窓の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "DisableProcessWindowsGhosting", typed disable_process_windows_ghosting),
];

/// # 契約
/// - 拒む: なし
/// - 後: 何もしない (sake は幽霊の窓を作らない)。最後のエラーを変えない (二度目も) @test(sake::guests noghost::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
const fn disable_process_windows_ghosting(_: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(0))
}
