//! ゲストのメモリの範囲から、記述子へ書く。

use sake_files::{SocketKind, Process, Told, Access, Device, Fixed, Refusal, Room, Status};
use sake_linux_core::socket::Message;
use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::{host_len, len64};
use sake_core::host::{Clock, Console, Control, Written};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use crate::calls::files::failure;
use crate::calls::{Address, Piece, Service, transfer};
use crate::disk::Port;
use crate::end::{Case, End, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};
use super::{PIPE_PIECE, Sink, Gathered, asked, whole_pieces};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// writev(2)。`count` 個の並びは `at` にある。
    ///
    /// # 契約
    /// - 拒む: 並びを使えなければその理由、書けなければ `write` の理由
    /// - 後: 書いた長さ。並びの長さが全て 0 なら、数を数える口でも 0 @test(event_counters_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u64) -> Result<u64, Failure>)]
    pub(in crate::calls) fn write_vector(&mut self, descriptor: u32, at: Address, count: u64) -> Result<u64, Failure> {
        let pieces = self.pieces(descriptor, at, count)?;
        if asked(&pieces) == 0 && self.disk.files.adds(descriptor.cast_signed()) {
            return Ok(0);
        }
        self.write(descriptor, &pieces)
    }

    /// パイプが使えないときの答え。`done` は写し終えた長さ。
    ///
    /// # 契約
    /// - 後: 待たない印があれば EAGAIN、無ければ他のプロセスが進むのを待つ @test(pipes_match_linux) @test(processes_behave_like_linux)
    pub(in crate::calls) fn blocked(&self, fd: i32, done: u64) -> Result<Failure, Failure> {
        let status = self.disk.files.opened(fd).map_err(failure)?.status;
        Ok(if status.has(Status::NONBLOCK) { Errno::Again.into() } else { Failure::Waits(Waits { case: Case::EndlessPipe, done, until: None, input: false, opened: None, queued: 0, reading: None }) })
    }

    /// `fd` を読むのを待つ。[`Service::blocked`] と同じで、つながった流れのソケットなら、待つ間の読める知らせを止める。
    ///
    /// # 契約
    /// - 後: 待たない印があれば EAGAIN @test(asynchronous_signals_match_linux)
    pub(in crate::calls) fn blocked_receiving(&self, fd: i32, done: u64) -> Result<Failure, Failure> {
        Ok(match self.blocked(fd, done)? {
            Failure::Waits(waits) => Failure::Waits(Waits { reading: self.disk.files.hushing_reader(fd), ..waits }),
            other @ (Failure::Errno(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_)) => other,
        })
    }

    /// `pieces` の内容を、`limit` バイトまで順に集める。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `End`
    /// - 後: 触れられない番地の前までの内容 @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で止まる
    #[flux_rs::spec(fn(&mut Self, &[Piece]) -> Result<Gathered, Failure>)]
    pub(in crate::calls) fn gather(&mut self, pieces: &[Piece]) -> Result<Gathered, Failure> {
        let mut left = transfer(u64::MAX);
        let mut data = Vec::new();
        for &(start, len) in pieces {
            let mut at = start;
            let mut rest = transfer(len).min(left);
            left = left.saturating_sub(rest);
            while rest > 0 {
                let mut piece = [0u8; PIPE_PIECE];
                let len = rest.min(PIPE_PIECE);
                let room = piece.get_mut(..len).ok_or_else(|| state("集める塊の長さ"))?;
                let copied = self.memory.copy_in(at, room)?;
                data.extend(piece.iter().take(copied));
                if copied < len {
                    return Ok(Gathered { data, whole: false });
                }
                at = at.wrapping_add(len64(len));
                rest = rest.saturating_sub(len);
            }
        }
        Ok(Gathered { data, whole: true })
    }

    /// 伝文のソケットの記述子か。
    pub(in crate::calls) fn datagrams(&self, fd: i32) -> bool {
        self.disk.files.socket_kind(fd).is_ok_and(|kind| kind == SocketKind::Datagram)
    }

    /// 書ける記述子の指すもの。
    pub(super) fn sink(&self, descriptor: u32) -> Result<Sink, Failure> {
        match self.disk.port(descriptor).map_err(failure)? {
            Some(Port::Output(stream)) => Ok(Sink::Host(stream)),
            Some(Port::Input) => Err(Errno::BadDescriptor.into()),
            None => {
                let access = self.disk.files.opened(descriptor.cast_signed()).map_err(failure)?.access;
                if !access.writes() {
                    return Err(Errno::BadDescriptor.into());
                }
                let fd = descriptor.cast_signed();
                match self.disk.files.told(fd) {
                    Some(Told::Name(process)) => Ok(Sink::Name(process)),
                    Some(Told::IdMap(process, file)) => Ok(Sink::IdMap(process, file)),
                    Some(Told::TimeOffsets(process)) => Ok(Sink::TimeOffsets(process)),
                    // (ログインした利用者の番号を決めると、読む内容が替わる)
                    Some(Told::Fixed(Fixed::LoginUid)) => Err(Failure::Unsupported(Case::LoginUser)),
                    // (`mem` への書き込みは先に頼みにするので、ここに来るのは `sendfile` の写す先だけ)
                    Some(Told::AddressSpace(_)) => Err(Errno::Invalid.into()),
                    // (他の OS の層が作るファイルは、特権の利用者だけが書ける向きで開ける。内容を書く使い方はまだ扱わない)
                    Some(Told::Arguments(_) | Told::Environment(_) | Told::Status(_) | Told::Report(_) | Told::Mounts(..) | Told::Maps(_) | Told::AuxiliaryVector(_) | Told::Locks | Told::Descriptor(..) | Told::Listed(_) | Told::Paging | Told::Sizes(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::Fixed(_)) | None => {
                        Ok(self.disk.files.device(fd).map_err(failure)?.map(Sink::Device).absent(Absent::NotFound, Sink::File))
                    }
                }
            }
        }
    }

    /// プロセス `process` の `comm` へ `pieces` を書く。塊ごとに一度の書き込みで、名前は最後の塊になる (Linux の `comm_write`)。
    ///
    /// # 契約
    /// - 拒む: 持ち主がもう居なければ ESRCH、呼んだプロセスでなければ EINVAL、一つ目の塊を読めなければ EFAULT
    /// - 後: 名前は塊の先頭の 15 バイトまで。書いた長さは塊の長さの合計で、位置は変わらない @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.thread, self.memory, self.disk — 読めない塊の手前まで書いて止まる
    #[flux_rs::spec(fn(&mut Self, Process, &[Piece]) -> Result<u64, Failure>)]
    pub(super) fn write_name(&mut self, process: Process, pieces: &[Piece]) -> Result<u64, Failure> {
        self.may_rename(process.0)?;
        let mut total = 0_u64;
        for &(at, len) in pieces {
            let mut text = [0_u8; 15];
            let wanted = transfer(len).min(text.len());
            let room = text.get_mut(..wanted).ok_or_else(|| state("名前の長さ"))?;
            if self.memory.copy_in(at, room)? < wanted {
                if total > 0 {
                    break;
                }
                return Err(Errno::BadAddress.into());
            }
            self.rename_thread(process.0, text.get(..wanted).ok_or_else(|| state("名前の長さ"))?);
            total = total.saturating_add(len64(transfer(len)));
        }
        // (Linux の `comm` への書き込みは、位置を進めない)
        Ok(total)
    }

    /// `pieces` を記述子 `descriptor` へ書く。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら EBADF、一つ目の塊も読めなければ EFAULT、置けなければその理由、ホストが書けなければ `End::Host`
    /// - 後: 書いた長さ @test(sort_orders_like_linux) @test(files_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u64, Failure>)]
    pub(in crate::calls) fn write(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u64, Failure> {
        let sink = self.sink(descriptor)?;
        self.reach(pieces)?;
        if let Sink::Device(device) = sink {
            return self.write_to_device(descriptor.cast_signed(), device, pieces);
        }
        if let Sink::Name(process) = sink {
            return self.write_name(process, pieces);
        }
        if let Sink::IdMap(process, file) = sink {
            return self.write_ids(process, file, pieces);
        }
        if let Sink::TimeOffsets(process) = sink {
            return self.write_offsets(process, pieces);
        }
        if sink == Sink::File && self.disk.files.counts(descriptor.cast_signed()) {
            return self.write_counter(descriptor.cast_signed(), pieces);
        }
        self.within(descriptor.cast_signed(), None, asked(pieces), Access::writes)?;
        if sink == Sink::File && self.datagrams(descriptor.cast_signed()) {
            return self.send_datagram(descriptor.cast_signed(), pieces, None, false);
        }
        if sink == Sink::File && self.disk.files.internet_endpoint(descriptor.cast_signed()).is_some() {
            return self.send_internet(descriptor.cast_signed(), pieces, Message::default());
        }
        let Gathered { mut data, whole } = self.gather(pieces)?;
        let asked = transfer(asked(pieces));
        // (待っていた書き込みは、写し終えた分の後ろから)
        let written = host_len(u32::try_from(self.done()).map_err(|_| state("写し終えた長さ"))?);
        data.drain(..written.min(data.len()));
        let asked = asked.saturating_sub(written);
        if sink == Sink::File && asked > 0 {
            self.tick();
            match self.disk.files.vacancy(descriptor.cast_signed(), asked) {
                Ok(Some(room)) => return self.write_pipe(descriptor.cast_signed(), &data, asked, room),
                Ok(None) => {}
                // (待つ前に写した分があれば、SIGPIPE が既定のままでない限りその長さが答え)
                Err(sake_files::Failure::Refused(Refusal::NoReader)) => {
                    return match self.unread() {
                        Failure::Errno(_) if self.done() > 0 => Ok(self.done()),
                        refused @ (Failure::Errno(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_) | Failure::Waits(_)) => Err(refused),
                    };
                }
                Err(other) => return Err(failure(other)),
            }
        }
        if sink == Sink::File
            && let Some(piece) = self.disk.files.socket_piece(descriptor.cast_signed())
        {
            return self.send_pieces(descriptor.cast_signed(), Gathered { data, whole }, piece, false);
        }
        if !whole {
            if let Sink::Host(_) = sink {
                data.truncate(whole_pieces(data.len()));
            }
            if data.is_empty() {
                if sink == Sink::File {
                    // (Linux は、内容を読む前に、書いた時刻を残す)
                    self.fitting(descriptor.cast_signed(), None, &[0])?;
                    self.disk.files.write_nothing(descriptor.cast_signed()).map_err(failure)?;
                }
                return Err(Errno::BadAddress.into());
            }
        }
        self.pour(descriptor, sink, &data)
    }

    /// `asked` バイトのうち触れられた `data` を、空きが `room` のパイプへ書く。
    ///
    /// # 契約
    /// - 拒む: 一杯で待たない印があれば EAGAIN、一つ目の塊も読めなければ EFAULT
    /// - 後: 書いた長さ (待つ前の分を足す)。待つ印で入り切らなければ、入る分を書いて残りを待つ @test(pipes_match_linux) @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk — 置き場所の失敗のときと、残りを待つとき
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], usize, Room) -> Result<u64, Failure>)]
    pub(super) fn write_pipe(&mut self, fd: i32, data: &[u8], asked: usize, room: Room) -> Result<u64, Failure> {
        let len = if data.len() < asked { room.whole(data.len()) } else { room.total };
        let done = self.done().saturating_add(len64(len));
        let short = len == room.total && len < asked;
        if len > 0 {
            self.disk.files.write_part(fd, data.get(..len).absent(Absent::PastEnd, data), asked).map_err(failure)?;
        }
        if short {
            match self.blocked(fd, done)? {
                Failure::Waits(waits) => return Err(Failure::Waits(waits)),
                full if done == 0 => return Err(full),
                Failure::Errno(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_) => {}
            }
        }
        if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) }
    }

    /// 組のソケットへ、集めた内容を `piece` バイトの塊で送る。受けない相手なら EPIPE で、`quiet` でなければ SIGPIPE も送る。
    ///
    /// # 契約
    /// - 拒む: 送る向きが閉じていれば EPIPE、一つ目の塊も読めなければ EFAULT
    /// - 後: 送った長さ。読めない番地に当たった塊は送らない @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk — SIGPIPE を送る
    #[flux_rs::spec(fn(&mut Self, i32, Gathered, usize, bool) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_pieces(&mut self, fd: i32, gathered: Gathered, piece: usize, quiet: bool) -> Result<u64, Failure> {
        let data = self.sendable(fd, gathered, piece, quiet)?;
        self.send(fd, &data, quiet)?;
        Ok(len64(data.len()))
    }

    /// 集めた内容のうち、流れのソケット `fd` へ送るもの。読めない番地に当たった塊は送らない。
    pub(in crate::calls) fn sendable(&mut self, fd: i32, gathered: Gathered, piece: usize, quiet: bool) -> Result<Vec<u8>, Failure> {
        let Gathered { mut data, whole } = gathered;
        // (相手が受けないことは、内容を読むより先に分かる)
        self.send(fd, &[], quiet)?;
        if !whole {
            data.truncate(data.len().checked_div(piece).absent(Absent::Empty, 0).saturating_mul(piece));
            if data.is_empty() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(data)
    }

    pub(in crate::calls) fn send(&mut self, fd: i32, data: &[u8], quiet: bool) -> Result<(), Failure> {
        match self.disk.files.write(fd, data) {
            Err(sake_files::Failure::Refused(Refusal::NoReader)) if quiet => Err(Errno::NoReader.into()),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) => Err(self.unread()),
            other => other.map_err(failure),
        }
    }

    /// `data` を `sink` へ書く。
    #[flux_rs::spec(fn(&mut Self, u32, Sink, &[u8]) -> Result<u64, Failure>)]
    pub(super) fn pour(&mut self, descriptor: u32, sink: Sink, data: &[u8]) -> Result<u64, Failure> {
        let fd = descriptor.cast_signed();
        let written = match sink {
            // (`comm` へは、システムコールの write と writev だけが書ける)
            Sink::Name(_) | Sink::IdMap(..) | Sink::TimeOffsets(_) => return Err(Errno::Invalid.into()),
            Sink::Device(Device::Null | Device::Zero | Device::Random | Device::Urandom) => data.len(),
            Sink::Device(Device::Full) => return Err(Errno::NoSpace.into()),
            Sink::Device(Device::KernelLog) => return Err(state("書くために開けない装置へ書いた").into()),
            Sink::Device(Device::Ptmx | Device::Tty | Device::Terminal(_)) => self.terminal_send(fd, data)?,
            Sink::Host(_) if data.is_empty() => 0,
            Sink::Host(stream) => {
                match self.host.write(stream, data).map_err(|error| Failure::End(End::Host(error)))? {
                    Written::All => data.len(),
                    Written::Unread => return Err(self.unread()),
                }
            }
            Sink::File => {
                let data = self.fitting(fd, None, data)?;
                self.disk.files.write(fd, data).map_err(failure)?;
                data.len()
            }
        };
        Ok(len64(written))
    }
}
