//! 読み書き: 記述子と、ゲストのメモリの範囲の間で写す。

use std::collections::VecDeque;

use sake::guest::host_len;
use sake::host::{Clock, Console, Control, Stream};
use sake_files::store::Store;
use sake_files::{Access, Kind, Refusal, Room, Shown, Status, Whence};
use sake_guestmem::region::Region;

use crate::calls::files::{LARGE, failure};
use crate::calls::{Piece, Service, TRANSFER_LIMIT};
use crate::disk::Port;
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Direction, Failure};
use crate::signals::Sent;

/// readv・writev の並びの数の上限 (UIO_MAXIOV)。
const VECTOR_LIMIT: u32 = 1024;
/// パイプが一度に写す長さ。途中で触れられない番地に当たると、写し終えたこの長さの倍数だけが転送される。
const PIPE_PIECE: usize = 4096;
/// ファイルを一度に写す長さ。
const FILE_PIECE: usize = 1 << 16;
/// `O_LARGEFILE` の無い記述子で届く、最も大きい位置 (MAX_NON_LFS)。
pub(super) const SMALL_END: i64 = 0x7FFF_FFFF;

/// 書ける記述子の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sink {
    /// 標準出力か標準エラー。
    Host(Stream),
    /// ファイルか、ゲストの作ったパイプ。
    File,
}

/// 集めたゲストの内容。
struct Gathered {
    data: Vec<u8>,
    /// 途中で触れられない番地に当たらなかったか。
    whole: bool,
}

/// 頼まれた長さの合計。
///
/// # 契約
/// - 後: 範囲の長さの和。32 ビットに収まらなければその上限
///
/// 篩型で絞らない: 範囲はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(&[Piece]) -> u32)]
fn asked(pieces: &[Piece]) -> u32 {
    pieces.iter().fold(0, |sum, (_, len)| sum.saturating_add(*len))
}

/// 写し終えた `done` バイトのうち、パイプが転送したことにする長さ (塊の倍数)。
///
/// # 契約
/// - 後: `done` 以下で最も大きい [`PIPE_PIECE`] の倍数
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
    ///
    /// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Direction>)]
    pub(super) fn mappable(&self, descriptor: u32) -> Option<Direction> {
        self.disk.port(descriptor).ok().map(|port| match port {
            Some(Port::Input) => Direction::Read,
            Some(Port::Output(_)) => Direction::Write,
            None => Direction::File,
        })
    }

    /// readv・writev の `count` 個の並びを `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、個数が 1024 を超えるか長さが符号つきの 32 ビットに収まらなければ EINVAL、並びに触れられなければ EFAULT
    /// - 後: 並びの順の範囲。長さの合計は一度に読み書きできる上限まで @test(sort_orders_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<Vec<Piece>, Failure>)]
    pub(super) fn pieces(&mut self, descriptor: u32, at: u32, count: u32) -> Result<Vec<Piece>, Failure> {
        self.disk.port(descriptor).map_err(failure)?;
        if count > VECTOR_LIMIT {
            return Err(Errno::Invalid.into());
        }
        let mut table = vec![0u8; host_len(count).saturating_mul(8)];
        if self.memory.copy_in(at, &mut table)? < table.len() {
            return Err(Errno::BadAddress.into());
        }
        let mut words = table.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word));
        let mut pieces = Vec::with_capacity(host_len(count));
        let mut left = TRANSFER_LIMIT;
        while let (Some(start), Some(len)) = (words.next(), words.next()) {
            if i32::try_from(len).is_err() {
                return Err(Errno::Invalid.into());
            }
            let len = len.min(left);
            left = left.saturating_sub(len);
            pieces.push((start, len));
        }
        Ok(pieces)
    }

    /// readv(2)。`count` 個の並びは `at` にある。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら EBADF、並びを使えなければその理由、読めなければ `read` の理由
    /// - 後: 読んだ長さ。並びの長さが全て 0 なら、読めない種類の記述子でも 0 @test(transfers_end_within_the_positions_as_linux)
    /// - 変える: self.disk, self.host, self.input, self.memory
    /// - 失敗: 変えうる self.disk, self.host, self.input, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn read_vector(&mut self, descriptor: u32, at: u32, count: u32) -> Result<u32, Failure> {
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
    /// - 変える: self.disk, self.host, self.input, self.memory
    /// - 失敗: 変えうる self.disk, self.host, self.input, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u32, Failure>)]
    pub(super) fn read(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u32, Failure> {
        match self.disk.port(descriptor).map_err(failure)? {
            Some(Port::Input) => {}
            Some(Port::Output(_)) => return Err(Errno::BadDescriptor.into()),
            None => return self.read_file(descriptor.cast_signed(), pieces),
        }
        let wanted = asked(pieces).min(TRANSFER_LIMIT);
        if wanted == 0 {
            return Ok(0);
        }
        let arrived = self.input.arrived().map_err(|error| Failure::End(End::Host(error)))?;
        let data = arrived.get(..host_len(wanted)).unwrap_or(arrived);
        let mut done = 0usize;
        for &(start, len) in pieces {
            let rest = data.get(done..).unwrap_or(&[]);
            let piece = rest.get(..host_len(len)).unwrap_or(rest);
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
        u32::try_from(done).map_err(|_| state("上限を超えた転送").into())
    }

    /// ファイルか、ゲストの作ったパイプから読む。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子か種類ならその理由、1 バイトも写せなければ EFAULT、パイプなら [`Service::read_pipe`] の理由
    /// - 後: 写した長さ。位置は写した分だけ進む @test(files_match_linux)
    /// - 変える: self.disk, self.host, self.memory
    /// - 失敗: 変えうる self.disk, self.host, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece]) -> Result<u32, Failure>)]
    fn read_file(&mut self, fd: i32, pieces: &[Piece]) -> Result<u32, Failure> {
        let mut done = 0u32;
        let mut room = vec![0; pieces.iter().map(|(_, len)| host_len(*len)).max().unwrap_or(0).min(FILE_PIECE)];
        self.within(fd, None, asked(pieces), Access::reads)?;
        self.tick();
        // (長さが 0 でも、読める記述子かは確かめる)
        self.disk.files.read(fd, &mut []).map_err(failure)?;
        if let Shown::Pipe { .. } = self.disk.files.stat_open(fd).map_err(failure)? {
            return self.read_pipe(fd, pieces);
        }
        for &(start, len) in pieces {
            let mut at = start;
            let mut rest = len;
            while rest > 0 {
                let wanted = room.len().min(host_len(rest));
                let piece = room.get_mut(..wanted).unwrap_or(&mut []);
                let got = self.disk.files.read(fd, piece).map_err(failure)?;
                let step = self.deliver(at, piece.get(..got).unwrap_or(&[]))?;
                let copied = host_len(step);
                done = done.saturating_add(step);
                if copied < got {
                    let back = i64::try_from(got.saturating_sub(copied)).map_err(|_| state("塊の長さ"))?;
                    self.disk.files.seek(fd, 0i64.saturating_sub(back), Whence::Current).map_err(failure)?;
                    return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) };
                }
                if got < wanted {
                    return Ok(done);
                }
                at = at.wrapping_add(step);
                rest = rest.saturating_sub(step);
            }
        }
        Ok(done)
    }

    /// パイプから、ページごとに読む。ページの途中で写せない番地に当たれば、そのページは読まなかったことになる。
    ///
    /// # 契約
    /// - 拒む: 始めのページを写せなければ EFAULT、待たない印のある空のパイプなら EAGAIN。待っても届かなければ扱わない使い方
    /// - 後: 写し終えたページの長さの合計 @test(pipes_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece]) -> Result<u32, Failure>)]
    fn read_pipe(&mut self, fd: i32, pieces: &[Piece]) -> Result<u32, Failure> {
        let mut page = [0u8; PIPE_PIECE];
        let mut done = 0u32;
        let mut rest: VecDeque<Piece> = pieces.iter().copied().filter(|(_, len)| *len > 0).collect();
        loop {
            let wanted = rest.iter().fold(0usize, |sum, (_, len)| sum.saturating_add(host_len(*len))).min(PIPE_PIECE);
            let got = match self.disk.files.look(fd, page.get_mut(..wanted).unwrap_or(&mut [])) {
                // (始めのページの後では待たない)
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if done > 0 => return Ok(done),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked(fd)?),
                other => other.map_err(failure)?,
            };
            if got == 0 {
                return Ok(done);
            }
            let mut left = page.get(..got).unwrap_or(&[]);
            while let Some((at, len)) = rest.pop_front() {
                let (part, after) = left.split_at(left.len().min(host_len(len)));
                if self.memory.copy_out(at, part)? < part.len() {
                    return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) };
                }
                let step = u32::try_from(part.len()).map_err(|_| state("塊の長さ"))?;
                if step < len {
                    rest.push_front((at.wrapping_add(step), len.saturating_sub(step)));
                }
                left = after;
                if left.is_empty() {
                    break;
                }
            }
            self.disk.files.read(fd, page.get_mut(..got).unwrap_or(&mut [])).map_err(failure)?;
            done = done.saturating_add(u32::try_from(got).map_err(|_| state("塊の長さ"))?);
        }
    }

    /// 読んだ `piece` を `at` へ写す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `End`
    /// - 後: 写せた長さ
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<u32, Failure>)]
    fn deliver(&mut self, at: u32, piece: &[u8]) -> Result<u32, Failure> {
        let copied = self.memory.copy_out(at, piece)?;
        u32::try_from(copied).map_err(|_| state("塊の長さ").into())
    }

    /// 待つ必要があるときの答え。相手は自分だけなので、待つ印なら限りなく待つ。
    ///
    /// # 契約
    /// - 拒む: 開いていなければその理由
    /// - 後: 待たない印があれば EAGAIN、無ければ扱わない使い方
    ///
    /// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, i32) -> Result<Failure, Failure>)]
    fn blocked(&self, fd: i32) -> Result<Failure, Failure> {
        let status = self.disk.files.opened(fd).map_err(failure)?.status;
        Ok(if status.has(Status::NONBLOCK) { Errno::Again.into() } else { Failure::Unsupported(Case::EndlessPipe) })
    }

    /// `pieces` の内容を、`limit` バイトまで順に集める。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `End`
    /// - 後: 触れられない番地の前までの内容 @test(sort_orders_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で止まる
    ///
    /// 篩型で絞らない: 範囲はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &[Piece]) -> Result<Gathered, Failure>)]
    fn gather(&mut self, pieces: &[Piece]) -> Result<Gathered, Failure> {
        let mut left = TRANSFER_LIMIT;
        let mut data = Vec::new();
        for &(start, len) in pieces {
            let mut at = start;
            let mut rest = len.min(left);
            left = left.saturating_sub(rest);
            while rest > 0 {
                let mut piece = [0u8; PIPE_PIECE];
                let len = host_len(rest).min(PIPE_PIECE);
                let room = piece.get_mut(..len).unwrap_or(&mut []);
                let copied = self.memory.copy_in(at, room)?;
                data.extend(piece.iter().take(copied));
                if copied < len {
                    return Ok(Gathered { data, whole: false });
                }
                let step = u32::try_from(len).map_err(|_| state("塊の長さ"))?;
                at = at.wrapping_add(step);
                rest = rest.saturating_sub(step);
            }
        }
        Ok(Gathered { data, whole: true })
    }

    /// 書ける記述子の指すもの。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら EBADF
    /// - 後: 標準出力か標準エラーか、ファイルかパイプ
    ///
    /// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, u32) -> Result<Sink, Failure>)]
    fn sink(&self, descriptor: u32) -> Result<Sink, Failure> {
        match self.disk.port(descriptor).map_err(failure)? {
            Some(Port::Output(stream)) => Ok(Sink::Host(stream)),
            Some(Port::Input) => Err(Errno::BadDescriptor.into()),
            None => {
                let access = self.disk.files.opened(descriptor.cast_signed()).map_err(failure)?.access;
                if access.writes() { Ok(Sink::File) } else { Err(Errno::BadDescriptor.into()) }
            }
        }
    }

    /// `pieces` を記述子 `descriptor` へ書く。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら EBADF、一つ目の塊も読めなければ EFAULT、置けなければその理由、ホストが書けなければ `End::Host`
    /// - 後: 書いた長さ @test(sort_orders_like_linux) @test(files_match_linux)
    /// - 変える: self.disk, self.host, self.memory
    /// - 失敗: 変えうる self.disk, self.host, self.memory — 書く途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u32, Failure>)]
    pub(super) fn write(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u32, Failure> {
        let sink = self.sink(descriptor)?;
        self.within(descriptor.cast_signed(), None, asked(pieces), Access::writes)?;
        let Gathered { mut data, whole } = self.gather(pieces)?;
        let asked = asked(pieces).min(TRANSFER_LIMIT);
        if sink == Sink::File && asked > 0 {
            self.tick();
            match self.disk.files.vacancy(descriptor.cast_signed(), host_len(asked)) {
                Ok(Some(room)) => return self.write_pipe(descriptor.cast_signed(), &data, host_len(asked), room),
                Ok(None) => {}
                Err(sake_files::Failure::Refused(Refusal::NoReader)) => return Err(self.unread()),
                Err(other) => return Err(failure(other)),
            }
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
    /// - 拒む: 一杯で待たない印があれば EAGAIN、一つ目の塊も読めなければ EFAULT。入り切るまで待つ書き方で入り切らなければ扱わない使い方
    /// - 後: 書いた長さ @test(pipes_match_linux)
    /// - 変える: self.disk
    /// - 失敗: 変えうる self.disk — 置き場所の失敗のときだけ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], usize, Room) -> Result<u32, Failure>)]
    fn write_pipe(&mut self, fd: i32, data: &[u8], asked: usize, room: Room) -> Result<u32, Failure> {
        let len = if data.len() < asked { room.whole(data.len()) } else { room.total };
        if len == room.total && len < asked {
            let full = self.blocked(fd)?;
            if len == 0 || matches!(full, Failure::Unsupported(_)) {
                return Err(full);
            }
        }
        if len == 0 {
            return Err(Errno::BadAddress.into());
        }
        let done = u32::try_from(len).map_err(|_| state("上限を超えた転送"))?;
        self.disk.files.write_part(fd, data.get(..len).unwrap_or(data), asked).map_err(failure)?;
        Ok(done)
    }

    /// `data` を `sink` へ書く。
    ///
    /// # 契約
    /// - 前: `sink` は `descriptor` の指すもの @caller
    /// - 拒む: 置けなければその理由、ホストが書けなければ `End::Host`
    /// - 後: 書いた長さ
    /// - 変える: self.disk, self.host
    /// - 失敗: 変えうる self.disk, self.host — 書く途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Sink, &[u8]) -> Result<u32, Failure>)]
    fn pour(&mut self, descriptor: u32, sink: Sink, data: &[u8]) -> Result<u32, Failure> {
        let fd = descriptor.cast_signed();
        let written = match sink {
            Sink::Host(_) if data.is_empty() => 0,
            Sink::Host(stream) => {
                self.host.write(stream, data).map_err(|error| Failure::End(End::Host(error)))?;
                data.len()
            }
            Sink::File => {
                let data = self.fitting(fd, None, data)?;
                self.disk.files.write(fd, data).map_err(failure)?;
                data.len()
            }
        };
        u32::try_from(written).map_err(|_| state("上限を超えた転送").into())
    }

    /// 読み書きの終わりが 64 ビットの位置に収まるか。`at` は始める位置で、無ければ今の位置。
    ///
    /// # 契約
    /// - 拒む: `allowed` の向きに使える、位置を持つ記述子で、終わりが位置の上限を超えれば EINVAL
    /// - 後: 収まるか、後の確かめが断る記述子 @test(transfers_end_within_the_positions_as_linux)
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, i32, Option<i64>, u32, _) -> Result<(), Failure>)]
    fn within(&self, fd: i32, at: Option<i64>, count: u32, allowed: impl Fn(Access) -> bool) -> Result<(), Failure> {
        let Ok(now) = self.disk.files.position(fd) else { return Ok(()) };
        let usable = allowed(self.disk.files.opened(fd).map_err(failure)?.access);
        if usable && at.unwrap_or(now).checked_add(i64::from(count)).is_none() { Err(Errno::Invalid.into()) } else { Ok(()) }
    }

    /// 読む側の無いパイプへ書いたことの答え (SIGPIPE を送る)。
    ///
    /// # 契約
    /// - 後: シグナルが既定のままなら SIGPIPE で終わる。無視か留めてあれば EPIPE。ゲストの関数が受けるなら扱わない使い方 @test(files_match_linux) @test(writing_without_a_reader_matches_linux)
    fn unread(&self) -> Failure {
        match self.signals.sent(Signal::Pipe) {
            Sent::Ends => Failure::Killed(Signal::Pipe),
            Sent::Passed => Errno::NoReader.into(),
            Sent::Handled => Failure::Unsupported(Case::PipeHandler),
        }
    }

    /// 記述子の届く位置に収まる分の `data`。`at` は書き始める位置で、無ければ今の位置。
    ///
    /// # 契約
    /// - 拒む: 大きなファイルの印の無い記述子で、始まりから届かなければ EFBIG
    /// - 後: 届く所までの先頭
    ///
    /// 篩型で絞らない: 位置はどの値でも (届かなければ断る)
    #[flux_rs::spec(fn(&Self, i32, Option<i64>, &[u8]) -> Result<&[u8], Failure>)]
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
            at.unwrap_or(now)
        };
        let room = SMALL_END.saturating_sub(from);
        if room <= 0 {
            return Err(Errno::TooLarge.into());
        }
        let room = host_len(u32::try_from(room).map_err(|_| state("書ける長さ"))?);
        Ok(data.get(..room).unwrap_or(data))
    }

    /// pread64(2)。
    ///
    /// # 契約
    /// - 拒む: 負の位置なら EINVAL、位置の無いものなら ESPIPE、読めない記述子か種類ならその理由、1 バイトも写せなければ EFAULT
    /// - 後: `offset` から読んだ長さ。今の位置は変わらない @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 前の部分を写した後で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Piece, i64) -> Result<u32, Failure>)]
    pub(super) fn read_at(&mut self, fd: i32, (start, len): Piece, offset: i64) -> Result<u32, Failure> {
        self.within(fd, Some(offset), len, Access::reads)?;
        let mut room = vec![0; host_len(len.min(TRANSFER_LIMIT)).min(FILE_PIECE)];
        let (mut at, mut from, mut rest, mut done) = (start, offset, len.min(TRANSFER_LIMIT), 0u32);
        loop {
            let wanted = room.len().min(host_len(rest));
            let piece = room.get_mut(..wanted).unwrap_or(&mut []);
            let got = self.disk.files.read_at(fd, piece, from).map_err(failure)?;
            let step = self.deliver(at, piece.get(..got).unwrap_or(&[]))?;
            let copied = host_len(step);
            (at, from) = (at.wrapping_add(step), from.saturating_add(i64::from(step)));
            (rest, done) = (rest.saturating_sub(step), done.saturating_add(step));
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
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — 書く途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, Piece, i64) -> Result<u32, Failure>)]
    pub(super) fn write_at(&mut self, fd: i32, piece: Piece, offset: i64) -> Result<u32, Failure> {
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
        u32::try_from(data.len()).map_err(|_| state("上限を超えた転送").into())
    }

    /// sendfile(2)・sendfile64(2)。`offset` は読み始める位置の番地で、`wide` ならその欄は 64 ビット。
    ///
    /// # 契約
    /// - 拒む: 位置を読めなければ EFAULT、読めない記述子から・書けない記述子へなら EBADF、位置の無いものに位置を渡せば ESPIPE、パイプかディレクトリからか、追記の記述子へか、位置と長さの和が 64 ビットの位置を超えれば EINVAL、32 ビットの位置が上限以上なら EOVERFLOW
    /// - 後: 写した長さ。位置を渡せばそこへ終わりの位置を書いて今の位置は変えず、渡さなければ今の位置が進む @test(runtime_calls_match_linux) @test(files_match_linux)
    /// - 変える: self.disk, self.host, self.memory
    /// - 失敗: 変えうる self.disk, self.host, self.memory — 前の部分を写した後で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32, u32, bool) -> Result<u32, Failure>)]
    pub(super) fn send_file(&mut self, to: u32, from: u32, offset: u32, count: u32, wide: bool) -> Result<u32, Failure> {
        let given = if wide { self.given::<8>(offset)?.map(i64::from_le_bytes) } else { self.given::<4>(offset)?.map(|bytes| i64::from(i32::from_le_bytes(bytes))) };
        let source = from.cast_signed();
        if !matches!(self.disk.files.opened(source).map_err(failure)?.access, Access::Read | Access::ReadWrite) {
            return Err(Errno::BadDescriptor.into());
        }
        let place = self.disk.files.position(source);
        if given.is_some() {
            place.map_err(failure)?;
        }
        // (今の位置も、終わりが 64 ビットの位置を超えるかを、写す先より先に確かめる)
        if given.or(place.ok()).is_some_and(|at| at < 0 || at.checked_add(i64::from(count)).is_none()) {
            return Err(Errno::Invalid.into());
        }
        self.tick();
        let sink = self.sink(to)?;
        // 位置を 32 ビットの欄で渡すなら 2 GiB - 1 まで。
        let count = match given {
            Some(at) if !wide => match u32::try_from(i64::from(i32::MAX).saturating_sub(at)).map_err(|_| state("32 ビットの位置"))? {
                0 if count > 0 => return Err(Errno::Overflow.into()),
                left => count.min(left),
            },
            Some(_) | None => count,
        };
        let piped = sink == Sink::File && matches!(self.disk.files.stat_open(to.cast_signed()).map_err(failure)?, Shown::Pipe { .. });
        if piped {
            // (パイプへは、読む側と空きを、写す長さより先に確かめる)
            let ready = self.disk.files.ready(to.cast_signed()).map_err(failure)?;
            if ready.unread {
                return Err(self.unread());
            }
            if !ready.write {
                return Err(self.blocked(to.cast_signed())?);
            }
            if count == 0 && given.is_none() {
                return Ok(0);
            }
        }
        let appends = !piped && self.disk.files.opened(to.cast_signed()).map_err(failure)?.status.has(Status::APPEND);
        if appends {
            return Err(Errno::Invalid.into());
        }
        match self.disk.files.stat_open(source).map_err(failure)? {
            Shown::Node(stat) => match stat.kind {
                Kind::File => {}
                // (パイプの他へなら、断っても読んだことになり、長さが 0 なら断らない)
                Kind::Directory | Kind::Link => {
                    if !piped {
                        self.disk.files.notice(source).map_err(failure)?;
                    }
                    return if count == 0 { Ok(0) } else { Err(Errno::Invalid.into()) };
                }
            },
            Shown::Pipe { .. } | Shown::Outside(_) => return Err(Errno::Invalid.into()),
        }
        let mut at = match given {
            Some(at) => at,
            None => place.map_err(failure)?,
        };
        let (mut rest, mut done) = (host_len(count.min(TRANSFER_LIMIT)), 0u32);
        let mut room = vec![0; rest.min(FILE_PIECE)];
        while rest > 0 {
            let piece = room.get_mut(..rest.min(FILE_PIECE)).unwrap_or(&mut []);
            let got = self.disk.files.peek_at(source, piece, at).map_err(failure)?;
            if got == 0 {
                break;
            }
            let piece = piece.get(..got).unwrap_or(&[]);
            let step = if piped {
                let from = u64::try_from(at).map_err(|_| state("ファイルの位置"))?;
                u32::try_from(self.disk.files.lay(to.cast_signed(), piece, from).map_err(failure)?).map_err(|_| state("上限を超えた転送"))?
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
            (at, done) = (at.saturating_add(i64::from(step)), done.saturating_add(step));
            // (パイプへは、空いているページに入るだけを一度で並べて終わる)
            rest = if piped { 0 } else { rest.saturating_sub(host_len(step)) };
        }
        // (パイプへは、長さが 0 なら読んだことにならない)
        if count > 0 || !piped {
            self.disk.files.notice(source).map_err(failure)?;
        }
        if given.is_some() {
            let bytes = at.to_le_bytes();
            let bytes = bytes.get(..if wide { 8 } else { 4 }).unwrap_or(&bytes);
            if self.memory.copy_out(offset, bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
            }
        } else {
            self.disk.files.seek(source, at, Whence::Start).map_err(failure)?;
        }
        Ok(done)
    }
}
