//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

#[cfg(kani)]
mod proofs;

use sake::win::cases::Kernel32Case;
use sake::win::api::{unsupported, Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::objects::Shared;
use sake::win::{state, Reply};
use sake::end::End;
use sake::svc::files::Closing;
use crate::folders::file_removed;
use sake::win::kernel32::stat::file_time;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// CloseHandle。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "CloseHandle", portable close_handle),
];

/// 現在のプロセスか現在のスレッドの疑似ハンドル (CloseHandle は何もせずに TRUE)。
///
/// # 契約
/// - 後: 0xFFFFFFFF と 0xFFFFFFFE だけが真 (guest/sysmisc.golden の close.current_process・close.current_thread) @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(close_pseudo_handles)
const fn current_pseudo(handle: u32) -> bool {
    handle == CURRENT_PROCESS || handle == CURRENT_THREAD
}

/// 現在のプロセスとスレッドの疑似ハンドルは何もせずに TRUE で、最後のエラーは変えない (guest/sysmisc.golden の close.current_process・close.current_thread)。他はハンドルを消し、ファイルは閉じて外れた錠を待つスレッドに掛け、イベントとセマフォは放し、待機可能タイマはタイマと合図を放し、写像は名前空間の数を減らして使われなくなれば実体を放し、ミューテックスは閉じ、スレッドはハンドルの数を減らして記録を片付けて TRUE。無いハンドルなら ERROR_INVALID_HANDLE で FALSE。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
pub fn close_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    if current_pseudo(handle.0) {
        return Ok(Reply::Return(TRUE));
    }
    let Some(object) = ctx.core().handles.get(handle) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    close(ctx, handle, object)?;
    Ok(Reply::Return(TRUE))
}

/// 開いているハンドル `handle` を表から消し、指すもの `object` を種類ごとに放す。
///
/// # 契約
/// - 前: `object` は `handle` の指すもの @caller
/// - 拒む: レジストリのキー・デスクトップ・ウィンドウステーションのハンドルと、錠を待つスレッドがいるファイル (閉じた後の待ちを Windows で測っていない) は `Unsupported`。放す途中の失敗なら `End`
/// - 後: ハンドルは無くなり、指すもののハンドルの数が一つ減る (最後なら放す) @test(sake::guests dupself::the_default_host_matches_windows)
/// - 順序: ハンドルを消してから指すものを放す
pub fn close(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle, object: Object) -> Result<(), End> {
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
    if let Object::File(key) = object
        && ctx.core().files.vanishes_busy(key)
    {
        return Err(unsupported("CloseHandle", Kernel32Case::CloseVanishingBusy));
    }
    ctx.parts().1.handles.remove(handle);
    match object {
        Object::Null | Object::ConsoleOutput(_) | Object::Process(_) | Object::Token(..) | Object::Socket(_) => {}
        Object::Key(..) | Object::Desktop | Object::Station => return Err(state("確かめた後で消したハンドルがキーかデスクトップになった")),
        Object::Pipe(end) => {
            let process = ctx.process();
            let (dll, _, env) = ctx.parts();
            sake::win::kernel32::pipe::close(dll, process, env, end)?;
        }
        Object::Port(port) => sake::win::kernel32::ports::close(ctx, port)?,
        Object::Directory(key) => ctx.parts().1.files.close_directory(key),
        Object::File(key) => {
            let (_, core, env) = ctx.parts();
            let Closing { written, removed } = core.files.close(key, env.host);
            sake::win::kernel32::notify::written(core, env, written)?;
            if let Some(path) = removed {
                let now = file_time(ctx);
                file_removed(ctx, &path, now)?;
            }
            // 閉じたハンドルの錠は外れる。
            sake_winfiles::locking::freed(ctx).map_err(|halt| sake::win::step::ended("CloseHandle", halt))?;
            crate::overlapped::closed(ctx, key)?;
        }
        Object::Event(event) => sake::win::kernel32::namespace::close(ctx, Shared::Event(event.object))?,
        Object::Semaphore(semaphore) => sake::win::kernel32::namespace::close(ctx, Shared::Semaphore(semaphore.object))?,
        Object::Mutex(mutex) => sake::win::kernel32::namespace::close(ctx, Shared::Mutex(mutex.key))?,
        Object::Timer(timer) => sake::win::kernel32::namespace::close(ctx, Shared::Timer(timer.object))?,
        Object::Section(key, _) => crate::mapping::close(ctx, key)?,
        Object::Shared(shared) => sake::win::kernel32::namespace::close(ctx, Shared::Resource(shared.key))?,
        Object::Change(watch) => crate::notify::release(ctx, watch)?,
        Object::Snapshot(key) => ctx.dll_mut().snapshots.close(key),
        // 子のプロセスとスレッドの終了の知らせは、ハンドルごとに保持した。
        Object::ChildProcess(child) => ctx.env().kernel.release_object(process, child.exit)?,
        Object::ChildThread(child) => ctx.env().kernel.release_object(process, child.exit)?,
        Object::Thread(thread) => {
            let last = needs::records_mut(ctx).close(thread.id).or(Err(state("スレッドのハンドルの数")))?;
            needs::release_exit(ctx, last)?;
        }
    }
    Ok(())
}
