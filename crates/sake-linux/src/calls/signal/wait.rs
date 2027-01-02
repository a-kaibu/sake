//! シグナルを呼び出しで待って受け取る (`rt_sigtimedwait`)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::signal::Signal;
use sake_linux_core::signals::Cause;
use sake_linux_core::time::span;

use super::SET;
use crate::calls::Service;
use crate::calls::time::Shape;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::machine;
use crate::mman::{Failure, Waits};
use crate::run::ringing;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// rt_sigtimedwait(2)。`set` のどれかのシグナルを取り出して番号を返し、`info` (0 でなければ) へ siginfo を書く。
    /// `timeout` は待つ時間の番地 (0 なら限りなし)。
    ///
    /// # 契約
    /// - 拒む: 並びの長さが 8 でなければ EINVAL、読めなければ EFAULT、正しくない時間なら EINVAL、時間が過ぎれば EAGAIN、siginfo を書けなければ EFAULT (取り出したまま)
    /// - 後: 取り出したシグナルの番号。待つ間は、`set` のシグナルをハンドラへ配らない @test(signal_waits_match_linux)
    /// - 失敗: 変えうる self.signals, self.memory — 取り出した後で断る
    pub(in crate::calls) fn signal_wait(&mut self, (set, len): (u64, u64), info: u64, timeout: (u64, Shape)) -> Result<u64, Failure> {
        let answer = self.take_awaited(set, len, info, timeout);
        if !matches!(answer, Err(Failure::Waits(_))) {
            self.signals.stop_awaiting();
        }
        answer
    }

    fn take_awaited(&mut self, set: u64, len: u64, info: u64, timeout: (u64, Shape)) -> Result<u64, Failure> {
        // (続ける呼び出しは、始めに読んだ並びと、始めに決めた時刻まで)
        let (set, until) = match self.resumed {
            Some(waits) => (self.signals.awaited(), waits.until),
            None => self.asked_wait(set, len, timeout)?,
        };
        if let Some((number, cause)) = self.taken(set) {
            if info != 0 {
                let users = self.disk.users.view(self.process.number()).users;
                let bytes = machine::information(self.abi, number, cause, users);
                self.write_all(info, &bytes)?;
            }
            return Ok(number.into());
        }
        if until.is_some_and(|until| self.host.now() >= until) {
            return Err(Errno::Again.into());
        }
        self.signals.await_set(set);
        Err(Failure::Waits(Waits { case: Case::EndlessSignal, done: 0, until, input: false, opened: None, queued: 0, reading: None }))
    }

    /// 始めの呼び出しの、待つシグナルの並びと、待ち終える時刻 (`None` は限りなし)。
    fn asked_wait(&mut self, set: u64, len: u64, (timeout, shape): (u64, Shape)) -> Result<(u64, Option<kome::Instant>), Failure> {
        if len != SET {
            return Err(Errno::Invalid.into());
        }
        let set = self.read_all(set, 8)?.first_chunk().copied().map(u64::from_le_bytes).ok_or(Errno::BadAddress)?;
        let limit = match self.given(timeout, shape.size(self.abi))? {
            None => None,
            Some(bytes) => Some(span(shape.pair(self.abi, &bytes))?),
        };
        Ok((set & !(Signal::KILL.bit() | Signal::STOP.bit()), self.deadline(limit)))
    }

    /// `set` の残っているシグナルを一つ取り出す (古いタイマーのシグナルは捨てる)。
    fn taken(&mut self, set: u64) -> Option<(u8, Cause)> {
        let now = self.host.now().nanos();
        while let Some((signal, cause)) = self.signals.dequeue(&mut self.process.handlers, set) {
            if let Some(cause) = ringing::delivered(self.process, cause, now) {
                return Some((signal.number(), cause));
            }
        }
        None
    }
}
