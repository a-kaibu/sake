//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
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

/// 現在のプロセスか現在のスレッドの疑似ハンドル (CloseHandle は何もせずに TRUE)。
///
/// # 契約
/// - 後: 0xFFFFFFFF と 0xFFFFFFFE だけが真 (guest/sysmisc.golden の close.current_process・close.current_thread) @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(close_pseudo_handles)
///
/// 篩型で絞らない: 語はどの値でも (二つの値と比べるだけ)
#[flux_rs::sig(fn(u32) -> bool)]
const fn current_pseudo(handle: u32) -> bool {
    handle == CURRENT_PROCESS || handle == CURRENT_THREAD
}

/// # 契約
/// - 拒む: 錠を待つスレッドがいるファイル (閉じた後の待ちを Windows で測っていない) と、放す途中の失敗なら `End`。スレッドのハンドルの数が合わなければ内部の不変条件の違反
/// - 後: 現在のプロセスとスレッドの疑似ハンドルは何もせずに TRUE で、最後のエラーは変えない (guest/sysmisc.golden の close.current_process・close.current_thread)。他はハンドルを消し、ファイルは閉じて外れた錠を待つスレッドに掛け、イベントとセマフォは放し、待機可能タイマはタイマと合図を放し、写像は名前空間の数を減らして使われなくなれば実体を放し、ミューテックスは閉じ、スレッドはハンドルの数を減らして記録を片付けて TRUE。無いハンドルなら ERROR_INVALID_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを消した後で放す途中で止まる
/// - 順序: ハンドルを消してから指すものを放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
pub(super) fn close_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    if current_pseudo(handle) {
        return Ok(Reply::Return(TRUE));
    }
    let Some(object) = ctx.core().handles.get(Handle(handle)) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    close(ctx, Handle(handle), object)?;
    Ok(Reply::Return(TRUE))
}

/// 開いているハンドル `handle` を表から消し、指すもの `object` を種類ごとに放す。
///
/// # 契約
/// - 前: `object` は `handle` の指すもの @caller
/// - 拒む: レジストリのキー・デスクトップ・ウィンドウステーションのハンドルと、錠を待つスレッドがいるファイル (閉じた後の待ちを Windows で測っていない) は `Unsupported`。放す途中の失敗なら `End`
/// - 後: ハンドルは無くなり、指すもののハンドルの数が一つ減る (最後なら放す) @test(sake::guests dupself::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを消した後で放す途中で止まる
/// - 順序: ハンドルを消してから指すものを放す
pub(super) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle, object: Object) -> Result<(), End> {
    let process = ctx.process();
    if let Object::Key(..) | Object::Desktop | Object::Station = object {
        return Err(unsupported("CloseHandle", Kernel32Case::RegistryKeyHandle));
    }
    if let Object::File(key) = object
        && ctx.dll().lock_waits.waits_on(key)
    {
        return Err(unsupported("CloseHandle", Kernel32Case::CloseWaitedLock));
    }
    if let Object::Pipe(end) = object
        && ctx.dll().pipes.busy(end)
    {
        return Err(unsupported("CloseHandle", Kernel32Case::CloseWaitedPipe));
    }
    ctx.parts().1.handles.remove(handle);
    match object {
        Object::Null | Object::ConsoleOutput(_) | Object::Process(_) | Object::Token(_) | Object::Socket(_) => {}
        Object::Key(..) | Object::Desktop | Object::Station => return Err(state("確かめた後で消したハンドルがキーかデスクトップになった")),
        Object::Pipe(end) => {
            let (dll, _, env) = ctx.parts();
            crate::win::kernel32::pipe::close(dll, env, end)?;
        }
        Object::Port(port) => crate::win::kernel32::ports::close(ctx, port)?,
        Object::File(key) => {
            let (dll, core, env) = ctx.parts();
            let written = core.files.close(key, env.host);
            crate::win::kernel32::notify::written(core, env, written)?;
            // 閉じたハンドルの錠は外れる。
            crate::win::kernel32::lockex::freed(dll, core, env)?;
            crate::win::kernel32::overlapped::closed(ctx, key)?;
        }
        Object::Event(object) => {
            // 最後のハンドルでも、合図はハンドルごとに保持した分を放すだけでよい。
            match ctx.dll_mut().objects.closed(Shared::Event(object))? {
                Closed::Open | Closed::Last => {}
            }
            ctx.env().kernel.release_object(process, object)?;
        }
        Object::Semaphore(object) => {
            match ctx.dll_mut().objects.closed(Shared::Semaphore(object))? {
                Closed::Open | Closed::Last => {}
            }
            ctx.env().kernel.release_object(process, object)?;
        }
        Object::Mutex(key) => crate::win::kernel32::mutex::close(ctx, key)?,
        Object::Section(key, _) => crate::win::kernel32::mapping::close(ctx, key)?,
        Object::Change(watch) => crate::win::kernel32::notify::release(ctx, watch)?,
        Object::Snapshot(key) => ctx.dll_mut().snapshots.close(key),
        Object::Timer(timer) => crate::win::kernel32::waitable::release(ctx, timer)?,
        // 子のプロセスとスレッドの終了の知らせは、ハンドルごとに保持した。
        Object::ChildProcess(child) => ctx.env().kernel.release_object(process, child.exit)?,
        Object::ChildThread(child) => ctx.env().kernel.release_object(process, child.exit)?,
        Object::Thread(thread) => {
            let last = ctx.parts().1.records.close(thread.id).or(Err(state("スレッドのハンドルの数")))?;
            needs::release_exit(ctx, last)?;
        }
    }
    Ok(())
}

#[cfg(kani)]
mod proofs;
