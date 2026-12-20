//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::objects::{Closed, Shared};
use crate::win::{Reply, state};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

pub static APIS: [Api; 1] = [
    api!(Kernel32, "CloseHandle", close_handle),
];

/// # 契約
/// - 拒む: 放す途中の失敗なら `End`。スレッドのハンドルの数が合わなければ内部の不変条件の違反
/// - 後: ハンドルを消し、ファイルは閉じ、イベントとセマフォは放し、ミューテックスは閉じ、スレッドはハンドルの数を減らして記録を片付けて TRUE。
///   疑似ハンドルはエラーを変えずに TRUE。無いハンドルとレジストリのキーなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを消した後で放す途中で止まる
/// - 順序: ハンドルを消してから指すものを放す
fn close_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    // 実機は疑似ハンドルをエラーを変えずに TRUE で閉じる (membad プローブの closeh.pseudo_*)。
    if handle == crate::win::api::CURRENT_PROCESS || handle == crate::win::api::CURRENT_THREAD {
        return Ok(Reply::Return(TRUE));
    }
    // 実機はレジストリのキーを ERROR_INVALID_HANDLE で FALSE とする (membad プローブの closeh.regkey)。
    if let Some(Object::Key(_)) = ctx.core().handles.get(Handle(handle)) {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    match ctx.parts().1.handles.remove(Handle(handle)) {
        None => ctx.fail(WinError::INVALID_HANDLE, FALSE),
        Some(object) => {
            match object {
                Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) | Object::Device => {}
                Object::Key(_) => return Err(state("確かめた後で消したハンドルがキーになった")),
                Object::File(key) => {
                    let (_, core, env) = ctx.parts();
                    core.files.close(key, env.host);
                }
                Object::Event(object) => {
                    // 最後のハンドルでも、合図はハンドルごとに保持した分を放すだけでよい。
                    match ctx.dll_mut().objects.closed(Shared::Event(object))? {
                        Closed::Open | Closed::Last => {}
                    }
                    ctx.env().kernel.release_object(process, object)?;
                }
                Object::Semaphore(object) => ctx.env().kernel.release_object(process, object)?,
                Object::Mutex(key) => crate::win::kernel32::mutex::close(ctx, key)?,
                Object::Thread(id) => {
                    let last = ctx.parts().1.records.close(id).or(Err(state("スレッドのハンドルの数")))?;
                    needs::release_exit(ctx, last)?;
                }
            }
            Ok(Reply::Return(TRUE))
        }
    }
}

