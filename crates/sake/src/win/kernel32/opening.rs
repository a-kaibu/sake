//! 開く処理 ([`sake_winfiles::opening`]) の触る所を、実行の文脈で与える。

use sake_winapi::args::Handle;
use sake_kernel32_core::files::chars::Chars;
use sake_kernel32_core::pipe::naming::open::{PipeOpen, open as open_pipe};
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::opening::{Creating, Entering};

use crate::end::{End, or_limit};
use crate::host::{FoldedPath, HostPath, OpenHow, Opened, StorageError};
use crate::svc::files::{FileKey, Opening};
use crate::win::ctx::Ctx;
use crate::win::handles::Object;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::overlapped::{AsyncFile, Quiet};
use crate::win::kernel32::needs;
use crate::win::step::stopped;
use kome::{Resource, SignalMode, SignalSpec};

/// 開く関数の触る所。
#[must_use]
pub fn creating<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Creating {
    ctx
}

/// 記憶域で開いたファイル `file` を表に登録して、指すハンドルを作る。ハンドルが尽きれば、登録したファイルを閉じて `Limit`。
///
/// # Errors
/// ハンドルが尽きること。
pub fn register(ctx: &mut Ctx<'_, '_, Kernel32>, Entering { file, len }: Entering, path: FoldedPath, opening: Opening) -> Result<(Handle, FileKey), End> {
    let key = ctx.parts().1.files.insert(file, path, opening, len);
    let Some(handle) = ctx.parts().1.handles.insert(Object::File(key)) else {
        let (_, core, env) = ctx.parts();
        core.files.finish_reading(key, 0, env.host);
        return Err(End::Limit(Resource::HostMemory));
    };
    Ok((handle, key))
}

/// ファイル `key` を FILE_FLAG_OVERLAPPED のものにする (合図は立ち、完了ポートに結ばれていない)。
///
/// # Errors
/// 合図を作れないこと。
pub fn made_overlapped(ctx: &mut Ctx<'_, '_, Kernel32>, key: FileKey) -> Result<(), End> {
    let process = ctx.process();
    let made = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1).starting_at(1)))?;
    let signal = made.map_err(End::Limit)?;
    needs::async_files_mut(ctx).insert(key, AsyncFile { signal, port: None, quiet: Quiet::default() });
    Ok(())
}

impl Creating for Ctx<'_, '_, Kernel32> {
    fn open_pipe(&mut self, chars: Chars, asked: PipeOpen) -> Result<Option<Answer>, Halt> {
        open_pipe(self, chars, asked)
    }

    fn open_stored(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        self.env().host.open(path, how)
    }

    fn met_link(&mut self, path: &FoldedPath, len: u64) {
        let (_, core, env) = self.parts();
        core.files.linked_file(path, len, &mut *env.host);
    }

    fn register(&mut self, entering: Entering, path: FoldedPath, opening: Opening) -> Result<(Handle, FileKey), Halt> {
        register(self, entering, path, opening).map_err(stopped)
    }

    fn directory_handle(&mut self, path: FoldedPath, opening: Opening) -> Result<Handle, Halt> {
        let key = self.parts().1.files.open_directory(path, opening);
        self.parts().1.handles.insert(Object::Directory(key)).ok_or(Halt::Exhausted(Resource::HostMemory))
    }

    fn made_overlapped(&mut self, key: FileKey) -> Result<(), Halt> {
        made_overlapped(self, key).map_err(stopped)
    }

    fn inherit(&mut self, handle: Handle, inherit: bool) {
        self.parts().1.handles.set_inherited(handle, inherit);
    }
}
