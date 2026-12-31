//! 取り消しの処理 ([`sake_kernel32_core::pipe::cancel`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::handles::Object;
use sake_num::{Absent, OrAbsent as _};
use sake_kernel32_core::pipe::cancel::Cancelling;
use sake_winapi::args::Handle;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::pipe::later::{self, Which};
use crate::win::step::stopped;

/// 呼び出しの文脈を、取り消しの関数の触る所にする。
pub fn cancelling<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Cancelling {
    ctx
}

/// ハンドルがパイプの端なら、その非同期の要求のうち `which` のものを取り消して数を返す。
fn cancel(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle, which: Which) -> Result<usize, Halt> {
    let Some(Object::Pipe(end)) = ctx.core().handles.get(handle) else { return Ok(0) };
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    later::cancel(dll, env, end, (process, process), which).map_err(stopped)
}

impl Cancelling for Ctx<'_, '_, Kernel32> {
    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn cancel_own(&mut self, handle: Handle) -> Result<usize, Halt> {
        let thread = self.thread();
        cancel(self, handle, Which::Thread(thread))
    }

    fn cancel_requests(&mut self, handle: Handle, overlapped: Option<Va>) -> Result<usize, Halt> {
        cancel(self, handle, overlapped.map(Which::Overlapped).absent(Absent::Omitted, Which::All))
    }
}
