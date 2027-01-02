//! シグナルの呼び出し: kill・raise・sigaction・signal・sigprocmask・pthread_sigmask・sigpending・sigaltstack。
//! 届いたものをどうするかは、呼び出しの後に [`crate::run`] が配る。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::handling::{self, Action, Actions, Change, DEFAULT, Number, Offered, RESTART, deliver::Threaded};
use sake_mac_core::signal::Signal;
use sake_num::field;
use sake_process::input::Input;

use super::{Answer, DONE, Service, Stop};
use crate::end::{Case, End};

/// 読み手の無い出力の errno (EPIPE)。
const BROKEN_PIPE: u8 = 32;

/// プロセスのシグナルの状態。
#[derive(Debug, Default)]
pub struct Signals {
    /// 番号ごとの動作。
    pub(crate) actions: Actions,
    /// 今のスレッドの状態。
    pub(crate) thread: Threaded,
    /// ハンドラが戻る、libSystem の番地。
    pub(crate) trampoline: u64,
    /// libSystem の `abort` の番地。
    pub(crate) abort: u64,
    /// libdispatch がプロセスを止めるときの命令の番地。
    pub(crate) crash: u64,
    /// 他のスレッドにも及ぶ、今の呼び出しの変更。
    pub(crate) spread: Option<Spread>,
}

impl Signals {
    /// `fork` した子の状態: 動作と、呼んだスレッドのマスクとスタックを継ぎ、届いて待つものは持たない。
    pub(crate) fn forked(&self) -> Signals {
        Signals { actions: self.actions, thread: Threaded { mask: self.thread.mask, stack: self.thread.stack, ..Threaded::default() }, trampoline: self.trampoline, abort: self.abort, crash: self.crash, spread: None }
    }
}

/// 他のスレッドにも及ぶ変更。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Spread {
    /// `sigprocmask` は全てのスレッドのマスクを変える。
    Mask {
        /// 変え方。
        how: i32,
        /// 集まり。
        set: u32,
    },
    /// 捨てる動作にした番号の、待っているものを捨てる。
    Forget(Number),
    /// プロセスへ送られた番号を、止めていないスレッドのうち先に作られたもの (始めのスレッドから) へ届ける。
    Send(Number),
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 読み手の無い所へ書いた: SIGPIPE が届き、呼び出しは EPIPE で失敗する。
    pub(super) fn broken_pipe(&mut self) -> Stop {
        let Some(pipe) = Number::new(13) else { return Stop::End(End::Signaled(Signal::Pipe)) };
        let signals = &mut *self.signals;
        if signals.actions.action(pipe).handler == DEFAULT && signals.thread.mask & pipe.bit() == 0 {
            return Stop::End(End::Signaled(Signal::Pipe));
        }
        signals.thread.post(&signals.actions, pipe);
        Stop::Errno(BROKEN_PIPE)
    }

    /// 自分へシグナル `number` を送る (`kill`)。
    #[flux_rs::spec(fn(&mut Self, i32, i32) -> Result<(u64, u64), Stop>)]
    pub(super) fn kill(&mut self, pid: i32, number: i32) -> Answer {
        if pid != self.files.process().0.cast_signed() {
            return Err(Stop::Unmeasured(Case::Signal));
        }
        if number == 0 {
            return Ok(DONE);
        }
        let number = Number::new(number).ok_or(Stop::Errno(handling::INVALID))?;
        self.signals.spread = Some(Spread::Send(number));
        Ok(DONE)
    }

    /// 今のスレッドにシグナル `number` を送る (`__pthread_kill`)。
    pub(super) fn signal_self(&mut self, number: i32) -> Answer {
        if number == 0 {
            return Ok(DONE);
        }
        let number = Number::new(number).ok_or(Stop::Errno(handling::INVALID))?;
        let signals = &mut *self.signals;
        signals.thread.post(&signals.actions, number);
        Ok(DONE)
    }

    /// `struct sigaction` (ハンドラ、マスク、旗の 16 バイト)。
    fn action_at(&mut self, at: u64) -> Result<Option<Action>, Stop> {
        if at == 0 {
            return Ok(None);
        }
        let bytes = self.take(at, 16)?;
        Ok(Some(Action { handler: u64::from_le_bytes(field(&bytes, 0)), mask: u32::from_le_bytes(field(&bytes, 8)), flags: u32::from_le_bytes(field(&bytes, 12)) }))
    }

    /// 動作を置き換え、捨てる動作にしたものの待ちを捨てる。前の動作を返す。
    fn replace(&mut self, number: i32, new: Option<Action>) -> Result<Action, Stop> {
        let signals = &mut *self.signals;
        let old = signals.actions.change(number, new).map_err(Stop::Errno)?;
        if let Some(number) = Number::new(number).filter(|_| new.is_some()) {
            signals.thread.forget(&signals.actions, number);
            signals.spread = Some(Spread::Forget(number));
        }
        Ok(old)
    }

    /// `sigaction(2)`。
    pub(super) fn sigaction(&mut self, number: i32, act: u64, old: u64) -> Answer {
        let new = self.action_at(act)?;
        let was = self.replace(number, new)?;
        if old != 0 {
            let mut bytes = was.handler.to_le_bytes().to_vec();
            bytes.extend_from_slice(&was.mask.to_le_bytes());
            bytes.extend_from_slice(&was.flags.to_le_bytes());
            self.give(old, &bytes)?;
        }
        Ok(DONE)
    }

    /// `signal(3)`: 中断した呼び出しをやり直すハンドラを置き、前のハンドラを返す。
    pub(super) fn set_handler(&mut self, number: i32, handler: u64) -> Result<u64, Stop> {
        let new = Action { handler, mask: 0, flags: RESTART };
        Ok(self.replace(number, Some(new))?.handler)
    }

    /// マスクを `how` と `set` の番地の集まりで変え、前のマスクを `old` へ書く。変えた中身を返す。
    fn change_mask(&mut self, how: i32, set: u64, old: u64) -> Result<Option<u32>, Stop> {
        let was = self.signals.thread.mask;
        let set = if set == 0 { None } else { Some(u32::from_le_bytes(field(&self.take(set, 4)?, 0))) };
        if let Some(set) = set {
            self.signals.thread.mask = handling::masked(was, Change { how, set }).map_err(Stop::Errno)?;
        }
        if old != 0 {
            self.give(old, &was.to_le_bytes())?;
        }
        Ok(set)
    }

    /// `sigprocmask(2)`: プロセスの全てのスレッドのマスクを変える。
    pub(super) fn sigprocmask(&mut self, how: i32, set: u64, old: u64) -> Answer {
        if let Some(set) = self.change_mask(how, set, old)? {
            self.signals.spread = Some(Spread::Mask { how, set });
        }
        Ok(DONE)
    }

    /// `pthread_sigmask`: 今のスレッドのマスクを変え、errno の値を返す。
    pub(super) fn thread_mask(&mut self, how: i32, set: u64, old: u64) -> Result<u64, Stop> {
        match self.change_mask(how, set, old) {
            Ok(_) => Ok(0),
            Err(Stop::Errno(error)) => Ok(error.into()),
            Err(other) => Err(other),
        }
    }

    /// `sigpending(2)`。
    pub(super) fn sigpending(&mut self, set: u64) -> Answer {
        let pending = self.signals.thread.pending;
        self.give(set, &pending.to_le_bytes())?;
        Ok(DONE)
    }

    /// `sigaltstack(2)`。`stack_t` は番地、大きさ、旗の 24 バイト。
    pub(super) fn sigaltstack(&mut self, new: u64, old: u64) -> Answer {
        let was = self.signals.thread.stack;
        let new = if new == 0 { None } else { Some(self.take(new, 20)?) };
        if old != 0 {
            let mut bytes = was.sp.to_le_bytes().to_vec();
            bytes.extend_from_slice(&was.size.to_le_bytes());
            bytes.extend_from_slice(&u64::from(was.flags()).to_le_bytes());
            self.give(old, &bytes)?;
        }
        if let Some(bytes) = new {
            let (sp, size, flags) = (u64::from_le_bytes(field(&bytes, 0)), u64::from_le_bytes(field(&bytes, 8)), u32::from_le_bytes(field(&bytes, 16)));
            self.signals.thread.stack.change(Offered { sp, size, flags }).map_err(Stop::Errno)?;
        }
        Ok(DONE)
    }
}

