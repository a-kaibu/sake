//! 待っている呼び出しを、シグナルが中断したときの答え。

use crate::calls::SignalCall;
use sake_num::{Absent, OrAbsent as _};
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::time::SECOND;

use super::values::answer;
use super::{Call, Interruption, Request, Service, numbers, sleep};
use crate::abi::Abi;
use crate::end::{Case, End};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Waits;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 待っていた `request` を、シグナルが中断する。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 眠りは残りの時間を書き、poll は起きたことを空にして EINTR。写し終えた分がある呼び出しはその長さ。他はやり直せる @test(handlers_run_like_linux)
    pub(crate) fn interrupted(&mut self, request: &Request) -> Result<Interruption, End> {
        let [first, second, third, fourth, ..] = request.arguments;
        let interrupted = Interruption::Answer(answer(Err(Errno::Interrupted)));
        // (追う側が居なければ、下の二つはどちらも EINTR)
        let (unhandled, sleeping) = (Interruption::Unhandled, Interruption::Sleeping);
        let waits = self.resumed.absent(Absent::Unset, Waits { case: Case::EndlessSignal, done: 0, until: None, input: false, opened: None, queued: 0, reading: None });
        let left = waits.until.map(|until| until.nanos().saturating_sub(self.host.now().nanos())).absent(Absent::Omitted, 0);
        let pair = [left / SECOND, left % SECOND];
        let rest = if waits.done > 0 { Interruption::Answer(waits.done) } else { Interruption::Restartable };
        // (相手を待っていた `open` は、記述子を閉じて、何も開かなかったことにする)
        if let Some(fd) = waits.opened {
            self.disk.files.close(fd).map_err(crate::run::broken)?;
        }
        let Some(call) = numbers::numbered(self.abi, request.number) else { return Ok(rest) };
        // (答えを待っていた `enter` は、受け付けた数か、答えがあれば 0。無ければやり直さずに EINTR)
        if matches!(call, Call::Ring(_)) {
            let ready = self.ring_leave()?;
            return Ok(if waits.done > 0 || ready { Interruption::Answer(waits.done) } else { interrupted });
        }
        // (範囲の鍵の待ちをやめたので、行き詰まりを探すときに通らない)
        self.disk.files.stop_waiting();
        // (rt_sigtimedwait は、動作が何であってもやり直さない)
        if matches!(call, Call::Signal(SignalCall::Wait(_))) {
            self.signals.stop_awaiting();
            return Ok(interrupted);
        }
        // (System V IPC の呼び出しは、動作が何であってもやり直さない)
        if matches!(call, Call::Message(_) | Call::Semaphore(_)) {
            self.ipc.of_mut(self.number).forget(self.number);
            // (伝文の列の待ちはハンドラが無ければやり直すが、セマフォの待ちは EINTR)
            return Ok(if matches!(call, Call::Message(_)) { unhandled } else { interrupted });
        }
        // (待ちの列から抜ける。期限を付けた待ちは、やり直さない)
        if matches!(call, Call::Futex(_)) {
            self.futexes.waiters.leave(self.number);
            return Ok(if waits.until.is_some() { sleeping } else { rest });
        }
        // (残りの時間は、長さで待つ呼び出しだけが書く。書けない番地でも、答えは同じ)
        if matches!(call, Call::Sleep) {
            self.remaining(second, self.abi.encode(&pair))?;
        } else if matches!(call, Call::SleepClock | Call::SleepClock64) {
            if low32(second) & sleep::UNTIL == 0 {
                let wide = matches!(call, Call::SleepClock64);
                let bytes = if wide { Abi::Arm64.encode(&pair) } else { self.abi.encode(&pair) };
                self.remaining(fourth, bytes)?;
            }
        } else if matches!(call, Call::Poll | Call::PollFor(_)) {
            self.forget_events(first, low32(second))?;
            if let Call::PollFor(shape) = call && waits.until.is_some() {
                self.memory.copy_out(third, &shape.encode(self.abi, &pair))?;
            }
        } else if let Call::Select(form) = call {
            // (集合はそのままで、残りの時間だけを書く)
            if waits.until.is_some() && request.arguments[4] != 0 {
                self.memory.copy_out(request.arguments[4], &form.remaining(left))?;
            }
        } else if !matches!(call, Call::Signal(SignalCall::Suspend | SignalCall::OldSuspend | SignalCall::Pause) | Call::EpollWait | Call::EpollPwait) {
            return Ok(rest);
        }
        let relative = matches!(call, Call::SleepClock | Call::SleepClock64) && low32(second) & sleep::UNTIL == 0;
        Ok(if relative || matches!(call, Call::Sleep | Call::Poll) {
            sleeping
        } else if matches!(call, Call::EpollWait | Call::EpollPwait) {
            interrupted
        } else {
            unhandled
        })
    }

    /// 残りの時間の並び `bytes` を `at` へ書く (`at` が 0 なら書かない)。
    fn remaining(&mut self, at: u64, bytes: Vec<u8>) -> Result<(), End> {
        if at != 0 {
            self.memory.copy_out(at, &bytes)?;
        }
        Ok(())
    }
}
