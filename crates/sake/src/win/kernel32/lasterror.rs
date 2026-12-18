//! 最後のエラー (kernel32 の GetLastError・SetLastError)。


use crate::win::error::WinError;
use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!("kernel32", "GetLastError", get_last_error),
    api!("kernel32", "SetLastError", set_last_error),
];

/// # 契約
/// - 前: なし
/// - 拒む: TEB を読めなければ `End`
/// - 後: 呼んだスレッドの最後のエラー
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
fn get_last_error(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(needs::last_error(ctx, ctx.thread())?))
}

/// # 契約
/// - 前: なし
/// - 拒む: TEB へ書けなければ `End`
/// - 後: 最後のエラーを `code` にして 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn set_last_error(ctx: &mut Ctx<'_, '_, Kernel32>, (code,): (u32,)) -> Result<Reply, End> {
    ctx.set_last_error(WinError(code))?;
    Ok(Reply::Return(0))
}
