//! 記述子に触れる操作を行う。中身は同じ名前のシステムコールと同じで、答えは戻り値の代わりに完了の輪へ置く。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Access, Whence};
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Closing, Buffer, Completion, Direction, Offset, Operation, TransferFlags};

use super::polling::Awaiting;
use super::chain::Tag;
use super::naming::Fetched;

use crate::calls::{Failure, Service};
use crate::end::{Case, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Waits;

/// 操作を行った結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Performed {
    /// 完了の答えが出た (成功は 0 以上、失敗は負の errno)。`later` は、この答えの後で置く答え。
    Done {
        /// 答え。
        result: i32,
        /// 答えの旗。
        flags: u32,
        /// 続けて置く答え。
        later: Vec<Completion>,
        /// 操作がプロセスを終わらせるシグナルを送った。答えを置いた後、呼び出しから戻る所で終わる。
        killed: Option<Signal>,
    },
    /// 受け付けに失敗した。`SUBMIT_ALL` でなければ続きは受け付けない。
    Refused(i32),
    /// 後で終わる。
    Armed,
}

impl Performed {
    /// 答えが一つだけ出た。
    pub(super) const fn answered(result: i32) -> Performed {
        Performed::Done { result, flags: 0, later: Vec::new(), killed: None }
    }
}

/// 失敗の答え。
pub(super) const fn negative(errno: Errno) -> i32 {
    errno.number().cast_signed().wrapping_neg()
}

/// 読み書きするものの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Position {
    /// 位置の無いもの (パイプ・ソケット・標準の入出力)。位置の欄は使わない。
    Stream,
    /// 位置のあるもの。
    Seekable,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 輪 `number` の要求の `operation` を行う。
    ///
    /// # 契約
    /// - 拒む: 待たないと終わらない読み書きは扱わない使い方 @test(uring::a_ring_operation_that_would_wait_stops_the_run)。メモリやホストの障害はそのまま
    /// - 後: 同じシステムコールの答えと、送ったシグナル @test(uring::rings_move_bytes_like_linux)。時間切れは待たせる @test(uring::rings_time_out_like_linux)
    pub(super) fn ring_perform(&mut self, number: u64, operation: Operation, (tag, fetched): (Tag, &Fetched)) -> Result<Performed, Failure> {
        let schedule = fetched.schedule;
        let done = match operation {
            Operation::Transfer { descriptor, .. } | Operation::Message { descriptor, .. } | Operation::Accept { descriptor, .. } | Operation::Connect { descriptor, .. } | Operation::Shutdown { descriptor, .. } => return self.ring_attempt(number, operation, descriptor, tag),
            Operation::Buffers(change) => return self.ring_buffers(number, change),
            Operation::Open { .. } | Operation::Stat { .. } | Operation::EpollControl { .. } | Operation::Names(_) => return self.ring_with_fetched(number, operation, fetched),
            Operation::Sync { descriptor, ranged } => self.ring_sync(descriptor, ranged),
            Operation::Close { target } => self.ring_close(number, target),
            Operation::Install { descriptor, on_exec } => self.ring_install_descriptor(descriptor, on_exec),
            Operation::Socket { domain, kind, protocol, into } => self.ring_into(number, into, |service| service.socket(domain, kind, protocol)),
            Operation::Poll { descriptor, events, repeating } => return self.ring_poll(number, Awaiting { descriptor, events, repeating }, tag),
            Operation::PollRemove { target, update } => return self.ring_poll_remove(number, target, update),
            Operation::Cancel(criteria) => return self.ring_cancel(number, criteria),
            // (受け付けで、直前の要求の見張りになる)
            Operation::LinkTimeout(_) => return Err(state("単独の連結の時間切れ").into()),
            Operation::Timeout(request) => {
                return match self.ring_timeout(number, request, (tag, schedule)) {
                    Ok(()) => Ok(Performed::Armed),
                    Err(Failure::Errno(refused)) => Ok(Performed::Refused(negative(refused))),
                    Err(other) => Err(other),
                };
            }
            Operation::TimeoutRemove { target, update } => {
                return match self.ring_timeout_remove(number, target, update.and_then(|update| schedule.map(|schedule| (schedule, update.linked)))) {
                    Ok(Ok(later)) => Ok(Performed::Done { result: 0, flags: 0, later: later.into_iter().collect(), killed: None }),
                    Ok(Err(missing)) => Ok(Performed::answered(negative(missing))),
                    Err(Failure::Errno(refused)) => Ok(Performed::Refused(negative(refused))),
                    Err(other) => Err(other),
                };
            }
        };
        match done {
            Ok(length) => Ok(Performed::answered(i32::try_from(length).map_err(|_| state("輪の答えの長さ"))?)),
            Err(Failure::Errno(refused)) => Ok(Performed::answered(negative(refused))),
            Err(other) => Err(other),
        }
    }

    /// read・readv・write・writev。
    pub(super) fn ring_transfer(&mut self, direction: Direction, fd: i32, offset: Offset, buffer: Buffer, flags: TransferFlags) -> Result<u64, Failure> {
        if let Buffer::Pinned { pin: Some(id), offset: at, length } = buffer {
            return self.ring_pinned(direction, fd, offset, flags, (id, at, length));
        }
        let descriptor = fd.cast_unsigned();
        let allowed: fn(Access) -> bool = match direction {
            Direction::Read => Access::reads,
            Direction::Write => Access::writes,
        };
        // (輪の記述子の読み書きは Linux では待ち続ける)
        if self.disk.files.ring_of(fd).is_ok() {
            return Err(Failure::Unsupported(Case::RingBlocked));
        }
        let position = self.ring_position(descriptor, allowed)?;
        if flags == TransferFlags::Unknown {
            return Err(Errno::NotSupported.into());
        }
        let at = match (position, offset) {
            (_, Offset::Negative) => return Err(Errno::Invalid.into()),
            (Position::Stream, Offset::Current | Offset::At(_)) | (Position::Seekable, Offset::Current) => None,
            (Position::Seekable, Offset::At(at)) => Some(at),
        };
        // (プロセスの様子から作る内容の読みは、別の道を通る)
        if direction == Direction::Read && self.disk.files.told_read(fd).is_some() {
            return Err(Failure::Unsupported(Case::RingBlocked));
        }
        // (`mem` の読み書きは全てのプロセスを持つ側が行うので、環からは扱わない)
        if self.disk.files.address_space(fd).is_some() {
            return Err(Failure::Unsupported(Case::RingBlocked));
        }
        let pieces = match buffer {
            Buffer::One { address, length } => vec![(address, u64::from(length))],
            Buffer::Vector { address, count } => self.pieces(descriptor, address, u64::from(count))?,
            // (範囲がバッファに収まらない)
            Buffer::Fixed { .. } | Buffer::Pinned { .. } => return Err(Errno::BadAddress.into()),
            // (選んだバッファは一つの範囲にして渡される)
            Buffer::Selected { .. } | Buffer::Listed { .. } => return Err(state("選んでいないバッファ").into()),
        };
        let wanted: u64 = pieces.iter().fold(0, |sum, (_, length)| sum.saturating_add(*length));
        let vector = matches!(buffer, Buffer::Vector { .. });
        if vector && wanted == 0 {
            return Ok(0);
        }
        let Some(mut from) = at else {
            let moved = match direction {
                Direction::Read => self.read(descriptor, &pieces)?,
                Direction::Write => self.write(descriptor, &pieces)?,
            };
            // (パイプやソケットへの書き込みが途中で終わると、io_uring は残りを待って書く)
            if direction == Direction::Write && position == Position::Stream && moved < wanted && self.disk.files.queued(fd).is_some() {
                return Err(Failure::Waits(Waits { case: Case::EndlessPipe, done: moved, until: None, input: false, opened: None, queued: 0, reading: None }));
            }
            return Ok(moved);
        };
        let mut total = 0_u64;
        for &(start, length) in &pieces {
            let step = match direction {
                Direction::Read => self.read_at(fd, (start, length), from),
                Direction::Write => self.write_at(fd, (start, length), from),
            };
            let moved = match step {
                Ok(moved) => moved,
                // (前の範囲で移した分があれば、その長さが答え)
                Err(Failure::Errno(_)) if total > 0 => break,
                Err(other) => return Err(other),
            };
            total = total.saturating_add(moved);
            from = from.saturating_add_unsigned(moved);
            if moved < length {
                break;
            }
        }
        Ok(total)
    }

    /// 読み書きするものの位置の有る無し。開き方が `allowed` でなければ EBADF。
    fn ring_position(&mut self, descriptor: u32, allowed: fn(Access) -> bool) -> Result<Position, Failure> {
        if self.disk.port(descriptor).map_err(crate::calls::files::failure)?.is_some() {
            return Ok(Position::Stream);
        }
        let fd = descriptor.cast_signed();
        if !allowed(self.disk.files.opened(fd).map_err(crate::calls::files::failure)?.access) {
            return Err(Errno::BadDescriptor.into());
        }
        Ok(match self.disk.files.seek(fd, 0, Whence::Current) {
            Ok(_) => Position::Seekable,
            Err(_) => Position::Stream,
        })
    }

    /// fsync と fdatasync。
    fn ring_sync(&self, fd: i32, ranged: bool) -> Result<u64, Failure> {
        self.disk.files.opened(fd).map_err(crate::calls::files::failure)?;
        if !ranged {
            return Err(Errno::Invalid.into());
        }
        self.flush(fd)
    }

    /// close。輪の記述子は閉じられない。
    fn ring_close(&mut self, number: u64, target: Closing) -> Result<u64, Failure> {
        match target {
            Closing::Descriptor(fd) => {
                if self.disk.files.ring_of(fd).is_ok() {
                    return Err(Errno::BadDescriptor.into());
                }
                self.disk.files.close(fd).map_err(crate::calls::files::failure)?;
            }
            Closing::Slot(slot) => self.ring_empty_slot(number, slot)?,
        }
        Ok(0)
    }
}
