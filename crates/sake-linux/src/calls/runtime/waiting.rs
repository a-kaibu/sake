//! futex(2) と、待ちの列。

use sake_linux_core::timens;
use sake_process::areas::SharedObject;
use kome::ProcessId;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::futex::{self, Deadline, Key, Operation, Order, Scope, Waiter, Waiters, Wake};
use sake_linux_core::time::span;

use crate::calls::Service;
use crate::calls::time::Shape;
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, ProcessMemory, Waits};

/// 全てのプロセスの futex の待ちの列と、起こす順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Futexes {
    pub(crate) waiters: Waiters<ProcessId>,
    pub(crate) order: Order,
}

impl Futexes {
    /// 誰も待っていない列。起こす順は `order`。
    #[must_use]
    pub fn new(order: Order) -> Futexes {
        Futexes { waiters: Waiters::default(), order }
    }
}

/// 旗の無い命令の、空間 `space` の `at` の列の鍵。分け合うマッピングの中は、そのマッピングの鍵。
pub(crate) fn shared_key<R: Region>(memory: &ProcessMemory<'_, R>, space: ProcessId, at: u64) -> Key<ProcessId> {
    match memory.layout.shared_at(at) {
        Some(SharedObject::Anonymous { maker, number }) => Key { scope: Scope::Object { maker, number }, address: at },
        // (共有メモリはプロセスごとに違う番地に置くので、組の中の位置で引く)
        Some(SharedObject::Segment(attached)) => Key { scope: Scope::Segment(attached.content), address: at.wrapping_sub(attached.base) },
        Some(SharedObject::Queue(mapped)) => Key { scope: Scope::Queue { number: mapped.number, part: mapped.part }, address: at.wrapping_sub(mapped.base) },
            Some(SharedObject::File(view)) => Key { scope: Scope::File(view.object), address: at.wrapping_sub(view.base) },
        None => Key { scope: Scope::Space(space), address: at },
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// futex(2)。待つ呼び出しは列に並び、起こされるか、期限が過ぎるか、シグナルが中断するまで進まない ([`Waits`])。
    ///
    /// # 契約
    /// - 拒む: 無い命令は ENOSYS、印の 0、4 の倍数でない番地、誤った期限は EINVAL、触れられない番地と期限は EFAULT、
    ///   値が違う待ちは EAGAIN、期限が過ぎれば ETIMEDOUT。待ちの列の付け替えと、優先度を渡す鍵は扱わない使い方
    /// - 後: 待つ命令は起こされれば 0、起こす命令は起こした数 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory, self.futexes — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u64, u32, u32, u64, u32, Shape) -> Result<u64, Failure>)]
    pub(in crate::calls) fn futex(&mut self, at: u64, op: u32, value: u32, timeout: u64, bitset: u32, shape: Shape) -> Result<u64, Failure> {
        let operation = futex::operation(futex::Asked { op, bitset })?;
        let who = self.number;
        // (続きの呼び出しは、列に並んだ後。番地も値も読み直さない)
        if let Some(waits) = self.resumed {
            return self.parked(who, waits);
        }
        let asked = match operation {
            Operation::Wait { .. } => self.asked_time(timeout, shape)?,
            Operation::Wake { .. } | Operation::Other => None,
        };
        if !at.is_multiple_of(4) {
            return Err(Errno::Invalid.into());
        }
        if !self.abi.reaches(at, 4) {
            return Err(Errno::BadAddress.into());
        }
        match operation {
            Operation::Wake { private: true, bitset } => Ok(self.wake(Key { scope: Scope::Private(self.space), address: at }, Wake { wanted: value, bitset })),
            Operation::Wake { private: false, bitset } => {
                self.word(at)?;
                Ok(self.wake(shared_key(&self.memory, self.space, at), Wake { wanted: value, bitset }))
            }
            Operation::Wait { private, bitset, deadline } => {
                if self.word(at)? != value {
                    return Err(Errno::Again.into());
                }
                let length = asked.map(|asked| match deadline {
                    Deadline::Length => asked,
                    Deadline::Monotonic => self.ahead(asked, Some(timens::Clock::Monotonic)),
                    Deadline::Realtime => self.ahead(asked, None),
                });
                let now = self.host.now().nanos();
                let until = match length {
                    Some(length) => self.deadline(Some(length.min(u64::MAX.saturating_sub(now)))),
                    None => None,
                };
                if let Some(until) = until {
                    if until.nanos() <= now {
                        return Err(Errno::TimedOut.into());
                    }
                    // (起こすプロセスが無ければ、期限まで眠るだけ)
                    if !self.others {
                        self.host.sleep_until(until);
                        return Err(Errno::TimedOut.into());
                    }
                }
                let key = if private { Key { scope: Scope::Private(self.space), address: at } } else { shared_key(&self.memory, self.space, at) };
                self.futexes.waiters.wait(key, Waiter { who, bitset });
                Err(Failure::Waits(Waits { case: Case::EndlessFutex, done: 0, until, input: false, opened: None, queued: 0, reading: None }))
            }
            Operation::Other => Err(Failure::Unsupported(Case::Futex)),
        }
    }

    /// 期限の欄 `at` の時間のナノ秒の数。番地が 0 なら `None`。読めなければ EFAULT、正しくない時間なら EINVAL。
    fn asked_time(&mut self, at: u64, shape: Shape) -> Result<Option<u64>, Failure> {
        let Some(bytes) = self.given(at, shape.size(self.abi))? else { return Ok(None) };
        Ok(Some(span(shape.pair(self.abi, &bytes))?))
    }

    /// 列に並んだ `who` の呼び出しの続き。
    fn parked(&mut self, who: u32, waits: Waits) -> Result<u64, Failure> {
        if !self.futexes.waiters.holds(who) {
            return Ok(0);
        }
        if waits.until.is_some_and(|until| self.host.now() >= until) {
            self.futexes.waiters.leave(who);
            return Err(Errno::TimedOut.into());
        }
        Err(Failure::Waits(waits))
    }

    /// `at` の 4 バイトの語。
    fn word(&mut self, at: u64) -> Result<u32, Failure> {
        let mut word = [0; 4];
        if self.memory.copy_in(at, &mut word)? < word.len() {
            return Err(Errno::BadAddress.into());
        }
        Ok(u32::from_le_bytes(word))
    }

    /// `key` の列の待ち手を起こし、起こした数を返す。
    fn wake(&mut self, key: Key<ProcessId>, wake: Wake) -> u64 {
        let Futexes { waiters, order } = &mut *self.futexes;
        waiters.wake(key, wake, order).into()
    }
}
