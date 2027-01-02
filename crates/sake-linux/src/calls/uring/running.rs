//! 待たないと終わらないことのある操作 (読み書きとソケット)。まず行ってみて、待つことになれば開いたものを持って待たせ、使えるように
//! なったら出したスレッドで行い直す。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{BufferLength, MORE, Choice, Completion, Direction, Manner, Operation, Poll, Sending, Then};

use sake_num::{Absent, OrAbsent};
use super::chain::Tag;
use super::perform::{Performed, negative};
use super::selecting::Trying;
use super::sensing::sense;
use super::state::Window;
use crate::calls::{Failure, Framed, Service, Shot};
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
pub(super) enum Attempt {
    /// 終わった。
    Done {
        /// 答え。
        result: i32,
        /// 答えの旗。
        flags: u32,
        /// 送ったシグナルがプロセスを終わらせる。
        killed: Option<Signal>,
        /// 繰り返す要求も、これで終える (繰り返す recvmsg がソケットから 0 以下を受けた)。
        last: bool,
    },
    /// 待たないと終わらない。`0` は移し終えた長さ。
    Blocked(u32),
}

/// 使えるのを待つ向き。
const fn awaited(operation: &Operation) -> u16 {
    match operation {
        Operation::Transfer { direction: Direction::Write, .. } | Operation::Connect { .. } | Operation::Message { sending: Sending::Send { .. } | Sending::SendMessage, .. } => WRITABLE,
        Operation::Transfer { .. } | Operation::Message { .. } | Operation::Accept { .. } | Operation::Shutdown { .. } | Operation::Socket { .. } | Operation::Install { .. } | Operation::Sync { .. } | Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) => READABLE,
    }
}

/// 移した長さを、答えの値にする。
fn answer(moved: u64) -> Result<i32, Failure> {
    i32::try_from(moved).map_err(|_| state("輪の答えの長さ").into())
}

/// 待たずに終わる答え。
pub(super) const fn finished(result: i32) -> Attempt {
    Attempt::Done { result, flags: 0, killed: None, last: false }
}

/// `operation` が `failure` で終わらなかったときの扱い。`done` は前に移し終えた長さ。
fn unfinished(operation: Operation, failure: Failure, done: u32, resumed: bool) -> Result<Attempt, Failure> {
    let (mut dont_wait, mut continues, mut message) = (false, false, false);
    if let Operation::Message { manner, .. } = operation {
        (dont_wait, continues, message) = (manner.dont_wait, manner.wait_all, true);
    }
    if let Operation::Transfer { direction, .. } = operation {
        continues = direction == Direction::Write;
    }
    let connecting = matches!(operation, Operation::Connect { .. });
    match failure {
        Failure::Waits(waits) => {
            if dont_wait {
                return Ok(finished(negative(Errno::Again)));
            }
            // (送りの途中で待つことになれば、全てを送る指定が無ければ送れた分が答え)
            if waits.done > 0 && !continues && message {
                Ok(finished(answer(waits.done)?))
            } else {
                Ok(Attempt::Blocked(u32::try_from(waits.done).map_err(|_| state("移した長さ"))?))
            }
        }
        Failure::Errno(Errno::Again) if dont_wait => Ok(finished(negative(Errno::Again))),
        Failure::Errno(Errno::Again) => Ok(Attempt::Blocked(done)),
        Failure::Errno(Errno::InProgress) if connecting => Ok(Attempt::Blocked(0)),
        Failure::Errno(Errno::AlreadyConnected) if connecting && resumed => Ok(finished(0)),
        Failure::Errno(_) if done > 0 => Ok(finished(done.cast_signed())),
        Failure::Errno(refused) => Ok(finished(negative(refused))),
        // (SIGPIPE の既定は、EPIPE を答えに置いてから終わる)
        Failure::Killed(signal) if signal == Signal::PIPE => Ok(Attempt::Done { result: negative(Errno::NoReader), flags: 0, killed: Some(signal), last: false }),
        Failure::Killed(signal) => Err(Failure::Killed(signal)),
        Failure::Unsupported(case) => Err(Failure::Unsupported(case)),
        Failure::End(end) => Err(Failure::End(end)),
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 輪 `number` の要求の `operation` を行う。待つことになれば待たせる。
    ///
    /// # 契約
    /// - 拒む: 持たない使い方は扱わない使い方。メモリやホストの障害はそのまま
    /// - 後: 同じシステムコールの答えと、送ったシグナルか、待つ要求 @test(uring::rings_move_bytes_like_linux) @test(uring::rings_talk_over_sockets_like_linux)
    pub(super) fn ring_attempt(&mut self, number: u64, operation: Operation, fd: i32, tag: Tag) -> Result<Performed, Failure> {
        let operation = match self.ring_listed(operation, fd)? {
            Ok(operation) => operation,
            Err(refused) => return Ok(Performed::answered(negative(refused))),
        };
        // (始めから待つ指定は、開いていることだけを確かめる。繰り返す受け付けは、受け付けた一括の後で始める)
        if let Operation::Message { manner: Manner { poll_first: true, .. }, .. } | Operation::Accept { repeating: true, .. } = operation {
            return self.ring_arm(number, operation, (fd, 0), tag);
        }
        // (TCP の接続は、Linux ではすぐに成っても後で終わる。受け付けの側が先に起きる)
        let connecting = matches!(operation, Operation::Connect { .. }) && self.internet_stream(fd);
        let (attempt, next) = self.ring_issue(number, operation, Trying { fd, resumed: None, chain: tag.chain }, tag.user_data)?;
        Ok(match attempt {
            Attempt::Done { result: 0, .. } if connecting => return self.ring_arm(number, next, (fd, 0), tag),
            Attempt::Done { result, flags, killed, .. } => Performed::Done { result, flags, later: Vec::new(), killed },
            Attempt::Blocked(done) => return self.ring_arm(number, next, (fd, done), tag),
        })
    }

    /// 開いたものを持って、使えるのを待たせる。
    fn ring_arm(&mut self, number: u64, operation: Operation, (fd, done): (i32, u32), tag: Tag) -> Result<Performed, Failure> {
        let Ok(description) = self.disk.files.description_number(fd) else { return Ok(Performed::answered(negative(Errno::BadDescriptor))) };
        self.disk.files.hold(description).map_err(crate::calls::files::failure)?;
        let thread = self.number;
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        instance.polls.arm(Poll { user_data: tag.user_data, events: awaited(&operation), description, held: true, quiet: tag.quiet, chain: tag.chain, thread, orphaned: false, then: Some(Then { operation, done }), repeating: None });
        Ok(Performed::Armed)
    }

    /// `operation` を記述子 `fd` で行ってみる。`resumed` は、行い直すときの移し終えた長さ。
    pub(super) fn ring_tried(&mut self, number: u64, operation: Operation, fd: i32, resumed: Option<u32>) -> Result<Attempt, Failure> {
        if let Operation::Message { sending: Sending::ReceiveFramed(framing), flags, length, choice: Choice::Held { buffer, .. }, .. } = operation {
            return match self.receive_framed(fd, Framed { framing, buffer, length }, flags) {
                Ok(Shot { result, last }) => Ok(Attempt::Done { result: answer(result)?, flags: 0, killed: None, last }),
                Err(failure) => unfinished(operation, failure, 0, false),
            };
        }
        let done = resumed.absent(Absent::Omitted, 0);
        let before = self.resumed;
        self.resumed = resumed.map(|done| Waits { case: Case::EndlessPipe, done: done.into(), until: None, input: false, opened: None, queued: 0, reading: None });
        let outcome = self.ring_into(number, operation.destination(), |service| service.ring_call(operation, fd));
        self.resumed = before;
        match outcome {
            // (待たない記述子の受けは短く返るので、新しく受けた分があれば揃うまで続ける)
            Ok(moved) if u64::from(done) < moved && moved < self.ring_goal(operation, fd)? => Ok(Attempt::Blocked(u32::try_from(moved).map_err(|_| state("移した長さ"))?)),
            Ok(moved) => {
                let flags = self.ring_received(operation, fd);
                Ok(Attempt::Done { result: answer(moved)?, flags, killed: None, last: false })
            }
            Err(failure) => unfinished(operation, failure, done, resumed.is_some()),
        }
    }

    /// 同じ働きのシステムコールを行う。
    fn ring_call(&mut self, operation: Operation, fd: i32) -> Result<u64, Failure> {
        match operation {
            Operation::Transfer { direction, offset, buffer, flags, .. } => self.ring_transfer(direction, fd, offset, buffer, flags),
            Operation::Message { sending, address, length, flags, choice, .. } => {
                let piece = (address, u64::from(length));
                match sending {
                    Sending::Send { to, to_length } => self.send_to(fd, piece, flags, (to, to_length.into())),
                    Sending::Receive => self.receive_from(fd, piece, flags, (0, 0)),
                    Sending::SendMessage => self.send_message(fd, address, flags),
                    // (選んだバッファがあれば `ring_framed` で受ける)
                    Sending::ReceiveFramed(_) => Err(state("バッファの無い繰り返しの recvmsg").into()),
                    Sending::ReceiveMessage => {
                        let chosen = match choice {
                            Choice::Held { buffer, .. } => Some((buffer, u64::from(length))),
                            Choice::Address | Choice::Group(_) => None,
                        };
                        self.receive_message_into(fd, address, flags, chosen)
                    }
                }
            }
            Operation::Accept { at, size, flags, .. } => self.accept(fd, at, size, flags),
            Operation::Connect { at, length, .. } => self.connect(fd, at, length),
            Operation::Shutdown { how, .. } => self.shutdown(fd, how),
            Operation::Sync { .. } | Operation::Close { .. } | Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) | Operation::Timeout(_) | Operation::LinkTimeout(_) | Operation::TimeoutRemove { .. } | Operation::Poll { .. } | Operation::PollRemove { .. } | Operation::Cancel(_) | Operation::Buffers(_) | Operation::Socket { .. } | Operation::Install { .. } => Err(state("待たせない操作").into()),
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
            for &poll in instance.polls.newest_first() {
                if poll.thread == thread && !poll.orphaned && poll.then.is_some() {
                    wanted.push((number, poll));
                }
            }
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
            let (attempt, next) = self.ring_borrowing(number, &poll, then)?;
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            match attempt {
                Attempt::Blocked(done) => {
                    moved |= done != then.done;
                    instance.polls.advance(&poll, Then { operation: next, done });
                }
                Attempt::Done { result, flags, killed: signal, .. } => {
                    moved = true;
                    killed = killed.or(signal);
                    instance.polls.take(|waiting| *waiting == poll);
                    let answer = Completion { user_data: poll.user_data, result, flags, chain: poll.chain, hidden: poll.quiet && result >= 0 };
                    instance.publish(&mut Window { space: &mut self.memory.space, number }, &[answer], &[])?;
                    self.disk.files.unhold(poll.description).map_err(crate::calls::files::failure)?;
                }
            }
        }
        // (行い直した答えで進んだ鎖を続ける)
        let (advanced, signal) = self.ring_advance()?;
        Ok((moved || advanced, killed.or(signal)))
    }

    /// `operation` を行ってみる。繰り返す要求は、続けられる間、続きのある答えを置いて次を行う。待つか、終わるか、答えの置き場が
    /// 無くなれば返る。
    fn ring_issue(&mut self, number: u64, operation: Operation, trying: Trying, user_data: u64) -> Result<(Attempt, Operation), Failure> {
        let mut operation = operation;
        loop {
            let (attempt, next) = self.ring_try(number, operation, trying)?;
            // (繰り返す要求は、次も頼まれたとおりに選ぶ)
            let next = if operation.repeating() { operation } else { next };
            let Attempt::Done { result, flags, killed: None, last } = attempt else { return Ok((attempt, next)) };
            if last || !operation.goes_on(result) {
                return Ok((attempt, next));
            }
            // (6.8: 続けて受けるときは、並びの長さでなくバッファの長さまで受ける)
            operation = operation.narrowed(BufferLength(0));
            let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
            let mut window = Window { space: &mut self.memory.space, number };
            if instance.ring.room(&mut window)? == 0 {
                return Ok((attempt, next));
            }
            instance.publish(&mut window, &[Completion { user_data, result, flags: flags | MORE, chain: None, hidden: false }], &[])?;
        }
    }

    /// 要求の持つ開いたものを指す記述子を借りて、行い直す。
    fn ring_borrowing(&mut self, number: u64, poll: &Poll, then: Then) -> Result<(Attempt, Operation), Failure> {
        let fd = self.disk.files.lend(poll.description).map_err(crate::calls::files::failure)?;
        let attempt = self.ring_issue(number, then.operation, Trying { fd, resumed: Some(then.done), chain: poll.chain }, poll.user_data);
        self.disk.files.unlend().map_err(crate::calls::files::failure)?;
        attempt
    }
}
