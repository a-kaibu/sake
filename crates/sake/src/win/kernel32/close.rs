//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

use crate::win::api::{Api, At, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::objects::{Closed, Shared};
use crate::win::{Env, Reply, Windows, state};
use crate::end::End;

pub static APIS: [Api; 1] = [
    api!("kernel32", "CloseHandle", close_handle),
];

/// # 契約
/// - 前: なし
/// - 拒む: 疑似ハンドルか、放す途中の失敗なら `End`。スレッドのハンドルの数が合わなければ内部の不変条件の違反
/// - 後: ハンドルを消し、ファイルは閉じ、イベントとセマフォは放し、ミューテックスは閉じ、スレッドはハンドルの数を減らして記録を片付けて TRUE。無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — ハンドルを消した後で放す途中で止まる
/// - 順序: ハンドルを消してから指すものを放す
fn close_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    pseudo("CloseHandle", handle)?;
    if let Some(Object::Key(_)) = win.core.handles.get(Handle(handle)) {
        return Err(unsupported("CloseHandle", "レジストリのキーのハンドル"));
    }
    match win.core.handles.remove(Handle(handle)) {
        None => win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE),
        Some(object) => {
            match object {
                Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) => {}
                Object::Key(_) => return Err(state("確かめた後で消したハンドルがキーになった")),
                Object::File(key) => win.core.files.close(key, env.host),
                Object::Event(object) => {
                    // 最後のハンドルでも、合図はハンドルごとに保持した分を放すだけでよい。
                    match win.kernel32.objects.closed(Shared::Event(object))? {
                        Closed::Open | Closed::Last => {}
                    }
                    env.kernel.release_object(win.core.process, object)?;
                }
                Object::Semaphore(object) => env.kernel.release_object(win.core.process, object)?,
                Object::Mutex(key) => crate::win::kernel32::mutex::close(win, env, key)?,
                Object::Thread(id) => {
                    let last = win.core.records.close(id).ok_or(state("スレッドのハンドルの数"))?;
                    win.release_exit(env, last)?;
                }
            }
            Ok(Reply::Return(TRUE))
        }
    }
}

