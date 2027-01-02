//! io_uring_enter(2)。

use super::perform::negative;
use sake_linux_core::uring::Completion;
use super::draining::Taking;
use sake_linux_core::uring::{Admission, Drains, Position};
use sake_core::host::{Clock, Console, Control};
use kome::Instant;
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Entry, Guarding, Instants, LINK_TIMEOUT, Linkage, Taken, Timespec, Verdict, flags, judge};

use super::chain::{Issued, Link, Step, broken_chain};
use super::naming::Fetched;
use super::guarding::join;
use super::state::{Waiter, Window};
use crate::calls::{Failure, Service};
use crate::end::{Case, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Waits;

/// `IORING_ENTER_GETEVENTS`。
const GET_EVENTS: u32 = 1;
/// `IORING_ENTER_EXT_ARG`。
const EXTENDED: u32 = 1 << 3;
/// `IORING_ENTER_REGISTERED_RING`。
const REGISTERED: u32 = 1 << 4;
/// 6.8 の知る `IORING_ENTER_*`。
const KNOWN: u32 = 0x1F;
/// 登録できる輪の記述子の数 (`IO_RINGFD_REG_MAX`)。
const REGISTRY: u32 = 16;
/// `struct io_uring_getevents_arg` のバイト数。
const EXTENDED_ARGUMENT: usize = 24;
/// 1 秒のナノ秒。
const SECOND: i128 = 1_000_000_000;

/// `enter` の頼んだ待ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    /// 止めるシグナルの並びの番地。0 なら替えない。
    mask: u64,
    /// その長さ。
    length: u64,
    /// `struct __kernel_timespec` の番地。0 なら限りなし。
    time: u64,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// io_uring_enter(2)。要求を受け付けて行い、`GETEVENTS` なら溢れた答えを出し直して、答えの数を確かめる。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EINVAL・EBADF・EOPNOTSUPP・EEXIST・EFAULT。持たない操作と、答えの足りない待ちは扱わない使い方
    /// - 後: 受け付けた要求の数。無ければ 0 @test(uring::rings_behave_like_linux) @test(uring::rings_move_bytes_like_linux)
    pub(super) fn ring_enter(&mut self, arguments: [u64; 6]) -> Result<u64, Failure> {
        let answered = self.ring_entering(arguments);
        // (待ちやシグナルで終わる呼び出しも、置いた答えは知らせる)
        self.rings.announce((&mut self.memory.space, &mut self.disk.files))?;
        answered
    }

    /// [`Service::ring_enter`] の、知らせる前まで。
    fn ring_entering(&mut self, [descriptor, submit, wait, given, argument, size]: [u64; 6]) -> Result<u64, Failure> {
        let (fd, submit, wait, given) = (low32(descriptor), low32(submit), low32(wait), low32(given));
        if given & !KNOWN != 0 {
            return Err(Errno::Invalid.into());
        }
        if given & REGISTERED != 0 {
            // (輪の記述子は登録できないので、表は空)
            return Err(if fd >= REGISTRY { Errno::Invalid.into() } else { Errno::BadDescriptor.into() });
        }
        let timeout = (given & EXTENDED != 0, (argument, size));
        // (待っていた呼び出しは、要求を受け付け終えている。輪の記述子はほかのスレッドが閉じてもよい)
        if self.resumed.is_some() {
            let number = self.rings.awaited_by(self.number).ok_or(state("待っている輪が無い"))?;
            let accepted = self.done();
            return self.ring_wait(number, wait, timeout, accepted);
        }
        let number = self.ring_number(fd.cast_signed())?;
        let caller = self.number;
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let single = instance.flags & flags::SINGLE_ISSUER != 0;
        let mut accepted = 0_u32;
        if submit > 0 {
            if single && instance.submitter != caller {
                return Err(Errno::Exists.into());
            }
            accepted = self.ring_submit(number, submit)?;
            if accepted != submit {
                return Ok(accepted.into());
            }
        }
        if given & GET_EVENTS != 0 {
            return self.ring_wait(number, wait, timeout, accepted.into());
        }
        Ok(accepted.into())
    }

    /// 輪 `number` の要求を `submit` 個まで受け付けて行う。受け付けの中ですぐに出る答えは、受け付け終えてから置く。
    ///
    /// # 契約
    /// - 拒む: 持たない操作は扱わない使い方。操作がシグナルで終わらせるなら、その終わり
    /// - 後: 受け付けた数 @test(uring::rings_behave_like_linux) @test(uring::rings_time_out_like_linux)
    fn ring_submit(&mut self, number: u64, submit: u32) -> Result<u32, Failure> {
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let keep_going = instance.flags & flags::SUBMIT_ALL != 0;
        let count = submit.min(instance.ring.waiting(&mut Window { space: &mut self.memory.space, number })?);
        let (mut accepted, mut killed) = (0_u32, None);
        let (mut inline, mut later) = (Vec::new(), Vec::new());
        let (mut links, mut stop, mut taking) = (Vec::new(), false, Taking::default());
        while accepted < count && !stop {
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            let entry = match instance.ring.take(&mut Window { space: &mut self.memory.space, number })? {
                Taken::Entry(entry) => entry,
                Taken::Dropped => break,
            };
            accepted = accepted.saturating_add(1);
            let linkage = Linkage::of(entry.flags);
            let position = if links.is_empty() { Position::Head } else { Position::Member };
            let admission = self.rings.get_mut(number).ok_or(state("輪が無い"))?.draining.take(&entry, position);
            let link = self.ring_prepare(number, &entry, (linkage, admission))?;
            taking.add(match admission {
                Admission::Admitted(drains) => drains,
                Admission::Refused => Drains::No,
            });
            // (鎖の途中の誤りでは、受け付けを止めない)
            let refused = join(&mut links, link);
            stop = !keep_going && linkage == Linkage::Last && refused;
            if linkage == Linkage::Last || accepted == count {
                let issued = self.ring_chain(number, std::mem::take(&mut links), std::mem::take(&mut taking))?;
                inline.extend(issued.completion);
                later.extend(issued.later);
                killed = killed.or(issued.killed);
            }
        }
        // (輪の要求の列が壊れていれば、鎖は途中で終わる)
        if !links.is_empty() {
            let issued = self.ring_chain(number, links, taking)?;
            inline.extend(issued.completion);
            later.extend(issued.later);
            killed = killed.or(issued.killed);
        }
        let now = self.instants();
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let mut window = Window { space: &mut self.memory.space, number };
        instance.publish(&mut window, &inline, &later)?;
        killed = killed.or(self.ring_progress(now)?);
        self.ring_sweep()?;
        // (シグナルで終わるのは、受け付けた要求を全て行ってから)
        match killed {
            Some(signal) => Err(Failure::Killed(signal)),
            None => Ok(accepted),
        }
    }

    /// 要求を受け付けた形にする。時間切れの時刻は、ここで読む。
    fn ring_prepare(&mut self, number: u64, entry: &Entry, (linkage, admission): (Linkage, Admission)) -> Result<Link, Failure> {
        let judged = match admission {
            Admission::Admitted(_) => judge(entry),
            Admission::Refused => Verdict::Refused(Completion { user_data: entry.user_data, result: negative(Errno::NotSupported), flags: 0, chain: None, hidden: false }),
        };
        let verdict = self.ring_resolve(number, judged)?;
        let (verdict, schedule) = self.ring_scheduled(verdict)?;
        let (verdict, fetched) = self.ring_fetched(verdict)?;
        if let Verdict::Unheld(opcode) = verdict {
            return Err(Failure::Unsupported(Case::RingOperation(opcode)));
        }
        let guard = if entry.opcode == LINK_TIMEOUT { Guarding::Stray } else { Guarding::Bare };
        Ok(Link { verdict, fetched: Fetched { schedule, ..fetched }, hard: linkage == Linkage::Hard, guard })
    }

    /// 受け付けた鎖を始める。受け付けに失敗した要求があれば、鎖の全てを行わない。
    fn ring_chain(&mut self, number: u64, links: Vec<Link>, taking: Taking) -> Result<Issued, Failure> {
        if links.iter().any(|link| matches!(link.verdict, Verdict::Refused(_))) {
            let (completion, rest) = broken_chain(&links);
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            if !rest.is_empty() {
                instance.ready.push_back(Step::Post(rest));
            }
            return Ok(Issued { completion, ..Issued::default() });
        }
        if links.is_empty() {
            return Ok(Issued::default());
        }
        let thread = self.number;
        let Some(mut links) = self.rings.get_mut(number).ok_or(state("輪が無い"))?.hold(links, thread, taking) else { return Ok(Issued::default()) };
        let head = links.remove(0);
        self.ring_link(number, head, links)
    }

    /// 時刻の来たものと使えるようになったものの答えを置き、鎖を進める。終わらせるシグナルがあれば返す。
    pub(super) fn ring_progress(&mut self, now: Instants) -> Result<Option<Signal>, Failure> {
        let mut killed = None;
        loop {
            self.ring_settle(now)?;
            let (moved, signal) = self.ring_advance()?;
            killed = killed.or(signal);
            if !moved {
                return Ok(killed);
            }
        }
    }

    /// 溢れた答えを出し直し、`wanted` 個の答えがそろうか、時間切れが終わるか、待つ時間が過ぎるまで待つ。答えは受け付けた数
    /// `accepted` で、0 なら待ちの結果。
    ///
    /// # 契約
    /// - 拒む: 追加の引数の長さか詰め物、止めるシグナルの長さが違えば EINVAL、読めなければ EFAULT。待つ時間が過ぎて答えが一つも
    ///   無ければ ETIME。足りなければ待つ
    /// - 後: 受け付けた数 @test(uring::rings_behave_like_linux) @test(uring::rings_time_out_like_linux)
    fn ring_wait(&mut self, number: u64, wanted: u32, (extended, (argument, size)): (bool, (u64, u64)), accepted: u64) -> Result<u64, Failure> {
        let asked = match self.ring_argument(extended, argument, size) {
            Err(Failure::Errno(_)) if accepted > 0 => return Ok(accepted),
            asked => asked?,
        };
        let now = self.instants();
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let mut window = Window { space: &mut self.memory.space, number };
        instance.ring.flush(&mut window)?;
        if let Some(signal) = self.ring_progress(now)? {
            return Err(Failure::Killed(signal));
        }
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let mut window = Window { space: &mut self.memory.space, number };
        let wanted = wanted.min(instance.ring.layout().completions());
        let ready = instance.ring.ready(&mut window)?;
        let waiter = instance.waiters.get(&self.number).copied();
        let woken = waiter.is_some_and(|waiter| waiter.ended != instance.timers.ended());
        let over = waiter.and_then(|waiter| waiter.deadline).is_some_and(|deadline| deadline <= now.monotonic);
        if ready >= wanted || woken || over {
            instance.waiters.remove(&self.number);
            self.signals.unsuspend();
            return if accepted == 0 && ready == 0 && over { Err(Errno::Expired.into()) } else { Ok(accepted) };
        }
        let ended = instance.timers.ended();
        let waiter = match waiter {
            Some(waiter) => waiter,
            None => match self.ring_waiter(asked, (ended, now.monotonic)) {
                Ok(waiter) => waiter,
                Err(Failure::Errno(_)) if accepted > 0 => return Ok(accepted),
                Err(other) => return Err(other),
            },
        };
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        if waiter.deadline.is_some_and(|deadline| deadline <= now.monotonic) {
            self.signals.unsuspend();
            return if accepted == 0 && ready == 0 { Err(Errno::Expired.into()) } else { Ok(accepted) };
        }
        instance.waiters.insert(self.number, waiter);
        let input = self.ring_hears_input(number)?;
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let timer = instance.soonest(now).map(|left| now.monotonic.saturating_add(left));
        let until = match (waiter.deadline, timer) {
            (Some(deadline), Some(timer)) => Some(deadline.min(timer)),
            (deadline, timer) => deadline.or(timer),
        };
        Err(Failure::Waits(Waits { case: Case::RingWait, done: accepted, until: until.map(Instant::from_nanos), input, opened: None, queued: 0, reading: None }))
    }

    /// `enter` の追加の引数。止めるシグナルの並びの番地と長さと、待つ時間の番地。
    fn ring_argument(&mut self, extended: bool, argument: u64, size: u64) -> Result<Asked, Failure> {
        if !extended {
            return Ok(Asked { mask: argument, length: size, time: 0 });
        }
        if usize::try_from(size) != Ok(EXTENDED_ARGUMENT) {
            return Err(Errno::Invalid.into());
        }
        let bytes = self.read_all(argument, EXTENDED_ARGUMENT)?;
        let field = |at: usize| bytes.get(at..).and_then(|rest| rest.first_chunk::<8>()).map(|field| u64::from_le_bytes(*field)).ok_or(Errno::BadAddress);
        let lengths = field(8)?;
        if lengths >> 32 != 0 {
            return Err(Errno::Invalid.into());
        }
        Ok(Asked { mask: field(0)?, length: lengths, time: field(16)? })
    }

    /// 待ち始める。待つ間に止めるシグナルを替え、待つのをやめる時刻を決める。
    fn ring_waiter(&mut self, asked: Asked, (ended, monotonic): (u32, u64)) -> Result<Waiter, Failure> {
        let mask = self.waiting_mask(asked.mask, asked.length)?;
        if asked.mask != 0 && mask.is_none() {
            return Err(Errno::BadAddress.into());
        }
        let deadline = match asked.time {
            0 => None,
            // (負の時間は、すぐに過ぎる)
            at => {
                let Timespec { seconds, nanos } = self.ring_time(at)?;
                let whole = i128::from(seconds).saturating_mul(SECOND).saturating_add(i128::from(nanos));
                let length = u64::try_from(whole.max(0).min(i128::from(i64::MAX))).map_err(|_| state("待つ時間"))?;
                Some(monotonic.saturating_add(length))
            }
        };
        if let Some(mask) = mask {
            self.signals.suspend(u64::from_le_bytes(mask));
        }
        Ok(Waiter { ended, deadline })
    }
}
