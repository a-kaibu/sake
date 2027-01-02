//! ファイバーを Windows の実行につなぐ。中身は [`sake_kernel32_core::thread::fiber`]。

use kome::ThreadId;
use sake_kernel32_core::exception::thread::Back;
use sake_kernel32_core::thread::fiber::deleting::Records;
use sake_kernel32_core::thread::fiber::switch::{Switched, switch};
use sake_kernel32_core::thread::fiber::{self, Fibered, Running};
use sake_kernel32_core::thread::fls::Fls;
use sake_winapi::step::Halt;

use crate::end::{Broken, End};
use crate::guest::{PageLen, Va};
use crate::pe::StackSizes;
use crate::win::api::At;
use crate::win::callback::Saved;
use crate::win::ctx::Ctx;
use crate::win::kernel32::vm::Origin;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::{ended, stopped};
use crate::win::{Env, Frame, Windows};

/// プロセスのファイバー。眠る間、互換層がゲストの手続きを呼んでいる途中の続きを預かる。
pub type Fibers = fiber::Fibers<Saved>;

/// スレッドの状態が無い障害。
const GONE: Halt = Halt::Broken(Broken::State("スレッドの状態が無い"));

/// 呼び出しの文脈を、ファイバーの関数の触る所にする。
pub const fn fibered<'a, 'w, 'e>(ctx: &'a mut Ctx<'w, 'e, Kernel32>) -> &'a mut Ctx<'w, 'e, Kernel32> {
    ctx
}

/// 呼び出しの文脈を、ファイバーを消す関数の触る所にする。
pub fn records<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Records {
    ctx
}

impl Fibered for Ctx<'_, '_, Kernel32> {
    type Saved = Saved;

    fn thread(&self) -> ThreadId {
        Ctx::thread(self)
    }

    fn environment(&self) -> Result<Va, Halt> {
        self.core().threads.get(&Ctx::thread(self)).map(|entry| entry.teb).ok_or(GONE)
    }

    fn running(&mut self) -> Result<Running<'_, Saved>, Halt> {
        let thread = Ctx::thread(self);
        let entry = self.whole().0.core.threads.get_mut(&thread).ok_or(GONE)?;
        Ok(Running { cpu: &mut entry.cpu, stack: &mut entry.stack, callbacks: &mut entry.callbacks })
    }

    fn fibers(&mut self) -> &mut Fibers {
        &mut self.dll_mut().fibers
    }

    fn fls(&mut self) -> &mut Fls<ThreadId> {
        &mut self.dll_mut().fls
    }

    fn stack_sizes(&self) -> StackSizes {
        self.core().stack
    }

    fn bottom(&self) -> u32 {
        Windows::exception_gates().bottom
    }

    fn reserve(&mut self, len: PageLen) -> Result<Option<Va>, Halt> {
        needs::allocate(self, len, Origin::Stack).map(Result::ok).map_err(stopped)
    }

    fn unmap(&mut self, allocation: Va) -> Result<(), Halt> {
        needs::release(self, allocation).map_err(stopped)
    }
}

impl Windows {
    /// スレッド `thread` を、今のファイバーから記録 `target` のファイバーへ切り替える。`frame` は SwitchToFiber から戻る枠。
    pub(in crate::win) fn switch_fiber(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, target: Va) -> Result<(), End> {
        let Frame { ret, esp } = frame;
        let mut ctx = Ctx::<Kernel32>::new(self, env, At { thread, eip: ret });
        match switch(&mut ctx, Back { ret, esp }, target).map_err(|halt| ended("SwitchToFiber", halt))? {
            Switched::Run => Ok(env.kernel.continue_thread(thread)?),
            Switched::Stay => self.resume(env, thread, frame, 0),
            Switched::Raise(exception) => self.raise(env, thread, exception),
        }
    }
}
