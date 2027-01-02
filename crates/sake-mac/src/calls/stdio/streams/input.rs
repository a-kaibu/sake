//! ストリームの読み込みと位置。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{Refusal, Whence};
use sake_guestmem::region::Region;
use sake_mac_core::reader::{Plan, Seek};
use sake_mac_core::stdio::BLOCK;
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;

use super::{BIG_INPUT_BLOCK, INPUT_BLOCK};
use crate::calls::stdio::{EOF, LONGEST, Target};
use crate::calls::{INPUT, Service, Stop, errno};
use crate::end::Case;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 読むストリームの位置。書くだけのストリームは、errno に EBADF を残して `None`。
    pub(in crate::calls::stdio) fn reading(&mut self, value: u64) -> Result<Option<usize>, Stop> {
        let Target::Opened(slot) = self.stream(value)? else {
            return Err(Stop::Unmeasured(Case::Stream));
        };
        let stream = self.opened_at(slot)?;
        if !stream.reads {
            stream.failed = true;
            return self.set_errno(errno(Refusal::BadDescriptor)).map(|()| None);
        }
        Ok(Some(slot))
    }

    /// 記述子から次のブロックを読む。
    pub(in crate::calls::stdio) fn block(&mut self, fd: i32) -> Result<Vec<u8>, Stop> {
        let mut block = vec![0; BLOCK];
        let got = self.read_here(fd, &mut block)?;
        block.truncate(got);
        Ok(block)
    }

    /// 標準入力のストリームの次のブロックを読む。
    pub(in crate::calls::stdio) fn piped(&mut self, slot: usize) -> Result<Vec<u8>, Stop> {
        let size = match self.opened_at(slot)?.block {
            0 => {
                let arrived = self.arrived(BIG_INPUT_BLOCK)?;
                let size = if arrived.len() > INPUT_BLOCK { BIG_INPUT_BLOCK } else { INPUT_BLOCK };
                self.opened_at(slot)?.block = size;
                size
            }
            size => size,
        };
        let data = self.arrived(size)?;
        self.drain(data.len())?;
        Ok(data)
    }

    /// `most` バイトまで読む。何も読めない読み込みは `feof` を立てる。`until` があれば、そのバイトまでで止める。
    pub(in crate::calls::stdio) fn pull(&mut self, slot: usize, most: usize, until: Option<u8>) -> Result<Vec<u8>, Stop> {
        // (読み書きのストリームは、読む前に溜めた分を書く)
        self.flush_opened(slot)?;
        let mut out = Vec::new();
        while out.len() < most {
            let fd = self.opened_at(slot)?.fd;
            if self.opened_at(slot)?.reader.ahead().is_empty() {
                let next = if self.outside(fd)? == Some(INPUT) { self.piped(slot) } else { self.block(fd) };
                let block = match next {
                    // (待つ前に、ここまでの分をストリームに戻す)
                    Err(stop @ (Stop::Wait | Stop::Blocked)) => {
                        self.opened_at(slot)?.reader.filled(out);
                        return Err(stop);
                    }
                    block => block?,
                };
                if block.is_empty() {
                    self.opened_at(slot)?.ended = true;
                    break;
                }
                self.opened_at(slot)?.reader.filled(block);
            }
            let reader = &mut self.opened_at(slot)?.reader;
            let room = most.saturating_sub(out.len());
            let ahead = reader.ahead();
            let wanted = match until.and_then(|end| ahead.iter().take(room).position(|byte| *byte == end)) {
                Some(found) => found.saturating_add(1),
                None => room,
            };
            out.extend_from_slice(reader.take(wanted));
            if until.is_some() && out.last() == until.as_ref() {
                break;
            }
        }
        Ok(out)
    }

    pub(in crate::calls::stdio) fn get(&mut self, value: u64) -> Result<u64, Stop> {
        let Some(slot) = self.reading(value)? else { return Ok(EOF) };
        Ok(self.pull(slot, 1, None)?.first().map(|byte| u64::from(*byte)).absent(Absent::PastEnd, EOF))
    }

    /// `ungetc(byte, stream)`: 次に読むバイトを戻す。`EOF` は戻せない。
    pub(in crate::calls::stdio) fn unget(&mut self, byte: u64, value: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = byte.to_le_bytes();
        let Target::Opened(slot) = self.stream(value)? else {
            return Err(Stop::Unmeasured(Case::Stream));
        };
        let stream = self.opened_at(slot)?;
        if i32::from_le_bytes([a, b, c, d]) == -1 || !stream.reads {
            return Ok(EOF);
        }
        self.flush_opened(slot)?;
        let stream = self.opened_at(slot)?;
        stream.reader.put_back(a);
        stream.ended = false;
        Ok(u64::from(a))
    }

    /// `fgets(buffer, size, stream)`: 改行までを `size - 1` バイトまで読み、0 を付ける。
    pub(in crate::calls::stdio) fn line(&mut self, buffer: u64, size: u64, value: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = size.to_le_bytes();
        let Ok(size) = usize::try_from(i32::from_le_bytes([a, b, c, d])) else { return Ok(0) };
        let Some(most) = size.checked_sub(1) else { return Ok(0) };
        let Some(slot) = self.reading(value)? else { return Ok(0) };
        let mut line = self.pull(slot, most.min(LONGEST), Some(b'\n'))?;
        if line.is_empty() && most > 0 {
            return Ok(0);
        }
        line.push(0);
        if self.memory.copy_out(self.files, buffer, &line)? < line.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(buffer)
    }

    /// `fread(buffer, size, count, stream)`: 読めた項目の数。
    pub(in crate::calls::stdio) fn fread(&mut self, buffer: u64, size: u64, count: u64, value: u64) -> Result<u64, Stop> {
        let total = size.checked_mul(count).and_then(|total| usize::try_from(total).ok()).filter(|total| *total <= LONGEST);
        let total = total.ok_or(Stop::Unmeasured(Case::Format))?;
        if total == 0 {
            return Ok(0);
        }
        let Some(slot) = self.reading(value)? else { return Ok(0) };
        let data = self.pull(slot, total, None)?;
        if self.memory.copy_out(self.files, buffer, &data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(len64(data.len()).checked_div(size).absent(Absent::DividedByZero, 0))
    }

    /// 記述子を `offset` (`whence` から) に動かし、その位置を返す。
    pub(in crate::calls::stdio) fn moved(&mut self, fd: i32, offset: i64, whence: Whence) -> Result<i64, Stop> {
        // (パイプは動かせない)
        if self.outside(fd)? == Some(INPUT) {
            return Err(Stop::from(Refusal::NotSeekable));
        }
        Ok(self.files.seek(fd, offset, whence)?)
    }

    /// `fseek(stream, offset, whence)`: 0 か、errno を残して -1。
    pub(in crate::calls::stdio) fn position(&mut self, value: u64, offset: u64, whence: u64) -> Result<u64, Stop> {
        let Target::Opened(slot) = self.stream(value)? else {
            return Err(Stop::Unmeasured(Case::Stream));
        };
        if self.opened_at(slot)?.writes {
            self.flush_opened(slot)?;
        }
        match self.reposition(slot, offset.cast_signed(), whence) {
            Ok(()) => {
                self.opened_at(slot)?.ended = false;
                Ok(0)
            }
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| EOF),
            Err(other) => Err(other),
        }
    }

    pub(in crate::calls::stdio) fn reposition(&mut self, slot: usize, offset: i64, whence: u64) -> Result<(), Stop> {
        let stream = self.opened_at(slot)?;
        let (fd, writes, ahead) = (stream.fd, stream.writes, len64(stream.reader.waiting()));
        let current = self.moved(fd, 0, Whence::Current)?;
        let base = match whence & u64::from(u32::MAX) {
            0 => 0,
            1 => current.saturating_sub_unsigned(ahead),
            2 => {
                let end = self.moved(fd, 0, Whence::End)?;
                self.moved(fd, current, Whence::Start)?;
                end
            }
            _ => return Err(Stop::from(Refusal::Invalid)),
        };
        let target = base.checked_add(offset).and_then(|target| u64::try_from(target).ok()).ok_or(Stop::from(Refusal::Invalid))?;
        let at = |position: u64| i64::try_from(position).map_err(|_| Stop::from(Refusal::Invalid));
        // (書けるストリームは、読み過ぎた分を捨てて記述子を動かすだけ)
        if writes {
            self.opened_at(slot)?.reader.clear();
        }
        let plan = if writes { Plan::Move(target) } else { self.opened_at(slot)?.reader.seek(Seek { target, offset: current.cast_unsigned() }) };
        match plan {
            Plan::Within => {}
            Plan::Move(position) => {
                self.moved(fd, at(position)?, Whence::Start)?;
            }
            Plan::Refill { at: position, skip } => {
                self.moved(fd, at(position)?, Whence::Start)?;
                let block = self.block(fd)?;
                if !self.opened_at(slot)?.reader.realigned(block, skip) {
                    self.moved(fd, at(target)?, Whence::Start)?;
                }
            }
        }
        Ok(())
    }

    /// `ftell`: 記述子の位置から、読み過ぎた分を引き、溜めた分を足す。
    pub(in crate::calls::stdio) fn tell(&mut self, value: u64) -> Result<u64, Stop> {
        let Target::Opened(slot) = self.stream(value)? else {
            return Err(Stop::Unmeasured(Case::Stream));
        };
        let stream = self.opened_at(slot)?;
        let (fd, ahead, held) = (stream.fd, len64(stream.reader.waiting()), len64(stream.held.len()));
        let current = match self.moved(fd, 0, Whence::Current) {
            Ok(current) => current.cast_unsigned(),
            // (`ftell` は `long` の -1)
            Err(Stop::Errno(error)) => return self.set_errno(error).map(|()| u64::MAX),
            Err(other) => return Err(other),
        };
        match current.saturating_add(held).checked_sub(ahead) {
            Some(at) => Ok(at),
            // (始まりより前に戻したバイトがあると、位置が無い)
            None => self.set_errno(errno(Refusal::NotSeekable)).map(|()| u64::MAX),
        }
    }

    pub(in crate::calls::stdio) fn descriptor(&mut self, value: u64) -> Result<u64, Stop> {
        let fd = match self.stream(value)? {
            Target::Standard(fd) => fd,
            Target::Opened(slot) => self.opened_at(slot)?.fd,
        };
        u64::try_from(fd).map_err(|_| Stop::Unmeasured(Case::Stream))
    }
}
