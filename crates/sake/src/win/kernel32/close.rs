//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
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
/// - 拒む: 疑似ハンドルか、放す途中の失敗なら `End`。スレッドのハンドルの数が合わなければ内部の不変条件の違反
/// - 後: ハンドルを消し、ファイルは閉じ、イベントとセマフォは放し、ミューテックスは閉じ、スレッドはハンドルの数を減らして記録を片付けて TRUE。無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを消した後で放す途中で止まる
/// - 順序: ハンドルを消してから指すものを放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn close_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    let process = ctx.process();
    pseudo("CloseHandle", handle)?;
    if let Some(Object::Key(_)) = ctx.core().handles.get(Handle(handle)) {
        return Err(unsupported("CloseHandle", Kernel32Case::RegistryKeyHandle));
    }
    match ctx.parts().1.handles.remove(Handle(handle)) {
        None => ctx.fail(WinError::INVALID_HANDLE, FALSE),
        Some(object) => {
            match object {
                Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Process(_) => {}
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

