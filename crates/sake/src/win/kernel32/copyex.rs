//! 進みを知らせるファイルの写し ([`sake_winfiles::copying`]) の触る所を、実行の文脈で与える。

use sake_winapi::step::Halt;
use sake_winfiles::copying::Copying;
use sake_winfiles::releasing;

use crate::end::End;
use crate::host::{Create, HostPath, OpenHow};
use crate::svc::files::Opening;
use crate::win::ctx::Ctx;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use sake_winfiles::opening::Entering;
use crate::win::kernel32::opening::{made_overlapped, register};
use crate::win::step::stopped;

/// 写しの関数の触る所。
#[must_use]
pub fn copying<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Copying {
    ctx
}

impl Copying for Ctx<'_, '_, Kernel32> {
    fn open_overlapped(&mut self, path: &HostPath, opening: Opening) -> Result<Handle, Halt> {
        let how = OpenHow { read: true, write: opening.access.write, create: Create::Never, truncate: false };
        let opened = self.env().host.open(path, how).map_err(|error| stopped(End::Host(error)))?;
        let (handle, key) = register(self, Entering { file: opened.file, len: opened.len }, path.folded(), opening).map_err(stopped)?;
        made_overlapped(self, key).map_err(stopped)?;
        Ok(handle)
    }

    fn close_file_handle(&mut self, handle: Handle) -> Result<(), Halt> {
        match self.core().handles.get(handle) {
            Some(object @ Object::File(_)) => releasing::close(self, handle, object),
            Some(_) | None => Ok(()),
        }
    }
}
