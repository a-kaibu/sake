//! 記述子から、ゲストのメモリの範囲へ読む。

use sake_linux_core::socket::Message;
use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::{host_len, len64};
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Access, Whence};
use sake_guestmem::region::Region;
use crate::abi::Abi;
use crate::calls::files::failure;
use crate::calls::{Address, ToldRead, Piece, Service, TRANSFER_LIMIT, transfer};
use crate::disk::Port;
use crate::end::{Case, End, state};
use crate::errno::Errno;
use crate::input::{Arrival, Input, Span};
use crate::mman::{Failure, Waits};
use super::{VECTOR_LIMIT, FILE_PIECE, asked, whole_pieces};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `read` の記述子が、内容をプロセスの様子から作るものなら、その読み込み。
    ///
    /// # 契約
    /// - 後: `/proc/<番号>/cmdline` か `stat` を読める向きで開いた記述子なら読み込み、他は `None` @test(processes_behave_like_linux)
    pub(in crate::calls) fn told_read(&self, descriptor: u32, at: u64, count: u64) -> Option<ToldRead> {
        match self.disk.port(descriptor) {
            Ok(None) => {}
            Ok(Some(_)) | Err(_) => return None,
        }
        let fd = descriptor.cast_signed();
        let (told, from) = self.disk.files.told_read(fd)?;
        Some(ToldRead { fd, told, from, at, count, advances: true })
    }

    /// readv・writev の `count` 個の並びを `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、個数が 1024 を超えるか長さが符号つきの `long` に収まらなければ EINVAL、並びに触れられないか、利用者の番地の終わりを越える範囲があれば EFAULT
    /// - 後: 並びの順の範囲。長さの合計は一度に読み書きできる上限まで @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u32, u64, u64) -> Result<Vec<Piece>, Failure>)]
    pub(in crate::calls) fn pieces(&mut self, descriptor: u32, at: u64, count: u64) -> Result<Vec<Piece>, Failure> {
        self.disk.port(descriptor).map_err(failure)?;
        // Linux は、並びの個数を 32 ビットの数で受け取る。
        self.ranges(at, low32(count))
    }

    /// 呼んだプロセスの範囲を並べた、`count` 個の並びを `at` から読む。
    ///
    /// # 契約
    /// - 拒む: [`Service::table`] と同じ。利用者の番地の終わりを越える範囲があれば EFAULT
    /// - 後: 並びの順の範囲。長さの合計は一度に読み書きできる上限まで @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u64, u32) -> Result<Vec<Piece>, Failure>)]
    pub(in crate::calls) fn ranges(&mut self, at: u64, count: u32) -> Result<Vec<Piece>, Failure> {
        let table = self.table(at, count)?;
        // 一つだけの並びは、長さを上限で切ってから、番地を確かめる。
        let alone = table.len() == 1;
        let mut pieces = Vec::with_capacity(table.len());
        let mut left = u64::from(TRANSFER_LIMIT);
        for (start, len) in table {
            let cut = len.min(left);
            if !self.abi.reaches(start, if alone { cut } else { len }) {
                return Err(Errno::BadAddress.into());
            }
            left = left.saturating_sub(cut);
            pieces.push((start, cut));
        }
        Ok(pieces)
    }

    /// `count` 個の `struct iovec` を `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 個数が 1024 を超えるか長さが符号つきの `long` に収まらなければ EINVAL、並びに触れられなければ EFAULT
    /// - 後: 並びの順の先頭と長さ @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u64, u32) -> Result<Vec<Piece>, Failure>)]
    pub(in crate::calls) fn table(&mut self, at: u64, count: u32) -> Result<Vec<Piece>, Failure> {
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
            Abi::Arm64 | Abi::X64 => len.cast_signed() < 0,
        };
        if table.iter().any(|[_, len]| negative(*len)) {
            return Err(Errno::Invalid.into());
        }
        Ok(table.iter().map(|&[start, len]| (start, len)).collect())
    }

    /// readv(2)。`count` 個の並びは `at` にある。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら EBADF、並びを使えなければその理由、読めなければ `read` の理由
    /// - 後: 読んだ長さ。並びの長さが全て 0 なら、読めない種類の記述子でも 0 @test(transfers_end_within_the_positions_as_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u64) -> Result<u64, Failure>)]
    pub(in crate::calls) fn read_vector(&mut self, descriptor: u32, at: Address, count: u64) -> Result<u64, Failure> {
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
    pub(in crate::calls) fn read(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u64, Failure> {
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
            return Err(Failure::Waits(Waits { case: Case::EndlessPipe, done: 0, until: None, input: true, opened: None, queued: 0, reading: None }));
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
        self.disk.fed.take(done);
        Ok(len64(done))
    }

    /// ファイルか、ゲストの作ったパイプから読む。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子か種類ならその理由、1 バイトも写せなければ EFAULT、パイプなら [`Service::read_pipe`] の理由
    /// - 後: 写した長さ。位置は写した分だけ進む @test(files_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece]) -> Result<u64, Failure>)]
    pub(super) fn read_file(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
        self.reach(pieces)?;
        if let Ok(Some(_)) = self.disk.files.terminal_of(fd) {
            let read = self.terminal_read(fd, pieces)?;
            if read > 0 {
                self.disk.files.read_through(fd).map_err(failure)?;
            }
            return Ok(read);
        }
        if let Ok(Some(device)) = self.disk.files.device(fd) {
            if !self.disk.files.opened(fd).map_err(failure)?.access.reads() {
                return Err(Errno::BadDescriptor.into());
            }
            let read = self.read_device(device, pieces)?;
            if read > 0 {
                self.disk.files.read_through(fd).map_err(failure)?;
            }
            return Ok(read);
        }
        if let Some(mask) = self.disk.files.signal_mask(fd) {
            return self.read_signals(fd, mask, pieces);
        }
        if self.disk.files.counts(fd) {
            return self.read_counter(fd, pieces);
        }
        if self.disk.files.notifier_of(fd).is_ok() {
            return self.read_notifier(fd, pieces);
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
}
