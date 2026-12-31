//! 疑似端末の読み書きと ioctl(2)。振る舞いは [`sake_tty_core::Pseudo`] と [`sake_linux_core::ttyctl`] が決める。

use kome::Instant;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Access, Create, LastLink, Open, Path, Status};
use sake_guestmem::region::Region;
use sake_linux_core::ttyctl;
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_tty_core::{End, Urgency, Wait};

use crate::calls::files::{CLOSE_ON_EXEC, NONBLOCK, failure, shown, status};
use crate::calls::transfer::{Gathered, asked};
use crate::calls::{Piece, Service, transfer};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// 一度に読む上限 (Linux の端末の読みの置き場)。
const PIECE: usize = 4096;
/// `VTIME` の単位 (0.1 秒) のナノ秒。
const DECISECOND: u64 = 100_000_000;
/// `open` の旗の `O_NOCTTY`。
const NO_CONTROLLING: u32 = 0o400;

/// 記述子の指す端末の側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Terminal {
    pub(super) number: u32,
    pub(super) end: End,
}

/// 読みの待ち方: 終わる時刻、そのときに届いていた長さ、時間の切れたか。
struct Patience {
    until: Option<Instant>,
    queued: usize,
    urgency: Urgency,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 端末から読む。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら EBADF、待たない印があって読めなければ EAGAIN、相手が閉じた元側は EIO、写せなければ EFAULT
    /// - 後: 読んだ長さ @test(terminals_behave_like_linux)
    pub(super) fn terminal_read(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
        let opened = self.disk.files.opened(fd).map_err(failure)?;
        if !opened.access.reads() {
            return Err(Errno::BadDescriptor.into());
        }
        let room = transfer(asked(pieces)).min(PIECE);
        if room == 0 {
            return Ok(0);
        }
        let nonblocking = opened.status.has(Status::NONBLOCK);
        let patience = self.terminal_patience(fd, nonblocking)?;
        let urgency = patience.urgency;
        let got = self
            .disk
            .files
            .terminal(fd, |end, pseudo| match end {
                End::Master => pseudo.master_read(room),
                End::Slave => pseudo.slave_read(room, urgency),
            })
            .map_err(failure)?
            .ok_or_else(|| state("端末でない"))?;
        match got {
            Ok(data) => self.spread(pieces, &data),
            Err(sake_tty_core::Stall::Broken) => Err(Errno::Io.into()),
            Err(sake_tty_core::Stall::Wait) if nonblocking => Err(Errno::Again.into()),
            Err(sake_tty_core::Stall::Wait) => Err(Failure::Waits(Waits { case: Case::EndlessPipe, done: 0, until: patience.until, input: false, opened: None, queued: patience.queued })),
        }
    }

    /// `VTIME` の時間の測り方。
    fn terminal_patience(&mut self, fd: i32, nonblocking: bool) -> Result<Patience, Failure> {
        let (wait, queued) = self
            .disk
            .files
            .terminal(fd, |end, pseudo| (if end == End::Slave { pseudo.patience() } else { None }, pseudo.queued(end)))
            .map_err(failure)?
            .ok_or_else(|| state("端末でない"))?;
        if nonblocking {
            return Ok(Patience { until: None, queued, urgency: Urgency::Nonblocking });
        }
        let until = match wait {
            None => None,
            Some(Wait::FromStart(tenths)) => self.deadline(Some(u64::from(tenths).saturating_mul(DECISECOND))),
            // (始めの字は限りなく待つ)
            Some(Wait::BetweenBytes(_)) if queued == 0 => None,
            Some(Wait::BetweenBytes(tenths)) => match self.resumed {
                Some(waits) if waits.queued == queued => waits.until,
                Some(_) | None => self.host.now().nanos().checked_add(u64::from(tenths).saturating_mul(DECISECOND)).map(Instant::from_nanos),
            },
        };
        let expired = until.is_some_and(|until| self.host.now().nanos() >= until.nanos());
        Ok(Patience { until, queued, urgency: if expired { Urgency::Expired } else { Urgency::Waiting } })
    }

    /// `data` を `pieces` へ順に写す。
    fn spread(&mut self, pieces: &[Piece], data: &[u8]) -> Result<u64, Failure> {
        let mut left = data;
        let mut done = 0_u64;
        for &(at, len) in pieces {
            let (part, after) = left.split_at(left.len().min(transfer(len)));
            let copied = self.memory.copy_out(at, part)?;
            done = done.saturating_add(len64(copied));
            if copied < part.len() {
                return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) };
            }
            left = after;
        }
        Ok(done)
    }

    /// 端末へ書く。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、他は [`Service::terminal_send`] の理由
    /// - 後: 書いた長さ @test(terminals_behave_like_linux)
    pub(super) fn terminal_write(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
        let Gathered { data, whole } = self.gather(pieces)?;
        if data.is_empty() && !whole {
            return Err(Errno::BadAddress.into());
        }
        self.terminal_send(fd, &data).map(len64)
    }

    /// `data` の全てを端末へ書く。待つときは、書いた分の続きから。
    ///
    /// # 契約
    /// - 拒む: 待たない印があって書けなければ EAGAIN、元側の閉じた従属側は EIO
    /// - 後: 書いた長さ @test(terminals_behave_like_linux)
    pub(super) fn terminal_send(&mut self, fd: i32, data: &[u8]) -> Result<usize, Failure> {
        let nonblocking = self.disk.files.opened(fd).map_err(failure)?.status.has(Status::NONBLOCK);
        let mut written = usize::try_from(self.done()).map_err(|_| state("写し終えた長さ"))?;
        loop {
            let rest = data.get(written..).absent(Absent::PastEnd, &[]);
            let taken = self
                .disk
                .files
                .terminal(fd, |end, pseudo| match end {
                    // (制御端末を持つプロセスは無いので、シグナルの字の知らせる相手は無い)
                    End::Master => pseudo.master_write(rest).map(|(taken, _)| taken),
                    End::Slave => pseudo.slave_write(rest),
                })
                .map_err(failure)?
                .ok_or_else(|| state("端末でない"))?;
            match taken {
                Ok(taken) => written = written.saturating_add(taken),
                Err(sake_tty_core::Stall::Broken) => return if written > 0 { Ok(written) } else { Err(Errno::Io.into()) },
                Err(sake_tty_core::Stall::Wait) if nonblocking => return if written > 0 { Ok(written) } else { Err(Errno::Again.into()) },
                Err(sake_tty_core::Stall::Wait) => {
                    return Err(Failure::Waits(Waits { case: Case::EndlessPipe, done: len64(written), until: None, input: false, opened: None, queued: 0 }));
                }
            }
            if written >= data.len() {
                return Ok(written);
            }
        }
    }

    /// 端末への ioctl(2)。
    ///
    /// # 契約
    /// - 拒む: 元側の閉じた従属側は EIO、端末に無い命令なら ENOTTY。制御端末にする命令は扱わない使い方
    /// - 後: 設定や待ち行列を、頼まれた通りに答えるか変える @test(terminals_behave_like_linux)
    pub(super) fn terminal_control(&mut self, fd: i32, Terminal { number, end }: Terminal, command: u32, at: u64) -> Result<u64, Failure> {
        let connected = self.disk.files.terminal(fd, |_, pseudo| pseudo.connected()).map_err(failure)?.ok_or_else(|| state("端末でない"))?;
        if !connected {
            return Err(Errno::Io.into());
        }
        let privileged = self.identity().user == 0;
        match command {
            // TIOCSCTTY。
            0x540E => Err(Failure::Unsupported(Case::ControllingTerminal)),
            // TIOCCONS: 特権が要る。
            0x541D if privileged => Err(Failure::Unsupported(Case::ControllingTerminal)),
            0x541D => Err(if end == End::Master { Errno::Invalid } else { Errno::NotPermitted }.into()),
            // TIOCVHANGUP: 特権が要る。
            0x5437 if privileged => Err(Failure::Unsupported(Case::ControllingTerminal)),
            0x5437 => Err(Errno::NotPermitted.into()),
            // TIOCGPTPEER。
            0x5441 => match end {
                End::Master => self.peer(number, u32::try_from(at).map_err(|_| Errno::Invalid)?),
                End::Slave => Err(Errno::Io.into()),
            },
            _ => {
                let asked = ttyctl::request(command).ok_or(Errno::NotTerminal)?;
                let mut given = vec![0; asked.takes()];
                let read = if given.is_empty() { 0 } else { self.memory.copy_in(at, &mut given)? };
                given.truncate(read);
                let answer = self.disk.files.terminal(fd, |end, pseudo| asked.perform(end, pseudo, number, at, &given)).map_err(failure)?.ok_or_else(|| state("端末でない"))??;
                if self.memory.copy_out(at, &answer)? < answer.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
            }
        }
    }

    /// 元側から従属側を開く (`TIOCGPTPEER`)。
    fn peer(&mut self, number: u32, flags: u32) -> Result<u64, Failure> {
        let access = match flags & 3 {
            0 => Access::Read,
            1 => Access::Write,
            2 => Access::ReadWrite,
            _ => return Err(Errno::Invalid.into()),
        };
        let how = Open { access, status: status(flags & NONBLOCK), create: Create::No, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: flags & CLOSE_ON_EXEC != 0, kept: 0 };
        let path = format!("/dev/pts/{number}").into_bytes();
        let fd = self.disk.files.open(Path::here(&path), how).map_err(failure)?;
        self.acquires(fd, flags)?;
        Ok(shown(fd))
    }

    /// 開いた `fd` が、呼んだプロセスの制御端末になるか。セッションの長が `O_NOCTTY` なしで従属側を開くときで、扱わない使い方。
    ///
    /// # 契約
    /// - 拒む: 制御端末になるなら扱わない使い方
    /// - 後: ならなければ何もしない @test(terminals_behave_like_linux)
    pub(super) fn acquires(&self, fd: i32, flags: u32) -> Result<(), Failure> {
        let slave = matches!(self.disk.files.terminal_of(fd).map_err(failure)?, Some((_, End::Slave)));
        let identity = self.identity();
        if slave && flags & NO_CONTROLLING == 0 && identity.process == identity.session { Err(Failure::Unsupported(Case::ControllingTerminal)) } else { Ok(()) }
    }
}
