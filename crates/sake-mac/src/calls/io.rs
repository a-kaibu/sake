//! 読み書き・位置・記述子の操作と、ゲストのメモリとの受け渡し。

use sake_core::host::{Clock, Console, Written};
use sake_files::store::Store;
use sake_files::{Refusal, Shown, Whence, Status};
use sake_guestmem::region::Region;
use sake_mac_core::vectors::Buffers;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::{Arrival, Input, Span};

use super::{Answer, DONE, PIECE, Service, Stop, TRANSFER_MAX, BAD_ADDRESS, NOT_TERMINAL, COMMANDS, int, signed, stamp};
use crate::end::{Case, End};
use crate::flags;
use crate::mman::room;
use crate::transfer::{self, Sink};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `data` をゲストの `at` へ書き、長さを答える。
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<(u64, u64), Stop>)]
    pub(super) fn give(&mut self, at: u64, data: &[u8]) -> Answer {
        if self.memory.copy_out(self.files, at, data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok((sake_mem::guest::len64(data.len()), 0))
    }

    /// ゲストの `at` から `size` バイト。触れられない番地に当たれば、その前まで。
    #[flux_rs::spec(fn(&mut Self, u64, usize) -> Result<Vec<u8>, Stop>)]
    pub(super) fn take(&mut self, at: u64, size: usize) -> Result<Vec<u8>, Stop> {
        let mut data = Vec::new();
        while data.len() < size {
            let done = data.len();
            room(&mut data, size.min(done.saturating_add(PIECE)))?;
            let piece = data.get_mut(done..).absent_default(Absent::PastEnd);
            let asked = piece.len();
            let copied = self.memory.copy_in(self.files, at.wrapping_add(sake_mem::guest::len64(done)), piece)?;
            if copied < asked {
                data.truncate(done.saturating_add(copied));
                break;
            }
        }
        Ok(data)
    }

    /// 記述子が指す外の口。
    pub(super) fn outside(&self, fd: i32) -> Result<Option<u32>, Stop> {
        Ok(match self.files.stat_open(fd)? {
            Shown::Outside(outside) => Some(outside),
            Shown::Node(_) | Shown::Pipe { .. } | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => None,
        })
    }

    /// 読む (`read`・`pread`)。
    #[flux_rs::spec(fn(&mut Self, i32, &Buffers, Option<i64>) -> Result<(u64, u64), Stop>)]
    pub(super) fn read(&mut self, fd: i32, buffers: &Buffers, offset: Option<i64>) -> Answer {
        let count = buffers.total();
        length(count)?;
        // (外の口で読めるのは標準入力だけ)
        if offset.is_none() && self.outside(fd)?.is_some() && self.files.opened(fd)?.access.reads() {
            return self.read_input(buffers);
        }
        // (ソケットの読みは、旗の無い recv)
        if offset.is_none() && self.files.socket_facts(fd).is_ok() {
            return self.receive(fd, buffers, 0, (0, 0));
        }
        // 今読める長さ (一バイトは残し、空なら空としての答えを層から受け取る) までだけ用意する。
        let ready = match self.files.stat_open(fd)? {
            Shown::Node(stat) => stat.size,
            Shown::Pipe { waiting, .. } => sake_mem::guest::len64(waiting),
            Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => 0,
        };
        let mut out = Vec::new();
        room(&mut out, length(count.min(ready.max(1)))?)?;
        let got = match offset {
            None => self.read_here(fd, &mut out)?,
            Some(offset) => self.files.read_at(fd, &mut out, offset)?,
        };
        out.truncate(got);
        if offset.is_none() {
            return self.give_all(buffers, &out);
        }
        if self.scatter(buffers, &out)? < got { Err(Stop::Errno(BAD_ADDRESS)) } else { Ok((sake_mem::guest::len64(got), 0)) }
    }

    /// 記述子から読む。空のパイプは、待つ記述子なら、他が書くか閉じるまで待つ。
    pub(super) fn read_here(&mut self, fd: i32, out: &mut [u8]) -> Result<usize, Stop> {
        match self.files.read(fd, out) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if !self.files.opened(fd)?.status.has(Status::NONBLOCK) => Err(Stop::Blocked),
            other => Ok(other?),
        }
    }

    /// 標準入力を読む。パイプと同じく、届いている分だけを渡し、何も届いていなければ届くか終わるまで待つ。
    #[flux_rs::spec(fn(&mut Self, &Buffers) -> Result<(u64, u64), Stop>)]
    pub(super) fn read_input(&mut self, buffers: &Buffers) -> Answer {
        let count = length(buffers.total())?;
        let now = stamp(self.host.wall());
        if count == 0 {
            // (何も頼まなくても、読もうとした時刻は残る)
            self.pipe.times(now);
            self.pipe.read = now;
            return Ok(DONE);
        }
        let data = self.arrived(count)?;
        // (全てを写せなければ、何も読んでいない。写せた所までは書いてある)
        if self.scatter(buffers, &data)? < data.len() {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        self.drain(data.len())?;
        Ok((sake_mem::guest::len64(data.len()), 0))
    }

    /// 標準入力に届いている分の先頭 `count` バイトまで (取り去らない)。何も届いていなければ待つ。終わっていれば空。
    pub(super) fn arrived(&mut self, count: usize) -> Result<Vec<u8>, Stop> {
        let now = stamp(self.host.wall());
        self.pipe.times(now);
        self.pipe.read = now;
        if self.input.wait(Some(Span::from_nanos(0))).map_err(End::Host)? == Arrival::Nothing {
            return Err(Stop::Wait);
        }
        let arrived = self.input.arrived().map_err(End::Host)?;
        if !arrived.is_empty() {
            self.pipe.seen(now);
        }
        Ok(arrived.get(..count).absent(Absent::PastEnd, arrived).to_vec())
    }

    /// 届いている分の先頭から `done` バイトを取り去る。
    pub(super) fn drain(&mut self, done: usize) -> Result<(), Stop> {
        let whole = done == self.input.arrived().map_err(End::Host)?.len();
        self.pipe.drained = whole;
        self.input.consume(done);
        Ok(())
    }

    /// 書く (`write`・`pwrite`)。
    #[flux_rs::spec(fn(&mut Self, i32, &Buffers, Option<i64>) -> Result<(u64, u64), Stop>)]
    pub(super) fn write(&mut self, fd: i32, buffers: &Buffers, offset: Option<i64>) -> Answer {
        let count = buffers.total();
        let size = length(count)?;
        // (pwrite の位置 -1 は、記述子を見る前に断る)
        if offset == Some(-1) {
            return Err(Refusal::Invalid.into());
        }
        // (ソケットの書きは、旗の無い send)
        if offset.is_none() && self.files.socket_facts(fd).is_ok() {
            return self.send(fd, buffers, 0, (0, 0));
        }
        let outside = if offset.is_none() { self.outside(fd)? } else { None };
        let writes = self.files.opened(fd)?.access.writes();
        // (書けない記述子は、番地より先に断る)
        let data = if writes { self.gather(buffers)? } else { Vec::new() };
        let cut = writes && data.len() < size;
        // (二つ以上の番地の一部に触れられないとき、パイプは何も書かず、ファイルは触れられる前の分を書いて失敗する。
        // 他の行き先は確かめていない)
        if cut && buffers.spans().len() > 1 {
            match self.files.stat_open(fd)? {
                Shown::Pipe { .. } => return Err(Stop::Errno(BAD_ADDRESS)),
                Shown::Node(_) => {
                    self.files.write(fd, &data)?;
                    return Err(Stop::Errno(BAD_ADDRESS));
                }
                Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => return Err(Stop::Unmeasured(Case::Address)),
            }
        }
        match transfer::sink(outside, offset, writes, cut)? {
            Sink::Host(stream) => {
                self.pipe.send(stamp(self.host.wall()));
                if self.host.write(stream, &data).map_err(End::Host)? == Written::Unread {
                    return Err(self.broken_pipe());
                }
            }
            Sink::Here => match self.files.write(fd, &data) {
                Err(sake_files::Failure::Refused(Refusal::NoReader) | sake_files::Failure::Unmeasured(sake_files::Case::NoReader)) => return Err(self.broken_pipe()),
                other => other?,
            },
            Sink::At(offset) => self.files.write_at(fd, &data, offset)?,
        }
        if cut {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        Ok((count, 0))
    }

    /// 位置を動かす (`lseek`)。
    #[flux_rs::spec(fn(&mut Self, i32, i64, i32) -> Result<(u64, u64), Stop>)]
    pub(super) fn seek(&mut self, fd: i32, offset: i64, whence: i32) -> Answer {
        let Some(whence) = transfer::whence(whence) else {
            // (位置 0 だけ進めるのは、位置を変えない)
            self.files.seek(fd, 0, Whence::Current)?;
            return Err(Refusal::Invalid.into());
        };
        Ok(signed(self.files.seek(fd, offset, whence)?))
    }

    /// 記述子の操作 (`fcntl`)。
    #[flux_rs::spec(fn(&mut Self, i32, i32, u64) -> Result<(u64, u64), Stop>)]
    pub(super) fn fcntl(&mut self, fd: i32, command: i32, value: u64) -> Answer {
        match command {
            0 | 67 => Ok(signed(self.files.duplicate(fd, int(value).., command == 67)?.into())),
            1 => Ok((self.files.closes_on_exec(fd)?.into(), 0)),
            2 => Ok(self.files.set_close_on_exec(fd, value & 1 != 0).map(|()| DONE)?),
            3 => Ok((flags::shown(self.files.opened(fd)?).into(), 0)),
            4 => Ok(self.files.set_status(fd, flags::set(value)).map(|()| DONE)?),
            _ => match self.files.stat_open(fd)? {
                Shown::Node(_) if command > COMMANDS => Err(Stop::Errno(NOT_TERMINAL)),
                Shown::Pipe { .. } if command > COMMANDS => Err(Refusal::BadDescriptor.into()),
                Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => Err(Stop::Unmeasured(Case::Command)),
            },
        }
    }
}

/// 一度に読み書きする長さ。
///
/// # 契約
/// - 拒む: 上限を超えれば EINVAL @test(a_transfer_takes_only_what_is_there)
/// - 後: `count`
pub(super) fn length(count: u64) -> Result<usize, Stop> {
    match usize::try_from(count) {
        Ok(size) if count <= TRANSFER_MAX => Ok(size),
        Ok(_) | Err(_) => Err(Refusal::Invalid.into()),
    }
}
