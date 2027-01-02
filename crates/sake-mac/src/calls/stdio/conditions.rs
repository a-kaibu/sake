//! `pthread_cond_*` と、`fork` の前後の `pthread_atfork` の関数。待ち行列は [`sake_mac_core::condition`] が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::atfork::Moment;
use sake_mac_core::condition::{self, Queue, Waited};
use sake_mac_core::mutex::{self, Held};
use sake_mac_core::time::Timespec;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;

use super::super::{Service, Stop};
use super::Done;
use crate::end::Case;

/// 期限が過ぎた (ETIMEDOUT)。
const TIMED_OUT: u64 = 60;

/// 起こす数。
#[derive(Clone, Copy)]
pub(super) enum Wake {
    One,
    All,
}

/// 途中の `pthread_cond_timedwait`。
#[derive(Clone, Copy, Debug)]
pub(super) enum Waking {
    /// 起こされるか、`mach_absolute_time` が `until` になるまで待つ。
    Waiting { until: u64 },
    /// mutex を掛け直してから `answer` を返す。
    Relocking { answer: u64 },
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 作った条件変数の欄の番地か。
    fn condition_at(&mut self, at: u64) -> Result<bool, Stop> {
        let bytes = self.take(at, condition::BYTES)?;
        let bytes: [u8; condition::BYTES] = bytes.as_slice().try_into().map_err(|_| Stop::Unmeasured(Case::Address))?;
        Ok(condition::made(bytes))
    }

    /// `pthread_cond_init(cond, attributes)`。属性は無しだけ。
    pub(super) fn condition_made(&mut self, at: u64, attributes: u64) -> Result<u64, Stop> {
        if attributes != 0 {
            return Err(Stop::Unmeasured(Case::Locking));
        }
        self.store(at, &condition::written())?;
        self.libc.conditions.remove(&at);
        Ok(0)
    }

    /// `pthread_cond_signal` と `pthread_cond_broadcast`。
    pub(super) fn condition_woken(&mut self, at: u64, wake: Wake) -> Result<u64, Stop> {
        if !self.condition_at(at)? {
            return Err(Stop::Unmeasured(Case::Locking));
        }
        if let Some(queue) = self.libc.conditions.get_mut(&at) {
            match wake {
                Wake::One => queue.signal(),
                Wake::All => queue.broadcast(),
            }
        }
        Ok(0)
    }

    /// `pthread_cond_destroy(cond)`。
    pub(super) fn condition_gone(&mut self, at: u64) -> Result<u64, Stop> {
        if !self.condition_at(at)? || !self.libc.conditions.get(&at).is_none_or(Queue::idle) {
            return Err(Stop::Unmeasured(Case::Locking));
        }
        self.libc.conditions.remove(&at);
        self.store(at, &[0; condition::BYTES])?;
        Ok(0)
    }

    /// `pthread_cond_timedwait(cond, mutex, abstime)`。mutex を解いて待ち、戻る前に掛け直す。
    pub(super) fn condition_waited(&mut self, at: u64, lock: u64, deadline: u64) -> Result<Done, Stop> {
        let waking = match self.libc.local.waking {
            Some(waking) => waking,
            None => match self.condition_begun(at, lock, deadline)? {
                Ok(waking) => waking,
                Err(answer) => return Ok(Done::Value(answer)),
            },
        };
        let answer = match waking {
            Waking::Relocking { answer } => answer,
            Waking::Waiting { until } => {
                let expired = self.uptime() >= until;
                let thread = self.current_thread();
                let queue = self.libc.conditions.entry(at).or_default();
                match queue.answer(thread, expired) {
                    Some(Waited::Woken) => 0,
                    Some(Waited::Expired) => TIMED_OUT,
                    None => {
                        self.libc.local.waking = Some(waking);
                        return Ok(Done::Until(until));
                    }
                }
            }
        };
        self.condition_relocked(lock, answer)
    }

    /// 待ち始める: 引数を確かめ、mutex を解く。待たずに返す答えは `Err`。
    fn condition_begun(&mut self, at: u64, lock: u64, deadline: u64) -> Result<Result<Waking, u64>, Stop> {
        if !self.condition_at(at)? {
            return Err(Stop::Unmeasured(Case::Locking));
        }
        let held = self.take(deadline, 16)?;
        if held.len() < 16 {
            return Err(Stop::Unmeasured(Case::Address));
        }
        let now = self.moment();
        let Some(left) = condition::left(Timespec { seconds: i64::from_le_bytes(sake_num::field(&held, 0)), nanoseconds: i64::from_le_bytes(sake_num::field(&held, 8)) }, now) else {
            return Ok(Err(u64::from(mutex::INVALID)));
        };
        if self.mutex_unlocked(lock)? != 0 {
            return Err(Stop::Unmeasured(Case::Locking));
        }
        let thread = self.current_thread();
        self.libc.conditions.entry(at).or_default().wait(thread);
        Ok(Ok(Waking::Waiting { until: self.uptime().saturating_add(left) }))
    }

    /// mutex を掛け直して `answer` を返す。他が持っていれば、解けるまで待つ。
    fn condition_relocked(&mut self, lock: u64, answer: u64) -> Result<Done, Stop> {
        let Some(held) = self.mutex_at(lock)? else { return Err(Stop::Unmeasured(Case::Locking)) };
        match held.lock(self.current_thread()) {
            Ok(held) => {
                self.store(lock, &held.written())?;
                self.libc.local.waking = None;
                Ok(Done::Value(answer))
            }
            Err(Held::Wait) => {
                self.libc.local.waking = Some(Waking::Relocking { answer });
                Ok(Done::Blocked)
            }
            Err(Held::Refused(_)) => Err(Stop::Unmeasured(Case::Locking)),
        }
    }

    /// `fork` の前後の `moment` に `index` 番目に呼ぶ関数。無ければ 0。
    pub(super) fn fork_handler(&self, moment: Moment, index: u64) -> u64 {
        usize::try_from(index).ok().and_then(|index| self.libc.atfork.nth(moment, index)).absent(Absent::NotFound, 0)
    }
}
