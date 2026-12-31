//! 位置を指す読み書きと、sendfile。

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::{host_len, len64};
use sake_core::host::{Clock, Console, Control};
use sake_files::{Told, Access, Device, Kind, Refusal, Shown, Status, Whence};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use crate::calls::files::{LARGE, failure};
use crate::calls::{Address, Piece, Service, transfer};
use crate::calls::time::Shape;
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::signals::{Cause, Queue, Sent};
use super::{Source, FILE_PIECE, SMALL_END, Sink, Gathered, fits};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 読み書きの終わりが 64 ビットの位置に収まるか。`at` は始める位置で、無ければ今の位置。
    ///
    /// # 契約
    /// - 拒む: `allowed` の向きに使える、位置を持つ記述子で、終わりが位置の上限を超えれば EINVAL
    /// - 後: 収まるか、後の確かめが断る記述子 @test(transfers_end_within_the_positions_as_linux)
    pub(super) fn within(&self, fd: i32, at: Option<i64>, count: u64, allowed: impl Fn(Access) -> bool) -> Result<(), Failure> {
        let Ok(now) = self.disk.files.position(fd) else { return Ok(()) };
        let usable = allowed(self.disk.files.opened(fd).map_err(failure)?.access);
        if usable && !fits(at.absent(Absent::Omitted, now), count) { Err(Errno::Invalid.into()) } else { Ok(()) }
    }

    /// 読む側の無いパイプへ書いたことの答え (SIGPIPE を送る)。
    ///
    /// # 契約
    /// - 後: シグナルが既定のままなら SIGPIPE で終わる。他は送って EPIPE @test(handlers_run_like_linux) @test(files_match_linux) @test(writing_without_a_reader_matches_linux)
    pub(in crate::calls) fn unread(&mut self) -> Failure {
        let identity = self.identity();
        match self.signals.send(&mut self.process.handlers, Signal::PIPE, Cause::Sent { process: identity.process, user: identity.user }, Queue::Thread) {
            Sent::Ends => Failure::Killed(Signal::PIPE),
            Sent::Passed | Sent::Full => Errno::NoReader.into(),
        }
    }

    /// 記述子の届く位置に収まる分の `data`。`at` は書き始める位置で、無ければ今の位置。
    pub(in crate::calls) fn fitting<'d>(&self, fd: i32, at: Option<i64>, data: &'d [u8]) -> Result<&'d [u8], Failure> {
        let opened = self.disk.files.opened(fd).map_err(failure)?;
        if data.is_empty() || opened.kept & LARGE != 0 {
            return Ok(data);
        }
        // (位置の無いもの、つまりパイプに上限は無い)
        let Ok(now) = self.disk.files.position(fd) else { return Ok(data) };
        let from = if opened.status.has(Status::APPEND) {
            let sake_files::Shown::Node(stat) = self.disk.files.stat_open(fd).map_err(failure)? else { return Ok(data) };
            i64::try_from(stat.size).map_err(|_| state("ファイルの大きさ"))?
        } else {
            at.absent(Absent::Omitted, now)
        };
        let room = SMALL_END.saturating_sub(from);
        if room <= 0 {
            return Err(Errno::TooLarge.into());
        }
        let room = host_len(u32::try_from(room).map_err(|_| state("書ける長さ"))?);
        Ok(data.get(..room).absent(Absent::PastEnd, data))
    }

    /// 位置を指す読み書きの先が装置なら、その装置。装置はどの位置も同じ。
    ///
    /// # 契約
    /// - 拒む: 装置なら、負の位置は EINVAL、`allowed` の向きに開いていなければ EBADF
    /// - 後: 装置でなければ `None` @test(devices_match_linux)
    pub(super) fn placed_device(&self, fd: i32, offset: i64, allowed: impl Fn(Access) -> bool) -> Result<Option<Device>, Failure> {
        // (開いていない記述子は、後の確かめが Linux の順で断る)
        let device = self.disk.files.device(fd).ok().flatten();
        if device.is_some() {
            if offset < 0 {
                return Err(Errno::Invalid.into());
            }
            if !allowed(self.disk.files.opened(fd).map_err(failure)?.access) {
                return Err(Errno::BadDescriptor.into());
            }
        }
        Ok(device)
    }

    /// pread64(2)。
    ///
    /// # 契約
    /// - 拒む: 負の位置なら EINVAL、位置の無いものなら ESPIPE、読めない記述子か種類ならその理由、1 バイトも写せなければ EFAULT
    /// - 後: `offset` から読んだ長さ。今の位置は変わらない @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 前の部分を写した後で止まる
    #[flux_rs::spec(fn(&mut Self, i32, Piece, i64) -> Result<u64, Failure>)]
    pub(in crate::calls) fn read_at(&mut self, fd: i32, (start, len): Piece, offset: i64) -> Result<u64, Failure> {
        self.reach(&[(start, len)])?;
        if let Some(device) = self.placed_device(fd, offset, Access::reads)? {
            return self.read_device(device, &[(start, len)]);
        }
        self.within(fd, Some(offset), len, Access::reads)?;
        let (mut at, mut from, mut rest, mut done) = (start, offset, transfer(len), 0u64);
        let mut room = vec![0; rest.min(FILE_PIECE)];
        loop {
            let wanted = room.len().min(rest);
            let piece = room.get_mut(..wanted).ok_or_else(|| state("読む塊の長さ"))?;
            let got = self.disk.files.read_at(fd, piece, from).map_err(failure)?;
            let copied = self.memory.copy_out(at, piece.get(..got).ok_or_else(|| state("読めた長さ"))?)?;
            let step = i64::try_from(copied).map_err(|_| state("塊の長さ"))?;
            (at, from) = (at.wrapping_add(len64(copied)), from.saturating_add(step));
            (rest, done) = (rest.saturating_sub(copied), done.saturating_add(len64(copied)));
            if copied < got && done == 0 {
                return Err(Errno::BadAddress.into());
            }
            if copied < wanted || rest == 0 {
                return Ok(done);
            }
        }
    }

    /// pwrite64(2)。
    ///
    /// # 契約
    /// - 拒む: 負の位置なら EINVAL、位置の無いものなら ESPIPE、書けない記述子なら EBADF、1 バイトも読めなければ EFAULT、置けなければその理由
    /// - 後: 書いた長さ。今の位置は変わらない @test(files_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, Piece, i64) -> Result<u64, Failure>)]
    pub(in crate::calls) fn write_at(&mut self, fd: i32, piece: Piece, offset: i64) -> Result<u64, Failure> {
        self.reach(&[piece])?;
        // (Linux の `comm` は位置を指して書けない。開いた向きより先に断る)
        if offset >= 0 && matches!(self.disk.files.told(fd), Some(Told::Name(_))) {
            return Err(Errno::NotSeekable.into());
        }
        if let Some(device) = self.placed_device(fd, offset, Access::writes)? {
            return self.write_device(device, &[piece]);
        }
        self.within(fd, Some(offset), piece.1, Access::writes)?;
        // (内容を読む前に、書けるかを確かめる)
        self.disk.files.write_at(fd, &[], offset).map_err(failure)?;
        let Gathered { data, whole } = self.gather(&[piece])?;
        if !whole && data.is_empty() {
            self.fitting(fd, Some(offset), &[0])?;
            self.disk.files.write_nothing(fd).map_err(failure)?;
            return Err(Errno::BadAddress.into());
        }
        let data = self.fitting(fd, Some(offset), &data)?;
        self.disk.files.write_at(fd, data, offset).map_err(failure)?;
        Ok(len64(data.len()))
    }

    /// sendfile(2)・sendfile64(2)。`offset` は読み始める位置の番地で、`wide` ならその欄は 64 ビット、他は `long`。
    ///
    /// # 契約
    /// - 拒む: 位置を読めなければ EFAULT、読めない記述子から・書けない記述子へなら EBADF、位置の無いものに位置を渡せば ESPIPE、パイプかディレクトリからか、追記の記述子へか、位置と長さの和が 64 ビットの位置を超えれば EINVAL、32 ビットの位置が上限以上なら EOVERFLOW
    /// - 後: 写した長さ。位置を渡せばそこへ終わりの位置を書いて今の位置は変えず、渡さなければ今の位置が進む @test(runtime_calls_match_linux) @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.host, self.memory — 前の部分を写した後で止まる
    #[flux_rs::spec(fn(&mut Self, u32, u32, Address, u64, bool) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_file(&mut self, to: u32, from: u32, offset: Address, count: u64, wide: bool) -> Result<u64, Failure> {
        let wide = wide || self.abi.word() == 8;
        let field = if wide { Shape::Wide } else { Shape::Long };
        let given = self.given(offset, if wide { 8 } else { 4 })?.map(|bytes| field.pair(self.abi, &bytes).0);
        let source = from.cast_signed();
        if !matches!(self.disk.files.opened(source).map_err(failure)?.access, Access::Read | Access::ReadWrite) {
            return Err(Errno::BadDescriptor.into());
        }
        let place = self.disk.files.position(source);
        if given.is_some() {
            place.map_err(failure)?;
        }
        // (今の位置も、終わりが 64 ビットの位置を超えるかを、写す先より先に確かめる)
        let from = match (given, place) {
            (Some(at), _) | (None, Ok(at)) => at,
            // (位置の無いもの。和は長さだけで確かめる)
            (None, Err(sake_files::Failure::Refused(_) | sake_files::Failure::Unmeasured(_) | sake_files::Failure::Unnamed(_) | sake_files::Failure::Broken(_))) => 0,
        };
        if from < 0 || !fits(from, count) {
            return Err(Errno::Invalid.into());
        }
        self.tick();
        let sink = self.sink(to)?;
        // 位置を 32 ビットの欄で渡すなら 2 GiB - 1 まで。
        let count = match given {
            Some(at) if !wide => match u64::try_from(i64::from(i32::MAX).saturating_sub(at)).map_err(|_| state("32 ビットの位置"))? {
                0 if count > 0 => return Err(Errno::Overflow.into()),
                left => count.min(left),
            },
            Some(_) | None => count,
        };
        let piped = sink == Sink::File && self.disk.files.queued(to.cast_signed()).is_some() && self.disk.files.socket_kind(to.cast_signed()).is_err();
        if piped {
            // (パイプへは、読む側と空きを、写す長さより先に確かめる)
            let ready = self.disk.files.ready(to.cast_signed()).map_err(failure)?;
            if ready.unread {
                return Err(self.unread());
            }
            if !ready.write {
                return Err(self.blocked(to.cast_signed(), 0)?);
            }
            if count == 0 && given.is_none() {
                return Ok(0);
            }
        }
        // (`/dev/full` は写す先にできない)
        if matches!(sink, Sink::Device(Device::Full) | Sink::Name(_)) {
            return Err(Errno::Invalid.into());
        }
        let appends = !piped && self.disk.files.opened(to.cast_signed()).map_err(failure)?.status.has(Status::APPEND);
        if appends {
            return Err(Errno::Invalid.into());
        }
        let mut source_of = Source::Kept;
        match self.disk.files.stat_open(source).map_err(failure)? {
            Shown::Node(stat) => match stat.kind {
                Kind::File => {
                    // (`/proc` の OS の層が作るもののうち、様子の一行と引数の並びは写す元にできない)
                    match self.disk.files.told_read(source) {
                        Some((Told::Arguments(_) | Told::Environment(_) | Told::Name(_) | Told::Status(_) | Told::Report(_) | Told::Maps(_), _)) => return Err(Errno::Invalid.into()),
                        Some((Told::Mounts(..) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::Fixed(_), _)) => source_of = Source::Told(self.disk.files.kept(source).ok_or_else(|| Failure::End(state("写したはずの内容が無い")))?.to_vec()),
                        None => {}
                    }
                }
                // (`/dev/null` は写す元にできない)
                // (端末も写す元にできない)
                Kind::Device(Device::Null | Device::Ptmx | Device::Tty | Device::Terminal(_)) | Kind::Fifo | Kind::Socket => return Err(Errno::Invalid.into()),
                Kind::Device(device @ (Device::Zero | Device::Full | Device::Random | Device::Urandom)) => source_of = Source::Device(device),
                // (パイプの他へなら、断っても読んだことになり、長さが 0 なら断らない)
                Kind::Directory | Kind::Link => {
                    if !piped {
                        self.disk.files.notice(source).map_err(failure)?;
                    }
                    return if count == 0 { Ok(0) } else { Err(Errno::Invalid.into()) };
                }
            },
            Shown::Pipe { .. } | Shown::Outside(_) | Shown::Anonymous => return Err(Errno::Invalid.into()),
            // (ソケットからは、読むのと同じ理由で断られる。読めるようになるのは、繋いでから)
            Shown::Socket { .. } if self.disk.files.socket_piece(source).is_some() => return Err(Failure::Unsupported(Case::SocketOperation)),
            Shown::Socket { .. } => {
                return match self.disk.files.read(source, &mut [0]) {
                    Ok(_) => Err(state("繋がっていないソケットから読めた").into()),
                    Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => Err(self.blocked(source, 0)?),
                    Err(other) => Err(failure(other)),
                };
            }
        }
        let mut at = match given {
            Some(at) => at,
            None => place.map_err(failure)?,
        };
        let (mut rest, mut done) = (transfer(count), 0u64);
        let mut room = vec![0; rest.min(FILE_PIECE)];
        while rest > 0 {
            let piece = room.get_mut(..rest.min(FILE_PIECE)).ok_or_else(|| state("写す塊の長さ"))?;
            let got = match &source_of {
                Source::Device(Device::Null | Device::Zero | Device::Full) => {
                    piece.fill(0);
                    piece.len()
                }
                Source::Device(Device::Ptmx | Device::Tty | Device::Terminal(_)) => return Err(state("端末から写した").into()),
                Source::Device(Device::Random | Device::Urandom) => {
                    self.input.random(piece).map_err(|error| Failure::End(End::Host(error)))?;
                    piece.len()
                }
                Source::Told(text) => {
                    let mut rest = usize::try_from(at).ok().and_then(|at| text.get(at..)).absent(Absent::PastEnd, &[]);
                    std::io::Read::read(&mut rest, piece).map_err(|_| state("写しを読む"))?
                }
                Source::Kept => self.disk.files.peek_at(source, piece, at).map_err(failure)?,
            };
            if got == 0 {
                break;
            }
            let piece = piece.get(..got).ok_or_else(|| state("写せた長さ"))?;
            let step = if piped {
                let from = u64::try_from(at).map_err(|_| state("ファイルの位置"))?;
                len64(self.disk.files.lay(to.cast_signed(), piece, from).map_err(failure)?)
            } else {
                match self.pour(to, sink, piece) {
                    // (書けた分があれば、その長さが答え)
                    Err(Failure::Errno(_)) if done > 0 => break,
                    Err(refused @ Failure::Errno(_)) => {
                        self.disk.files.notice(source).map_err(failure)?;
                        return Err(refused);
                    }
                    other => other?,
                }
            };
            (at, done) = (at.saturating_add(i64::try_from(step).map_err(|_| state("塊の長さ"))?), done.saturating_add(step));
            // (パイプへは、空いているページに入るだけを一度で並べて終わる)
            rest = if piped { 0 } else { rest.saturating_sub(transfer(step)) };
        }
        // (パイプへは、長さが 0 なら読んだことにならない)
        if count > 0 || !piped {
            self.disk.files.notice(source).map_err(failure)?;
        }
        if done > 0 {
            self.sent(source, to, sink)?;
        }
        if given.is_some() {
            let bytes = at.to_le_bytes();
            let bytes = bytes.get(..if wide { 8 } else { 4 }).ok_or_else(|| state("位置の欄の長さ"))?;
            if self.memory.copy_out(offset, bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
            }
        } else {
            self.disk.files.seek(source, at, Whence::Start).map_err(failure)?;
        }
        Ok(done)
    }

    /// `source` から `to` へ写したことを、ファイルの層に伝える。
    fn sent(&mut self, source: i32, to: u32, sink: Sink) -> Result<(), Failure> {
        self.disk.files.read_through(source).map_err(failure)?;
        if let Sink::Device(_) = sink {
            self.disk.files.written_through(to.cast_signed()).map_err(failure)?;
        }
        Ok(())
    }
}
