//! 待たないと終わらないことのある操作 (読み書きとソケット)。まず行ってみて、待つことになれば開いたものを持って待たせ、使えるように
//! なったら出したスレッドで行い直す。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Completion, Direction, Manner, Operation, Poll, Sending, Then};

use super::perform::{Performed, negative};
use super::polling::sense;
use super::state::Window;
use crate::calls::{Failure, Service};
use crate::end::{Case, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Waits;

/// `POLLIN` と `POLLOUT`。
const READABLE: u16 = 0x1;
const WRITABLE: u16 = 0x4;
/// `IORING_CQE_F_SOCK_NONEMPTY`。
const MORE_TO_RECEIVE: u32 = 1 << 2;

/// 行ってみた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Attempt {
    /// 終わった。
    Done {
        /// 答え。
        result: i32,
        /// 答えの旗。
        flags: u32,
        /// 送ったシグナルがプロセスを終わらせる。
        killed: Option<Signal>,
    },
    /// 待たないと終わらない。`0` は移し終えた長さ。
    Blocked(u32),
}

/// 使えるのを待つ向き。
const fn awaited(operation: &Operation) -> u16 {
    match operation {
        Operation::Transfer { direction: Direction::Write, .. } | Operation::Connect { .. } | Operation::Message { sending: Sending::Send { .. } | Sending::SendMessage, .. } => WRITABLE,
        Operation::Transfer { .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Shutdown { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) => READABLE,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 輪 `number` の要求の `operation` を行う。待つことになれば待たせる。
    ///
    /// # 契約
    /// - 拒む: 持たない使い方は扱わない使い方。メモリやホストの障害はそのまま
    /// - 後: 同じシステムコールの答えと、送ったシグナルか、待つ要求 @test(uring::rings_move_bytes_like_linux) @test(uring::rings_talk_over_sockets_like_linux)
    pub(super) fn ring_attempt(&mut self, number: u64, operation: Operation, fd: i32, asked: (u64, bool)) -> Result<Performed, Failure> {
        // (始めから待つ指定は、開いていることだけを確かめる)
        if let Operation::Message { manner: Manner { poll_first: true, .. }, .. } = operation {
            return self.ring_arm(number, operation, (fd, 0), asked);
        }
        // (TCP の接続は、Linux ではすぐに成っても後で終わる。受け付けの側が先に起きる)
        let connecting = matches!(operation, Operation::Connect { .. }) && self.internet_stream(fd);
        Ok(match self.ring_try(operation, fd, None)? {
            Attempt::Done { result: 0, .. } if connecting => return self.ring_arm(number, operation, (fd, 0), asked),
            Attempt::Done { result, flags, killed } => Performed::Done { result, flags, later: Vec::new(), killed },
            Attempt::Blocked(done) => return self.ring_arm(number, operation, (fd, done), asked),
        })
    }

    /// 開いたものを持って、使えるのを待たせる。
    fn ring_arm(&mut self, number: u64, operation: Operation, (fd, done): (i32, u32), (user_data, quiet): (u64, bool)) -> Result<Performed, Failure> {
        let Ok(description) = self.disk.files.description_number(fd) else { return Ok(Performed::answered(negative(Errno::BadDescriptor))) };
        self.disk.files.hold(description).map_err(crate::calls::files::failure)?;
        let thread = self.number;
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        instance.polls.arm(Poll { user_data, events: awaited(&operation), description, held: true, quiet, thread, then: Some(Then { operation, done }) });
        Ok(Performed::Armed)
    }

    /// `operation` を記述子 `fd` で行ってみる。`resumed` は、行い直すときの移し終えた長さ。
    fn ring_try(&mut self, operation: Operation, fd: i32, resumed: Option<u32>) -> Result<Attempt, Failure> {
        let done = match resumed {
            Some(done) => done,
            None => 0,
        };
        let before = self.resumed;
        self.resumed = resumed.map(|done| Waits { case: Case::EndlessPipe, done: done.into(), until: None, input: false, opened: None, queued: 0 });
        let outcome = self.ring_call(operation, fd);
        self.resumed = before;
        let (dont_wait, continues) = match operation {
            Operation::Message { sending, manner, .. } => (manner.dont_wait, manner.wait_all && !sending.receives()),
            Operation::Transfer { direction, .. } => (false, direction == Direction::Write),
            Operation::Accept { .. } | Operation::Connect { .. } | Operation::Shutdown { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) => (false, false),
        };
        let connecting = matches!(operation, Operation::Connect { .. });
        let finished = |result| Attempt::Done { result, flags: 0, killed: None };
        let length = |moved: u64| u32::try_from(moved).map_err(|_| state("移した長さ"));
        Ok(match outcome {
            Ok(moved) => {
                let flags = self.ring_received(operation, fd);
                Attempt::Done { result: i32::try_from(moved).map_err(|_| state("輪の答えの長さ"))?, flags, killed: None }
            }
            Err(Failure::Waits(_) | Failure::Errno(Errno::Again)) if dont_wait => finished(negative(Errno::Again)),
            Err(Failure::Waits(waits)) => {
                // (送りの途中で待つことになれば、全てを送る指定が無ければ送れた分が答え)
                if waits.done > 0 && !continues && matches!(operation, Operation::Message { .. }) {
                    finished(i32::try_from(waits.done).map_err(|_| state("輪の答えの長さ"))?)
                } else {
                    Attempt::Blocked(length(waits.done)?)
                }
            }
            Err(Failure::Errno(Errno::Again)) => Attempt::Blocked(done),
            Err(Failure::Errno(Errno::InProgress)) if connecting => Attempt::Blocked(0),
            Err(Failure::Errno(Errno::AlreadyConnected)) if connecting && resumed.is_some() => finished(0),
            Err(Failure::Errno(_)) if done > 0 => finished(done.cast_signed()),
            Err(Failure::Errno(refused)) => finished(negative(refused)),
            // (SIGPIPE の既定は、EPIPE を答えに置いてから終わる)
            Err(Failure::Killed(signal @ Signal::PIPE)) => Attempt::Done { result: negative(Errno::NoReader), flags: 0, killed: Some(signal) },
            Err(other) => return Err(other),
        })
    }

    /// 同じ働きのシステムコールを行う。
    fn ring_call(&mut self, operation: Operation, fd: i32) -> Result<u64, Failure> {
        match operation {
            Operation::Transfer { direction, offset, buffer, flags, .. } => self.ring_transfer(direction, fd, offset, buffer, flags),
            Operation::Message { sending, address, length, flags, .. } => {
                let piece = (address, u64::from(length));
                match sending {
                    Sending::Send { to, to_length } => self.send_to(fd, piece, flags, (to, to_length.into())),
                    Sending::Receive => self.receive_from(fd, piece, flags, (0, 0)),
                    Sending::SendMessage => self.send_message(fd, address, flags),
                    Sending::ReceiveMessage => self.receive_message(fd, address, flags),
                }
            }
            Operation::Accept { at, size, flags, .. } => self.accept(fd, at, size, flags),
            Operation::Connect { at, length, .. } => self.connect(fd, at, length),
            Operation::Shutdown { how, .. } => self.shutdown(fd, how),
            Operation::Sync { .. } | Operation::Close { .. } | Operation::Timeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) => Err(state("待たせない操作").into()),
        }
    }

    /// 受け取りの答えの旗。6.8 は TCP の流れに内容が残っているときだけ知らせる。
    fn ring_received(&self, operation: Operation, fd: i32) -> u32 {
        let receives = matches!(operation, Operation::Message { sending, .. } if sending.receives());
        if receives && self.internet_stream(fd) && self.disk.files.queued(fd).is_some_and(|queued| queued > 0) { MORE_TO_RECEIVE } else { 0 }
    }

    /// このスレッドの出した要求のうち、使えるようになったものを新しい順に行い、答えを置く。終わらせるシグナルがあれば返す。
    ///
    /// # 契約
    /// - 拒む: 持たない使い方は扱わない使い方。メモリやホストの障害はそのまま
    /// - 後: 終わったものは待たず、答えが置かれた。行えたものがあれば `true` @test(uring::rings_talk_over_sockets_like_linux)
    pub(crate) fn ring_run(&mut self) -> Result<(bool, Option<Signal>), Failure> {
        let thread = self.number;
        let mut wanted = Vec::new();
        for (number, instance) in self.rings.instances() {
            wanted.extend(instance.polls.newest_first().filter(|poll| poll.thread == thread && poll.then.is_some()).map(|&poll| (number, poll)));
        }
        // (接続は、ほかの要求の後で起きる)
        wanted.sort_by_key(|(_, poll)| poll.then.is_some_and(|then| matches!(then.operation, Operation::Connect { .. })));
        let (mut moved, mut killed) = (false, None);
        for (number, poll) in wanted {
            let Some(then) = poll.then else { continue };
            let sensed = sense(self.rings, (&mut self.memory.space, self.disk, self.input), poll.description, poll.events)?;
            if sensed.ok_or(Failure::Unsupported(Case::RingOperation(poll.opcode())))?.happened == 0 {
                continue;
            }
            let attempt = self.ring_borrowing(&poll, then)?;
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            match attempt {
                Attempt::Blocked(done) => {
                    moved |= done != then.done;
                    instance.polls.advance(&poll, done);
                }
                Attempt::Done { result, flags, killed: signal } => {
                    moved = true;
                    killed = killed.or(signal);
                    instance.polls.take(|waiting| *waiting == poll);
                    let answer = (!poll.quiet || result < 0).then_some(Completion { user_data: poll.user_data, result, flags });
                    instance.publish(&mut Window { space: &mut self.memory.space, number }, answer.as_slice(), &[])?;
                    self.disk.files.unhold(poll.description).map_err(crate::calls::files::failure)?;
                }
            }
        }
        Ok((moved, killed))
    }

    /// 要求の持つ開いたものを指す記述子を借りて、行い直す。
    fn ring_borrowing(&mut self, poll: &Poll, then: Then) -> Result<Attempt, Failure> {
        let fd = self.disk.files.lend(poll.description).map_err(crate::calls::files::failure)?;
        let attempt = self.ring_try(then.operation, fd, Some(then.done));
        self.disk.files.unlend().map_err(crate::calls::files::failure)?;
        attempt
    }
}
