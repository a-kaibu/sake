//! CloseHandle ([`sake_winfiles::releasing`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::handles::{FileKey, Handles, Object};
use sake_kernel32_core::mapping::calls::close as close_section;
use sake_winapi::step::Halt;
use sake_winfiles::changing::file_removed;
use sake_winfiles::files::Closing;
pub use sake_winfiles::releasing::{Releasing, close, close_handle};

use crate::host::FoldedPath;
use crate::win::ctx::Ctx;
use crate::win::kernel32::mapping::shell::sections;
use crate::win::kernel32::objects::Shared;
use crate::win::kernel32::stat::file_time;
use crate::win::kernel32::{Kernel32, namespace, needs, notify, pipe, ports, watching};
use crate::win::step::stopped;

/// 呼び出しの文脈を、CloseHandle の触る所にする。
pub fn releasing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Releasing {
    ctx
}

/// ファイルでない `object` の閉じたハンドルの分を放す。
fn release(ctx: &mut Ctx<'_, '_, Kernel32>, object: Object) -> Result<(), crate::end::End> {
    let process = ctx.process();
    match object {
        Object::Null | Object::ConsoleOutput(_) | Object::Process(_) | Object::Token(..) | Object::Socket(_) => {}
        Object::Key(..) | Object::Desktop | Object::Station | Object::File(_) => return Err(crate::win::state("確かめた後で消したハンドルの指すものが違う")),
        Object::Pipe(end) => {
            let (dll, _, env) = ctx.parts();
            pipe::close(dll, process, env, end)?;
        }
        Object::Port(port) => ports::close(ctx, port)?,
        Object::Directory(key) => ctx.parts().1.files.close_directory(key),
        Object::Event(event) => namespace::close(ctx, Shared::Event(event.object))?,
        Object::Semaphore(semaphore) => namespace::close(ctx, Shared::Semaphore(semaphore.object))?,
        Object::Mutex(mutex) => namespace::close(ctx, Shared::Mutex(mutex.key))?,
        Object::Timer(timer) => namespace::close(ctx, Shared::Timer(timer.object))?,
        Object::Section(key, _) => close_section(sections(ctx), key).map_err(|halt| crate::win::step::ended("CloseHandle", halt))?,
        Object::Shared(shared) => namespace::close(ctx, Shared::Resource(shared.key))?,
        Object::Change(watch) => sake_winfiles::watching::release(watching::watching(ctx), watch).map_err(|halt| crate::win::step::ended("CloseHandle", halt))?,
        Object::Snapshot(key) => ctx.dll_mut().snapshots.close(key),
        // 子のプロセスとスレッドの終了の知らせは、ハンドルごとに保持した。
        Object::ChildProcess(child) => ctx.env().kernel.release_object(process, child.exit)?,
        Object::ChildThread(child) => ctx.env().kernel.release_object(process, child.exit)?,
        Object::Thread(thread) => {
            let last = needs::records_mut(ctx).close(thread.id).or(Err(crate::win::state("スレッドのハンドルの数")))?;
            needs::release_exit(ctx, last)?;
        }
    }
    Ok(())
}

impl Releasing for Ctx<'_, '_, Kernel32> {
    fn handles(&mut self) -> &mut Handles {
        &mut self.parts().1.handles
    }

    fn close_file(&mut self, key: FileKey) -> Result<Option<FoldedPath>, Halt> {
        let (_, core, env) = self.parts();
        let Closing { written, removed } = core.files.close(key, env.host);
        notify::written(core, env, written).map_err(stopped)?;
        Ok(removed)
    }

    fn removed(&mut self, path: &FoldedPath) -> Result<(), Halt> {
        let now = file_time(self);
        file_removed(self, path, now)
    }

    fn forget_async(&mut self, key: FileKey) -> Result<(), Halt> {
        let process = self.process();
        if let Some(file) = needs::async_files_mut(self).remove(&key) {
            self.env().kernel.release_object(process, file.signal)?;
        }
        Ok(())
    }

    fn release_object(&mut self, object: Object) -> Result<(), Halt> {
        release(self, object).map_err(stopped)
    }
}
