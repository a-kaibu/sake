//! 記述子に触れる操作を行う。中身は同じ名前のシステムコールと同じで、答えは戻り値の代わりに完了の輪へ置く。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Access, Whence};
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Buffer, Direction, Offset, Operation, TransferFlags};

use crate::calls::{Failure, Service};
use crate::end::{Case, Signal, state};
use crate::errno::Errno;
use crate::input::Input;

/// 操作を行った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Performed {
    /// 完了の答え (成功は 0 以上、失敗は負の errno)。
    pub(super) result: i32,
    /// 操作がプロセスを終わらせるシグナルを送った。答えを置いた後、呼び出しから戻る所で終わる。
    pub(super) killed: Option<Signal>,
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
    /// `operation` を行う。
    ///
    /// # 契約
    /// - 拒む: 待たないと終わらない操作は扱わない使い方 @test(a_ring_operation_that_would_wait_stops_the_run)。メモリやホストの障害はそのまま
    /// - 後: 同じシステムコールの答えと、送ったシグナル @test(uring::rings_move_bytes_like_linux)
    pub(super) fn ring_perform(&mut self, operation: Operation) -> Result<Performed, Failure> {
        let done = match operation {
            Operation::Transfer { direction, descriptor, offset, buffer, flags } => self.ring_transfer(direction, descriptor, offset, buffer, flags),
            Operation::Sync { descriptor, ranged } => self.ring_sync(descriptor, ranged),
            Operation::Close { descriptor } => self.ring_close(descriptor),
        };
        let errno = |errno: Errno| errno.number().cast_signed().wrapping_neg();
        match done {
            // (io_uring は待たない印があっても待つので、EAGAIN は答えにしない)
            Err(Failure::Errno(Errno::Again) | Failure::Waits(_)) => Err(Failure::Unsupported(Case::RingBlocked)),
            Ok(length) => Ok(Performed { result: i32::try_from(length).map_err(|_| state("輪の答えの長さ"))?, killed: None }),
            Err(Failure::Errno(refused)) => Ok(Performed { result: errno(refused), killed: None }),
            // (SIGPIPE の既定は、EPIPE を答えに置いてから終わる)
            Err(Failure::Killed(signal @ Signal::PIPE)) => Ok(Performed { result: errno(Errno::NoReader), killed: Some(signal) }),
            Err(other) => Err(other),
        }
    }

    /// read・readv・write・writev。
    fn ring_transfer(&mut self, direction: Direction, fd: i32, offset: Offset, buffer: Buffer, flags: TransferFlags) -> Result<u64, Failure> {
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
        let pieces = match buffer {
            Buffer::One { address, length } => vec![(address, u64::from(length))],
            Buffer::Vector { address, count } => self.pieces(descriptor, address, u64::from(count))?,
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
                return Err(Failure::Unsupported(Case::RingBlocked));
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
    fn ring_close(&mut self, fd: i32) -> Result<u64, Failure> {
        if self.disk.files.ring_of(fd).is_ok() {
            return Err(Errno::BadDescriptor.into());
        }
        self.disk.files.close(fd).map_err(crate::calls::files::failure)?;
        Ok(0)
    }
}
