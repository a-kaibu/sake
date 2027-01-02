//! パイプを作り開く関数の、呼び出しの文脈との口 ([`sake_winfiles::pipes`])。

use kome::Deadline;
use sake_host::{FoldedPath, HostPath};
use sake_kernel32_core::files::names::NamePage;
use sake_kernel32_core::pipe::naming::Naming;
use sake_kernel32_core::pipe::naming::names::Parts;
use sake_kernel32_core::pipe::naming::waits::Awaiting;
use sake_kernel32_core::pipe::table::types::Lamp;
use sake_kernel32_core::sync::EndKey;
use sake_text::Wtf8;
use sake_winapi::args::Millis;
use sake_winapi::guest::Guest;
use sake_winfiles::path::{PathError, decode};
use sake_winfiles::pipes::PathNaming;

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::{Kernel32, pipe::later};
use crate::win::step::{Halt, stopped};

impl Naming<FoldedPath> for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn name_page(&self) -> NamePage {
        NamePage { region: self.core().code_page, kind: self.dll().name_kind }
    }

    fn decoded(&self, bytes: &[u8]) -> Result<Vec<u16>, Halt> {
        match decode(bytes, self.name_page()) {
            Ok(units) => Ok(units),
            Err(PathError::Unsupported(case)) => Err(Halt::Refused(case.into())),
            Err(PathError::Guest(_)) => Ok(Vec::new()),
        }
    }

    fn key(&self, parts: &Parts) -> FoldedPath {
        pipe_key(parts)
    }

    fn lamp(&mut self, overlapped: bool) -> Result<Lamp, Halt> {
        later::lamp(self, overlapped).map_err(stopped)
    }

    fn own_pid(&self) -> u32 {
        self.core().pid
    }

    fn hand(&mut self, end: EndKey, inherit: bool) -> Result<sake_winapi::args::Handle, Halt> {
        let handles = &mut self.parts().1.handles;
        let handle: Handle = handles.insert(Object::Pipe(end)).ok_or_else(|| stopped(End::Limit(kome::Resource::HostMemory)))?;
        handles.set_inherited(handle, inherit);
        Ok(handle)
    }
}

/// パイプを作り開く関数の触る状態を借りる。
pub fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn PathNaming {
    ctx
}

impl Awaiting<FoldedPath> for Ctx<'_, '_, Kernel32> {
    fn until(&self, millis: Millis) -> Deadline {
        self.core().deadline(self.now(), millis.0)
    }
}

/// 名前の空きを待つ関数の触る状態を借りる。
pub fn awaiting<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Awaiting<FoldedPath> {
    ctx
}

/// パイプの名前の部分の、大文字と小文字の違いを除いた鍵。
fn pipe_key(parts: &Parts) -> FoldedPath {
    HostPath::new(parts.iter().map(|part| Wtf8::from_units(part)).collect()).folded()
}
