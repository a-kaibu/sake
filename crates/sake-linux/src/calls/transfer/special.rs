//! 装置、パイプ、数を数える口の読み書き。

use sake_files::Carried;
use std::collections::VecDeque;
use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::len64;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Device, Refusal};
use sake_guestmem::region::Region;
use crate::calls::files::failure;
use crate::calls::{Piece, Service, transfer};
use crate::end::{End, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use super::{PIPE_PIECE, COUNT_LEN, Gathered, Sink, asked};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 装置から読む。`/dev/null` は終わりで、他は頼まれた長さの全てを、0 か乱数で満たす。
    ///
    /// # 契約
    /// - 拒む: 1 バイトも写せなければ EFAULT、ホストが乱数を作れなければ `End::Host`
    /// - 後: 写した長さ @test(devices_match_linux)
    #[flux_rs::spec(fn(&mut Self, Device, &[Piece]) -> Result<u64, Failure>)]
    pub(super) fn read_device(&mut self, device: Device, pieces: &[Piece]) -> Result<u64, Failure> {
        let random = match device {
            Device::Null => return Ok(0),
            Device::Zero | Device::Full => false,
            Device::Random | Device::Urandom => true,
            // (端末の記述子の読みは、装置の読みより先に扱う)
            Device::Ptmx | Device::Tty | Device::Terminal(_) => return Err(state("端末を装置として読んだ").into()),
            Device::KernelLog => return Err(state("読むために開けない装置を読んだ").into()),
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
    pub(super) fn write_device(&mut self, device: Device, pieces: &[Piece]) -> Result<u64, Failure> {
        match device {
            Device::Null | Device::Zero => Ok(len64(transfer(asked(pieces)))),
            Device::Full => Err(Errno::NoSpace.into()),
            Device::Ptmx | Device::Tty | Device::Terminal(_) => Err(state("端末を装置として書いた").into()),
            Device::KernelLog => Err(state("書くために開けない装置へ書いた").into()),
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
    pub(in crate::calls) fn read_pipe(&mut self, fd: i32, pieces: &[Piece], nonblocking: bool) -> Result<u64, Failure> {
        let (done, carried) = self.read_pipe_carrying(fd, pieces, nonblocking)?;
        // (`read` は添えて届いた記述子を受け取れない)
        self.disk.files.release(carried).map_err(failure)?;
        Ok(done)
    }

    /// [`Service::read_pipe`] と同じに読み、ソケットに添えて届いた記述子も受け取る。記述子を運ぶ塊を読んだら、そこで終わる。
    pub(in crate::calls) fn read_pipe_carrying(&mut self, fd: i32, pieces: &[Piece], nonblocking: bool) -> Result<(u64, Carried), Failure> {
        // (ソケットは塊ごと、パイプはページごと)
        let mut page = vec![0u8; self.disk.files.socket_piece(fd).absent(Absent::NotFound, PIPE_PIECE)];
        let mut done = 0u64;
        let mut rest: VecDeque<Piece> = pieces.iter().copied().filter(|(_, len)| *len > 0).collect();
        loop {
            let wanted = rest.iter().fold(0usize, |sum, (_, len)| sum.saturating_add(transfer(*len))).min(page.len());
            let got = match self.disk.files.look(fd, page.get_mut(..wanted).ok_or_else(|| state("パイプのページの長さ"))?) {
                // (始めのページの後では待たない)
                // (読めた後の ECONNRESET は、次の読みに残る)
                Err(sake_files::Failure::Refused(Refusal::WouldBlock | Refusal::ConnectionReset)) if done > 0 => return Ok((done, Carried::default())),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) if nonblocking => return Err(Errno::Again.into()),
                Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => return Err(self.blocked_receiving(fd, 0)?),
                Err(sake_files::Failure::Refused(Refusal::ConnectionReset)) => {
                    self.disk.files.read(fd, &mut page).map_err(failure)?;
                    return Err(state("切られたソケットから読めた").into());
                }
                other => other.map_err(failure)?,
            };
            if got == 0 {
                return Ok((done, Carried::default()));
            }
            let mut left = page.get(..got).ok_or_else(|| state("見たパイプの長さ"))?;
            while let Some((at, len)) = rest.pop_front() {
                let (part, after) = left.split_at(left.len().min(transfer(len)));
                if self.memory.copy_out(at, part)? < part.len() {
                    return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok((done, Carried::default())) };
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
            let read = page.get_mut(..got).ok_or_else(|| state("読むパイプの長さ"))?;
            if self.disk.files.carries(fd) {
                let (_, carried) = self.disk.files.read_carrying(fd, read).map_err(failure)?;
                return Ok((done.saturating_add(len64(got)), carried));
            }
            self.disk.files.read(fd, read).map_err(failure)?;
            done = done.saturating_add(len64(got));
        }
    }

    /// 数を数える口から、数を一つ読む。
    ///
    /// # 契約
    /// - 拒む: 長さの合計が 8 に足りなければ EINVAL、数が 0 で待たない印があれば EAGAIN、写せなければ EFAULT (数は取り出したまま)
    /// - 後: 8 @test(event_counters_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, &[Piece]) -> Result<u64, Failure>)]
    pub(super) fn read_counter(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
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
    pub(super) fn write_counter(&mut self, fd: i32, pieces: &[Piece]) -> Result<u64, Failure> {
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
    pub(super) fn add_from(&mut self, fd: i32, at: u64, len: u64) -> Result<(), Failure> {
        if len != COUNT_LEN {
            return Err(Errno::Invalid.into());
        }
        let mut value = [0; 8];
        if self.memory.copy_in(at, &mut value)? < value.len() {
            return Err(Errno::BadAddress.into());
        }
        self.disk.files.add_count(fd, u64::from_le_bytes(value)).map_err(failure)
    }

    /// 装置か端末へ書き、書けたら書いたことをファイルの層に伝える。
    pub(super) fn write_to_device(&mut self, fd: i32, device: Device, pieces: &[Piece]) -> Result<u64, Failure> {
        let written = match device {
            Device::Ptmx | Device::Tty | Device::Terminal(_) => self.terminal_write(fd, pieces)?,
            Device::Null | Device::Zero | Device::Full | Device::Random | Device::Urandom | Device::KernelLog => self.write_device(device, pieces)?,
        };
        if written > 0 {
            self.disk.files.written_through(fd).map_err(failure)?;
        }
        Ok(written)
    }

    /// `source` から `to` へ `done` バイトを写したことを、ファイルの層に伝える。`read` なら読んだ時刻も残す。
    pub(super) fn sent(&mut self, (source, read): (i32, bool), (to, sink): (u32, Sink), done: u64) -> Result<(), Failure> {
        if read {
            self.disk.files.notice(source).map_err(failure)?;
        }
        if done > 0 {
            self.disk.files.read_through(source).map_err(failure)?;
            if let Sink::Device(_) = sink {
                self.disk.files.written_through(to.cast_signed()).map_err(failure)?;
            }
        }
        Ok(())
    }
}
