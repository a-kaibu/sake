//! 読み書き: 記述子と、ゲストのメモリの範囲の間で写す。

use sake_files::SocketKind;
use sake_linux_core::socket::Message;
use std::collections::VecDeque;

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::{host_len, len64};
use sake_core::host::{Clock, Console, Control, Stream, Written};
use sake_cpu::alu::low32;
use sake_files::{Process, Told};
use sake_files::store::Store;
use sake_files::{Access, Device, Kind, Refusal, Room, Shown, Stat, Status, Whence};
use sake_guestmem::region::Region;

use crate::abi::Abi;
use crate::calls::files::{LARGE, failure};
use crate::calls::{Address, ToldRead, Piece, Service, TRANSFER_LIMIT, transfer};
use crate::calls::time::Shape;
use crate::disk::Port;
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::input::{Arrival, Input, Span};
use crate::mman::{Direction, FileMap, Failure, MACHINE_MEMORY, Mapping, Waits};
use crate::signals::{Cause, Queue, Sent};

/// sendfile の写す元の内容。
enum Source {
    /// 置き場所のファイル。
    Kept,
    /// 内容を作る装置。
    Device(Device),
    /// OS の層が作った `/proc` のファイルの内容。
    Told(Vec<u8>),
}

/// readv・writev の並びの数の上限 (UIO_MAXIOV)。
const VECTOR_LIMIT: u32 = 1024;
/// パイプが一度に写す長さ。途中で触れられない番地に当たると、写し終えたこの長さの倍数だけが転送される。
const PIPE_PIECE: usize = 4096;
/// 数を数える口の、読み書き一つの長さ。
const COUNT_LEN: u64 = 8;
/// ファイルを一度に写す長さ。
const FILE_PIECE: usize = 1 << 16;
/// `O_LARGEFILE` の無い記述子で届く、最も大きい位置 (MAX_NON_LFS)。
pub(super) const SMALL_END: i64 = 0x7FFF_FFFF;

/// 書ける記述子の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sink {
    /// 装置。
    Device(Device),
    /// 標準出力か標準エラー。
    Host(Stream),
    /// ファイルか、ゲストの作ったパイプ。
    File,
    /// プロセスの名前 (`/proc/<番号>/comm`)。
    Name(Process),
}

/// 集めたゲストの内容。
pub(super) struct Gathered {
    pub(super) data: Vec<u8>,
    /// 途中で触れられない番地に当たらなかったか。
    pub(super) whole: bool,
}

/// 頼まれた長さの合計。
fn asked(pieces: &[Piece]) -> u64 {
    pieces.iter().fold(0, |sum, (_, len)| sum.saturating_add(*len))
}

/// 位置 `at` から `count` バイトの終わりが、64 ビットの位置に収まるか。
///
/// # 契約
/// - 後: 長さと、和が、符号つきの 64 ビットに収まれば真 @test(transfers_end_within_the_positions_as_linux)
fn fits(at: i64, count: u64) -> bool {
    i64::try_from(count).is_ok_and(|count| at.checked_add(count).is_some())
}

/// 写し終えた `done` バイトのうち、パイプが転送したことにする長さ (塊の倍数)。
#[flux_rs::spec(fn(usize[@n]) -> usize{v: v <= n})]
const fn whole_pieces(done: usize) -> usize {
    done.saturating_sub(done % PIPE_PIECE)
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 記述子 `descriptor` を対応づけるときの、指すもの。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 標準の入出力は向き、他はファイル @test(memory_calls_match_linux)
    pub(super) fn mappable(&self, descriptor: u32, offset: u64) -> Option<Direction> {
        let port = self.disk.port(descriptor).ok()?;
        Some(match port {
            Some(Port::Input) => Direction::Read,
            Some(Port::Output(_)) => Direction::Write,
            None => {
                let fd = descriptor.cast_signed();
                if self.disk.files.counts(fd) {
                    return Some(Direction::Counter);
                }
                match self.disk.files.device(fd).ok()? {
                    Some(device) => {
                        let access = self.disk.files.opened(fd).ok()?.access;
                        Direction::Device { zero: device == Device::Zero, reads: access.reads(), writes: access.writes(), shifted: offset != 0 }
                    }
                    None => match self.disk.files.stat_open(fd) {
                        Ok(Shown::Node(Stat { kind: Kind::File, .. })) => Direction::Regular { reads: self.disk.files.opened(fd).ok()?.access.reads() },
                        // ディレクトリは内容を対応づけられないので、読むだけの端と同じ答え (ENODEV)。
                        Ok(Shown::Node(Stat { kind: Kind::Directory, .. })) => Direction::Read,
                        _ => Direction::File,
                    },
                }
            }
        })
    }

    /// mmap2(2) と mmap(2)。普通のファイルの `MAP_PRIVATE` は内容を読んで置き、他は [`ProcessMemory::map`] が決める。
    ///
    /// # 契約
    /// - 拒む: [`ProcessMemory::map`] と [`Service::map_regular`] と同じ
    /// - 後: 対応づけた番地 @test(file_mappings_match_linux)
    pub(super) fn map_memory(&mut self, request: FileMap) -> Result<u64, Failure> {
        let file = self.mappable(request.descriptor, request.offset);
        if matches!(file, Some(Direction::Regular { .. })) && request.mapping() == Mapping::PrivateFile {
            return self.map_regular(request);
        }
        let FileMap { at, len, bits, flags, .. } = request;
        self.memory.map(at, len, bits, flags, file)
    }

    /// 普通のファイルの `MAP_PRIVATE`。`offset` はファイルの中の位置。
    ///
    /// # 契約
    /// - 拒む: 読めるように開いていなければ EACCES、位置がファイルの位置に収まらなければ EOVERFLOW。他は [`ProcessMemory::map_file`] と同じ
    /// - 後: 対応づけた番地 @test(file_mappings_match_linux)
    pub(super) fn map_regular(&mut self, request: FileMap) -> Result<u64, Failure> {
        let FileMap { len, descriptor, offset, .. } = request;
        let fd = descriptor.cast_signed();
        let mapped = self.disk.files.keep_mapped_open(fd).map_err(failure)?;
        if !self.disk.files.opened(fd).map_err(failure)?.access.reads() {
            return Err(Errno::Access.into());
        }
        let Shown::Node(stat) = self.disk.files.stat_open(fd).map_err(failure)? else { return Err(Errno::NoDevice.into()) };
        let offset = i64::try_from(offset).map_err(|_| Errno::Overflow)?;
        let left = stat.size.saturating_sub(offset.cast_unsigned()).min(len);
        // (機械のメモリより多くは置けない)
        if left > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        let mut part = vec![0; usize::try_from(left).map_err(|_| Errno::NoMemory)?];
        let mut done = 0;
        while done < part.len() {
            let Some(rest) = part.get_mut(done..) else { break };
            let from = offset.saturating_add(i64::try_from(done).map_err(|_| Errno::Overflow)?);
            let count = self.disk.files.read_at(fd, rest, from).map_err(failure)?;
            if count == 0 {
                break;
            }
            done = done.saturating_add(count);
        }
        part.truncate(done);
        self.memory.map_file(request, mapped, &part)
    }

    /// `read` の記述子が、内容をプロセスの様子から作るものなら、その読み込み。
    ///
    /// # 契約
    /// - 後: `/proc/<番号>/cmdline` か `stat` を読める向きで開いた記述子なら読み込み、他は `None` @test(processes_behave_like_linux)
    pub(super) fn told_read(&self, descriptor: u32, at: u64, count: u64) -> Option<ToldRead> {
        match self.disk.port(descriptor) {
            Ok(None) => {}
            Ok(Some(_)) | Err(_) => return None,
        }
        let fd = descriptor.cast_signed();
        let (told, from) = self.disk.files.told_read(fd)?;
        Some(ToldRead { fd, told, from, at, count })
    }

    /// readv・writev の `count` 個の並びを `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、個数が 1024 を超えるか長さが符号つきの `long` に収まらなければ EINVAL、並びに触れられないか、利用者の番地の終わりを越える範囲があれば EFAULT
    /// - 後: 並びの順の範囲。長さの合計は一度に読み書きできる上限まで @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u32, u64, u64) -> Result<Vec<Piece>, Failure>)]
    pub(super) fn pieces(&mut self, descriptor: u32, at: u64, count: u64) -> Result<Vec<Piece>, Failure> {
        self.disk.port(descriptor).map_err(failure)?;
        // Linux は、並びの個数を 32 ビットの数で受け取る。
        let count = low32(count);
        if count > VECTOR_LIMIT {
            return Err(Errno::Invalid.into());
        }
        let mut table = vec![0u8; host_len(count).saturating_mul(self.abi.word()).saturating_mul(2)];
        if self.memory.copy_in(at, &mut table)? < table.len() {
            return Err(Errno::BadAddress.into());
        }
        let words = self.abi.decode(&table);
        let table = words.as_chunks::<2>().0;
        let negative = |len: u64| match self.abi {
            Abi::I386 => low32(len).cast_signed() < 0,
            Abi::Arm64 => len.cast_signed() < 0,
        };
        if table.iter().any(|[_, len]| negative(*len)) {
            return Err(Errno::Invalid.into());
        }
        // 一つだけの並びは、長さを上限で切ってから、番地を確かめる。
        let alone = table.len() == 1;
        let mut pieces = Vec::with_capacity(table.len());
        let mut left = u64::from(TRANSFER_LIMIT);
        for &[start, len] in table {
            let cut = len.min(left);
            if !self.abi.reaches(start, if alone { cut } else { len }) {
                return Err(Errno::BadAddress.into());
            }
            left = left.saturating_sub(cut);
            pieces.push((start, cut));
        }
        Ok(pieces)
    }

    /// readv(2)。`count` 個の並びは `at` にある。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら EBADF、並びを使えなければその理由、読めなければ `read` の理由
    /// - 後: 読んだ長さ。並びの長さが全て 0 なら、読めない種類の記述子でも 0 @test(transfers_end_within_the_positions_as_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u64) -> Result<u64, Failure>)]
    pub(super) fn read_vector(&mut self, descriptor: u32, at: Address, count: u64) -> Result<u64, Failure> {
        let pieces = self.pieces(descriptor, at, count)?;
        if asked(&pieces) > 0 {
            return self.read(descriptor, &pieces);
        }
        let access = self.disk.files.opened(descriptor.cast_signed()).map_err(failure)?.access;
        if access.reads() { Ok(0) } else { Err(Errno::BadDescriptor.into()) }
    }

    /// 記述子 `descriptor` から `pieces` へ読む。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら EBADF、読めない種類ならその理由、一つ目の塊も写せなければ EFAULT、ホストが読めなければ `End::Host`
    /// - 後: 届いている分を、範囲の長さの合計まで写した長さ。終わりなら 0 @test(reading_consumes_the_input_in_order) @test(files_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u64, Failure>)]
    pub(super) fn read(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u64, Failure> {
        match self.disk.port(descriptor).map_err(failure)? {
            Some(Port::Input) => {}
            Some(Port::Output(_)) => return Err(Errno::BadDescriptor.into()),
            None => return self.read_file(descriptor.cast_signed(), pieces),
        }
        self.reach(pieces)?;
        let wanted = transfer(asked(pieces));
        if wanted == 0 {
            return Ok(0);
        }
        // (まだ届いていなければ、他のプロセスを進めてから続ける)
        if self.others && self.input.wait(Some(Span::from_nanos(0))).map_err(|error| Failure::End(End::Host(error)))? == Arrival::Nothing {
            return Err(Failure::Waits(Waits { case: Case::EndlessPipe, done: 0, until: None, input: true, opened: None }));
        }
        let arrived = self.input.arrived().map_err(|error| Failure::End(End::Host(error)))?;
        let data = arrived.get(..wanted).absent(Absent::PastEnd, arrived);
        let mut done = 0usize;
        for &(start, len) in pieces {
            let rest = data.get(done..).absent(Absent::PastEnd, &[]);
            let piece = rest.get(..transfer(len)).absent(Absent::PastEnd, rest);
            let copied = self.memory.copy_out(start, piece)?;
            done = done.saturating_add(copied);
            if copied < piece.len() {
                done = whole_pieces(done);
                if done == 0 {
                    return Err(Errno::BadAddress.into());
                }
                break;
            }
        }
        self.input.consume(done);
        Ok(len64(done))
    }

    /// ファイルか、ゲストの作ったパイプから読む。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子か種類ならその理由、1 バイトも写せなければ EFAULT、パイプなら [`Service::read_pipe`] の理由
    /// - 後: 写した長さ。位置は写した分だけ進む @test(files_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece]) -> Result<u64, Failure>)]
    fn read_file(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
        self.reach(pieces)?;
        if let Ok(Some(device)) = self.disk.files.device(fd) {
            if !self.disk.files.opened(fd).map_err(failure)?.access.reads() {
                return Err(Errno::BadDescriptor.into());
            }
            return self.read_device(device, pieces);
        }
        if self.disk.files.counts(fd) {
            return self.read_counter(fd, pieces);
        }
        self.within(fd, None, asked(pieces), Access::reads)?;
        self.tick();
        // (長さが 0 でも、読める記述子かは確かめる)
        self.disk.files.read(fd, &mut []).map_err(failure)?;
        if self.disk.files.queued(fd).is_some() {
            // (何も頼まない読みは、伝文を受けない)
            if self.datagrams(fd) {
                if asked(pieces) == 0 {
                    return Ok(0);
                }
                return Ok(self.receive_datagram(fd, pieces, Message::default())?.length);
            }
            return self.read_pipe(fd, pieces, false);
        }
        let mut done = 0u64;
        let mut room = vec![0; pieces.iter().map(|(_, len)| transfer(*len)).max().absent(Absent::Empty, 0).min(FILE_PIECE)];
        for &(start, len) in pieces {
            let mut at = start;
            let mut rest = transfer(len);
            while rest > 0 {
                let wanted = room.len().min(rest);
                let piece = room.get_mut(..wanted).ok_or_else(|| state("読む塊の長さ"))?;
                let got = self.disk.files.read(fd, piece).map_err(failure)?;
                let copied = self.memory.copy_out(at, piece.get(..got).ok_or_else(|| state("読めた長さ"))?)?;
                done = done.saturating_add(len64(copied));
                if copied < got {
                    let back = i64::try_from(got.saturating_sub(copied)).map_err(|_| state("塊の長さ"))?;
                    self.disk.files.seek(fd, 0i64.saturating_sub(back), Whence::Current).map_err(failure)?;
                    return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) };
                }
                if got < wanted {
                    return Ok(done);
                }
                at = at.wrapping_add(len64(copied));
                rest = rest.saturating_sub(copied);
            }
        }
        Ok(done)
    }

    /// 装置から読む。`/dev/null` は終わりで、他は頼まれた長さの全てを、0 か乱数で満たす。
    ///
    /// # 契約
    /// - 拒む: 1 バイトも写せなければ EFAULT、ホストが乱数を作れなければ `End::Host`
    /// - 後: 写した長さ @test(devices_match_linux)
    #[flux_rs::spec(fn(&mut Self, Device, &[Piece]) -> Result<u64, Failure>)]
    fn read_device(&mut self, device: Device, pieces: &[Piece]) -> Result<u64, Failure> {
        let random = match device {
            Device::Null => return Ok(0),
            Device::Zero | Device::Full => false,
            Device::Random | Device::Urandom => true,
        };
        let mut left = transfer(u64::MAX);
        let mut done = 0u64;
        for &(start, len) in pieces {
            let mut at = start;
            let mut rest = transfer(len).min(left);
            left = left.saturating_sub(rest);
            while rest > 0 {
                let mut piece = [0u8; PIPE_PIECE];
                let room = piece.get_mut(..rest.min(PIPE_PIECE)).ok_or_else(|| state("パイプの塊の長さ"))?;
                if random {
                    self.input.random(room).map_err(|error| Failure::End(End::Host(error)))?;
                }
                let copied = self.memory.copy_out(at, room)?;
                done = done.saturating_add(len64(copied));
                if copied < room.len() {
                    return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) };
                }
                at = at.wrapping_add(len64(copied));
                rest = rest.saturating_sub(copied);
            }
        }
        Ok(done)
    }

    /// 装置へ書く。
    ///
    /// # 契約
    /// - 拒む: `/dev/full` なら ENOSPC。乱数の装置は、1 バイトも読めなければ EFAULT
    /// - 後: `/dev/null` と `/dev/zero` は、内容を読まずに、頼まれた長さ。乱数の装置は読めた長さ @test(devices_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, Device, &[Piece]) -> Result<u64, Failure>)]
    fn write_device(&mut self, device: Device, pieces: &[Piece]) -> Result<u64, Failure> {
        match device {
            Device::Null | Device::Zero => Ok(len64(transfer(asked(pieces)))),
            Device::Full => Err(Errno::NoSpace.into()),
            Device::Random | Device::Urandom => {
                let Gathered { data, whole } = self.gather(pieces)?;
                if data.is_empty() && !whole { Err(Errno::BadAddress.into()) } else { Ok(len64(data.len())) }
            }
        }
    }

    /// パイプから、ページごとに読む。ページの途中で写せない番地に当たれば、そのページは読まなかったことになる。
    ///
    /// # 契約
    /// - 拒む: 始めのページを写せなければ EFAULT、待たない印のある空のパイプか `nonblocking` なら EAGAIN。待っても届かなければ扱わない使い方
    /// - 後: 写し終えたページの長さの合計 @test(pipes_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece], bool) -> Result<u64, Failure>)]
    pub(super) fn read_pipe(&mut self, fd: i32, pieces: &[Piece], nonblocking: bool) -> Result<u64, Failure> {
        // (ソケットは塊ごと、パイプはページごと)
        let mut page = vec![0u8; self.disk.files.socket_piece(fd).absent(Absent::NotFound, PIPE_PIECE)];
        let mut done = 0u64;
        let mut rest: VecDeque<Piece> = pieces.iter().copied().filter(|(_, len)| *len > 0).collect();
        loop {
            let wanted = rest.iter().fold(0usize, |sum, (_, len)| sum.saturating_add(transfer(*len))).min(page.len());
            let got = match self.disk.files.look(fd, page.get_mut(..wanted).ok_or_else(|| state("パイプのページの長さ"))?) {
                // (始めのページの後では待たない)
                // (読めた後の ECONNRESET は、次の読みに残る)
                Err(sake_files::Failure::Refused(Refusal::WouldBlock | Refusal::ConnectionReset)) if done > 0 => return Ok(done),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if nonblocking => return Err(Errno::Again.into()),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
                Err(sake_files::Failure::Refused(Refusal::ConnectionReset)) => {
                    self.disk.files.read(fd, &mut page).map_err(failure)?;
                    return Err(state("切られたソケットから読めた").into());
                }
                other => other.map_err(failure)?,
            };
            if got == 0 {
                return Ok(done);
            }
            let mut left = page.get(..got).ok_or_else(|| state("見たパイプの長さ"))?;
            while let Some((at, len)) = rest.pop_front() {
                let (part, after) = left.split_at(left.len().min(transfer(len)));
                if self.memory.copy_out(at, part)? < part.len() {
                    return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) };
                }
                let step = len64(part.len());
                if step < len {
                    rest.push_front((at.wrapping_add(step), len.saturating_sub(step)));
                }
                left = after;
                if left.is_empty() {
                    break;
                }
            }
            self.disk.files.read(fd, page.get_mut(..got).ok_or_else(|| state("読むパイプの長さ"))?).map_err(failure)?;
            done = done.saturating_add(len64(got));
        }
    }

    /// 数を数える口から、数を一つ読む。
    ///
    /// # 契約
    /// - 拒む: 長さの合計が 8 に足りなければ EINVAL、数が 0 で待たない印があれば EAGAIN、写せなければ EFAULT (数は取り出したまま)
    /// - 後: 8 @test(event_counters_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece]) -> Result<u64, Failure>)]
    fn read_counter(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
        if asked(pieces) < COUNT_LEN {
            return Err(Errno::Invalid.into());
        }
        let value = match self.disk.files.take_count(fd) {
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd, 0)?),
            other => other.map_err(failure)?,
        };
        let bytes = value.to_le_bytes();
        let mut left: &[u8] = &bytes;
        for &(start, len) in pieces {
            let (part, after) = left.split_at(left.len().min(transfer(len)));
            if self.memory.copy_out(start, part)? < part.len() {
                return Err(Errno::BadAddress.into());
            }
            left = after;
        }
        Ok(COUNT_LEN)
    }

    /// 数を数える口へ書く。並びは一つずつを別の書き込みとして足す (Linux)。
    ///
    /// # 契約
    /// - 拒む: 始めの並びの長さが 8 でないか数が `u64::MAX` なら EINVAL、読めなければ EFAULT、足せず待たない印があれば EAGAIN
    /// - 後: 足した数の 8 倍 (待つ前の分を足す) @test(event_counters_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece]) -> Result<u64, Failure>)]
    fn write_counter(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
        let before = self.done();
        let mut done = 0u64;
        for (index, &(start, len)) in pieces.iter().enumerate() {
            // (二つ目からの、長さの無い並びは飛ばす)
            if len == 0 && index > 0 {
                continue;
            }
            if done >= before {
                match self.add_from(fd, start, len) {
                    Ok(()) => {}
                    Err(Failure::Errno(Errno::Again)) => match self.blocked(fd, done)? {
                        Failure::Waits(waits) => return Err(Failure::Waits(waits)),
                        again if done == 0 => return Err(again),
                        Failure::Errno(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_) => return Ok(done),
                    },
                    Err(Failure::Errno(_)) if done > 0 => return Ok(done),
                    Err(refused) => return Err(refused),
                }
            }
            done = done.saturating_add(COUNT_LEN);
        }
        Ok(done)
    }

    /// `at` の 8 バイトの数を足す。
    fn add_from(&mut self, fd: i32, at: u64, len: u64) -> Result<(), Failure> {
        if len != COUNT_LEN {
            return Err(Errno::Invalid.into());
        }
        let mut value = [0; 8];
        if self.memory.copy_in(at, &mut value)? < value.len() {
            return Err(Errno::BadAddress.into());
        }
        self.disk.files.add_count(fd, u64::from_le_bytes(value)).map_err(failure)
    }

    /// writev(2)。`count` 個の並びは `at` にある。
    ///
    /// # 契約
    /// - 拒む: 並びを使えなければその理由、書けなければ `write` の理由
    /// - 後: 書いた長さ。並びの長さが全て 0 なら、数を数える口でも 0 @test(event_counters_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u64) -> Result<u64, Failure>)]
    pub(super) fn write_vector(&mut self, descriptor: u32, at: Address, count: u64) -> Result<u64, Failure> {
        let pieces = self.pieces(descriptor, at, count)?;
        if asked(&pieces) == 0 && self.disk.files.counts(descriptor.cast_signed()) {
            return Ok(0);
        }
        self.write(descriptor, &pieces)
    }

    /// パイプが使えないときの答え。`done` は写し終えた長さ。
    ///
    /// # 契約
    /// - 後: 待たない印があれば EAGAIN、無ければ他のプロセスが進むのを待つ @test(pipes_match_linux) @test(processes_behave_like_linux)
    pub(super) fn blocked(&self, fd: i32, done: u64) -> Result<Failure, Failure> {
        let status = self.disk.files.opened(fd).map_err(failure)?.status;
        Ok(if status.has(Status::NONBLOCK) { Errno::Again.into() } else { Failure::Waits(Waits { case: Case::EndlessPipe, done, until: None, input: false, opened: None }) })
    }

    /// `pieces` の内容を、`limit` バイトまで順に集める。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `End`
    /// - 後: 触れられない番地の前までの内容 @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で止まる
    #[flux_rs::spec(fn(&mut Self, &[Piece]) -> Result<Gathered, Failure>)]
    pub(super) fn gather(&mut self, pieces: &[Piece]) -> Result<Gathered, Failure> {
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
    pub(super) fn datagrams(&self, fd: i32) -> bool {
        self.disk.files.socket_kind(fd).is_ok_and(|kind| kind == SocketKind::Datagram)
    }

    /// 書ける記述子の指すもの。
    fn sink(&self, descriptor: u32) -> Result<Sink, Failure> {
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
                    // (他の OS の層が作るファイルは、特権の利用者だけが書ける向きで開ける。内容を書く使い方はまだ扱わない)
                    Some(Told::Arguments(_) | Told::Environment(_) | Told::Status(_) | Told::Report(_) | Told::Mounts(_) | Told::Maps(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::Fixed(_)) | None => {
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
    fn write_name(&mut self, process: Process, pieces: &[Piece]) -> Result<u64, Failure> {
        if process.0 != self.identity().process {
            let path = format!("/proc/{}/comm", process.0).into_bytes();
            let gone = self.disk.files.stat(sake_files::Path::here(&path), false).is_err();
            return Err(if gone { Errno::NoProcess } else { Errno::Invalid }.into());
        }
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
            self.thread.rename(text.get(..wanted).ok_or_else(|| state("名前の長さ"))?);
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
    pub(super) fn write(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u64, Failure> {
        let sink = self.sink(descriptor)?;
        self.reach(pieces)?;
        if let Sink::Device(device) = sink {
            return self.write_device(device, pieces);
        }
        if let Sink::Name(process) = sink {
            return self.write_name(process, pieces);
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
    fn write_pipe(&mut self, fd: i32, data: &[u8], asked: usize, room: Room) -> Result<u64, Failure> {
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
    pub(super) fn send_pieces(&mut self, fd: i32, gathered: Gathered, piece: usize, quiet: bool) -> Result<u64, Failure> {
        let Gathered { mut data, whole } = gathered;
        // (相手が受けないことは、内容を読むより先に分かる)
        self.send(fd, &[], quiet)?;
        if !whole {
            data.truncate(data.len().checked_div(piece).absent(Absent::Empty, 0).saturating_mul(piece));
            if data.is_empty() {
                return Err(Errno::BadAddress.into());
            }
        }
        self.send(fd, &data, quiet)?;
        Ok(len64(data.len()))
    }

    fn send(&mut self, fd: i32, data: &[u8], quiet: bool) -> Result<(), Failure> {
        match self.disk.files.write(fd, data) {
            Err(sake_files::Failure::Refused(Refusal::NoReader)) if quiet => Err(Errno::NoReader.into()),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) => Err(self.unread()),
            other => other.map_err(failure),
        }
    }

    /// `data` を `sink` へ書く。
    #[flux_rs::spec(fn(&mut Self, u32, Sink, &[u8]) -> Result<u64, Failure>)]
    fn pour(&mut self, descriptor: u32, sink: Sink, data: &[u8]) -> Result<u64, Failure> {
        let fd = descriptor.cast_signed();
        let written = match sink {
            // (`comm` へは、システムコールの write と writev だけが書ける)
            Sink::Name(_) => return Err(Errno::Invalid.into()),
            Sink::Device(Device::Null | Device::Zero | Device::Random | Device::Urandom) => data.len(),
            Sink::Device(Device::Full) => return Err(Errno::NoSpace.into()),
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

    /// 読み書きの終わりが 64 ビットの位置に収まるか。`at` は始める位置で、無ければ今の位置。
    ///
    /// # 契約
    /// - 拒む: `allowed` の向きに使える、位置を持つ記述子で、終わりが位置の上限を超えれば EINVAL
    /// - 後: 収まるか、後の確かめが断る記述子 @test(transfers_end_within_the_positions_as_linux)
    fn within(&self, fd: i32, at: Option<i64>, count: u64, allowed: impl Fn(Access) -> bool) -> Result<(), Failure> {
        let Ok(now) = self.disk.files.position(fd) else { return Ok(()) };
        let usable = allowed(self.disk.files.opened(fd).map_err(failure)?.access);
        if usable && !fits(at.absent(Absent::Omitted, now), count) { Err(Errno::Invalid.into()) } else { Ok(()) }
    }

    /// 読む側の無いパイプへ書いたことの答え (SIGPIPE を送る)。
    ///
    /// # 契約
    /// - 後: シグナルが既定のままなら SIGPIPE で終わる。他は送って EPIPE @test(handlers_run_like_linux) @test(files_match_linux) @test(writing_without_a_reader_matches_linux)
    pub(super) fn unread(&mut self) -> Failure {
        let identity = self.identity();
        match self.signals.send(&mut self.process.handlers, Signal::PIPE, Cause::Sent { process: identity.process, user: identity.user }, Queue::Thread) {
            Sent::Ends => Failure::Killed(Signal::PIPE),
            Sent::Passed | Sent::Full => Errno::NoReader.into(),
        }
    }

    /// 記述子の届く位置に収まる分の `data`。`at` は書き始める位置で、無ければ今の位置。
    pub(super) fn fitting<'d>(&self, fd: i32, at: Option<i64>, data: &'d [u8]) -> Result<&'d [u8], Failure> {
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
    fn placed_device(&self, fd: i32, offset: i64, allowed: impl Fn(Access) -> bool) -> Result<Option<Device>, Failure> {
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
    pub(super) fn read_at(&mut self, fd: i32, (start, len): Piece, offset: i64) -> Result<u64, Failure> {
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
    pub(super) fn write_at(&mut self, fd: i32, piece: Piece, offset: i64) -> Result<u64, Failure> {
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
    pub(super) fn send_file(&mut self, to: u32, from: u32, offset: Address, count: u64, wide: bool) -> Result<u64, Failure> {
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
                        Some((Told::Mounts(_) | Told::Processors | Told::Memory | Told::Uptime | Told::Load | Told::Statistics | Told::LocalSockets | Told::Fixed(_), _)) => source_of = Source::Told(self.disk.files.kept(source).ok_or_else(|| Failure::End(state("写したはずの内容が無い")))?.to_vec()),
                        None => {}
                    }
                }
                // (`/dev/null` は写す元にできない)
                Kind::Device(Device::Null) | Kind::Fifo | Kind::Socket => return Err(Errno::Invalid.into()),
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
}
