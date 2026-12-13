//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

use super::api::{Api, At, FALSE, TRUE, api, pseudo, unsupported};
use super::error::WinError;
use super::handles::{Handle, Object};
use super::{Env, Reply, Windows, state};
use crate::end::End;

pub static APIS: [Api; 1] = [
    api!("kernel32", "CloseHandle", close_handle, 1),
];

/// # 契約
/// - 前: なし
/// - 拒む: 疑似ハンドルか、放す途中の失敗なら `End`。スレッドのハンドルの数が合わなければ内部の不変条件の違反
/// - 後: ハンドルを消し、ファイルは閉じ、イベントとセマフォは放し、ミューテックスは閉じ、スレッドはハンドルの数を減らして記録を片付けて TRUE。無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — ハンドルを消した後で放す途中で止まる
/// - 順序: ハンドルを消してから指すものを放す
fn close_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    // 実機は疑似ハンドルをエラーを変えずに TRUE で閉じる (membad プローブの closeh.pseudo_*)。
    if handle == super::api::CURRENT_PROCESS || handle == super::api::CURRENT_THREAD {
        return Ok(Reply::Return(TRUE));
    }
    // 実機はレジストリのキーを ERROR_INVALID_HANDLE で FALSE とする (membad プローブの closeh.regkey)。
    if let Some(Object::Key(..)) = win.handles.get(Handle(handle)) {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    }
    match win.handles.remove(Handle(handle)) {
        None => win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE),
        Some(object) => {
            match object {
                Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) | Object::Device => {}
                Object::Key(..) => return Err(state("確かめた後で消したハンドルがキーになった")),
                Object::File(key) => win.files.close(key, env.host),
                Object::Event(object) => {
                    win.events.closed(object)?;
                    env.kernel.release_object(win.process, object)?;
                }
                Object::Semaphore(object) => env.kernel.release_object(win.process, object)?,
                Object::Mutex(key) => super::mutex::close(win, env, key)?,
                Object::Thread(id) => {
                    let last = win.records.close(id).ok_or(state("スレッドのハンドルの数"))?;
                    win.release_exit(env, last)?;
                }
            }
            Ok(Reply::Return(TRUE))
        }
    }
}

