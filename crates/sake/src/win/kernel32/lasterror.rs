//! 最後のエラー (kernel32 の GetLastError・SetLastError)。


use crate::win::error::WinError;
use crate::win::api::{Api, At, api};
use crate::win::{Env, Reply, Windows};
use crate::end::End;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!("kernel32", "GetLastError", get_last_error),
    api!("kernel32", "SetLastError", set_last_error),
];

/// # 契約
/// - 前: なし
/// - 拒む: TEB を読めなければ `End`
/// - 後: 呼んだスレッドの最後のエラー
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる
fn get_last_error(win: &mut Windows, env: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(win.last_error(env, at.thread)?))
}

/// # 契約
/// - 前: なし
/// - 拒む: TEB へ書けなければ `End`
/// - 後: 最後のエラーを `code` にして 0
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn set_last_error(win: &mut Windows, env: &mut Env<'_>, at: At, [code]: [u32; 1]) -> Result<Reply, End> {
    win.set_last_error(env, at.thread, WinError(code))?;
    Ok(Reply::Return(0))
}
