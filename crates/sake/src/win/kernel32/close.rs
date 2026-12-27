//! kernel32 の CloseHandle。ハンドルを表から消し、指すものを種類ごとに放す。

use crate::win::cases::Kernel32Case;
use crate::win::api::unsupported;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::named;
use crate::win::kernel32::objects::Shared;
use crate::win::state;
use crate::end::End;
use crate::svc::files::Closing;
use crate::win::kernel32::folders::file_removed;
use crate::win::kernel32::stat::file_time;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// 開いているハンドル `handle` を表から消し、指すもの `object` を種類ごとに放す。
///
/// # 契約
/// - 前: `object` は `handle` の指すもの @caller
/// - 拒む: レジストリのキー・デスクトップ・ウィンドウステーションのハンドルと、錠を待つスレッドがいるファイル (閉じた後の待ちを Windows で測っていない) は `Unsupported`。放す途中の失敗なら `End`
/// - 後: ハンドルは無くなり、指すもののハンドルの数が一つ減る (最後なら放す) @test(sake::guests dupself::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを消した後で放す途中で止まる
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
            crate::win::kernel32::pipe::close(dll, process, env, end)?;
        }
        Object::Port(port) => crate::win::kernel32::ports::close(ctx, port)?,
        Object::Directory(key) => ctx.parts().1.files.close_directory(key),
        Object::File(key) => {
            let (_, core, env) = ctx.parts();
            let Closing { written, removed } = core.files.close(key, env.host);
            crate::win::kernel32::notify::written(core, env, written)?;
            if let Some(path) = removed {
                let now = file_time(ctx);
                file_removed(ctx, &path, now)?;
            }
            let (dll, core, env) = ctx.parts();
            // 閉じたハンドルの錠は外れる。
            crate::win::kernel32::lockex::freed(dll, core, env)?;
            crate::win::kernel32::overlapped::closed(ctx, key)?;
        }
        Object::Event(event) => named::close(ctx, Shared::Event(event.object))?,
        Object::Semaphore(semaphore) => named::close(ctx, Shared::Semaphore(semaphore.object))?,
        Object::Mutex(mutex) => named::close(ctx, Shared::Mutex(mutex.key))?,
        Object::Timer(timer) => named::close(ctx, Shared::Timer(timer.object))?,
        Object::Section(key, _) => crate::win::kernel32::mapping::close(ctx, key)?,
        Object::Change(watch) => crate::win::kernel32::notify::release(ctx, watch)?,
        Object::Snapshot(key) => ctx.dll_mut().snapshots.close(key),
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

