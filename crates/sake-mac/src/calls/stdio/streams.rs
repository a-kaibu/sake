//! `fopen`・`fdopen` で開くストリーム。`FILE` はヒープの塊で、記述子の番号を `_file` の位置に持つ。
//!
//! ファイルに書く分は [`sake_mac_core::stdio::BLOCK`] バイトまで溜め、`fclose`・`fflush`・`exit`・`abort` で書き出す。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{Path, Refusal, Whence};
use sake_guestmem::region::Region;
use sake_mac_core::mode::{self, Kind, Mode, Parsed};
use sake_mac_core::reader::{Plan, Reader, Seek};
use sake_mac_core::stdio::{BLOCK, Buffer};
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;

use super::{EOF, LONGEST, Target};
use crate::calls::{INPUT, OUTPUT, Service, Stop, errno};
use crate::end::Case;
use crate::flags;

/// `FILE` の大きさと、記述子の番号 (`_file`) の位置。
const FILE: u64 = 152;
const DESCRIPTOR: u64 = 18;
/// パイプの標準入力を一度に読む長さ (`st_blksize`)。
const INPUT_BLOCK: usize = 16384;
/// 一度に [`INPUT_BLOCK`] を超えて書かれたパイプは大きくなり、`st_blksize` もこの長さになる。
const BIG_INPUT_BLOCK: usize = 65536;
/// 新しいファイルの権限 (umask の前)。
const PERMISSIONS: u16 = 0o666;

/// 開いたストリーム。
#[derive(Debug)]
pub(super) struct Stream {
    /// `FILE` の番地。
    at: u64,
    fd: i32,
    writes: bool,
    reads: bool,
    held: Buffer,
    reader: Reader,
    /// 標準入力を一度に読む長さ (始めの読み込みで決まる。まだなら 0)。
    block: usize,
    /// 終わりまで読んだ (`feof`) と、失敗した (`ferror`)。
    pub(super) ended: bool,
    pub(super) failed: bool,
}

impl Stream {
    /// 標準入力を読むストリーム (`FILE` は libSystem のデータの頁にある)。
    pub(super) fn input(at: u64) -> Stream {
        Stream { at, fd: 0, writes: false, reads: true, held: Buffer::default(), reader: Reader::default(), block: 0, ended: false, failed: false }
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `FILE *` の指すストリーム。
    pub(super) fn stream(&self, value: u64) -> Result<Target, Stop> {
        let standard = self.libc.streams.iter().find(|(known, _)| *known == value && value != 0);
        if let Some((_, descriptor)) = standard {
            return Ok(Target::Standard(i32::from(*descriptor)));
        }
        let found = self.libc.opened.iter().position(|slot| slot.as_ref().is_some_and(|stream| stream.at == value));
        found.map(Target::Opened).ok_or(Stop::Unmeasured(Case::Stream))
    }

    fn opened_at(&mut self, slot: usize) -> Result<&mut Stream, Stop> {
        self.libc.opened.get_mut(slot).and_then(Option::as_mut).ok_or(Stop::Unmeasured(Case::Stream))
    }

    pub(super) fn writes(&mut self, target: Target) -> Result<bool, Stop> {
        match target {
            Target::Standard(_) => Ok(true),
            Target::Opened(slot) => Ok(self.opened_at(slot)?.writes),
        }
    }

    /// 書けるストリーム。読むだけのストリームへの `fputs` の他の書き込みは確かめていない。
    pub(super) fn writable(&mut self, value: u64) -> Result<Target, Stop> {
        let target = self.stream(value)?;
        if self.writes(target)? { Ok(target) } else { Err(Stop::Unmeasured(Case::Stream)) }
    }

    /// `target` へ `data` (stdio の受け取る一つ分) を書く。
    pub(super) fn print(&mut self, target: Target, data: &[u8]) -> Result<(), Stop> {
        let slot = match target {
            Target::Standard(fd) => return self.print_standard(fd, data),
            Target::Opened(slot) => slot,
        };
        let stream = self.opened_at(slot)?;
        // (読み書きのストリームは、書くときに読み過ぎた分を捨てる。記述子はその後ろのまま)
        if stream.reads {
            stream.reader.clear();
            stream.ended = false;
        }
        let (fd, out) = (stream.fd, stream.held.push(data));
        if out.is_empty() { Ok(()) } else { self.emit(fd, &out) }
    }

    /// 開いたストリームの溜めた分を書く。書けなければ errno を残して `EOF`。
    fn flush_opened(&mut self, slot: usize) -> Result<u64, Stop> {
        let stream = self.opened_at(slot)?;
        let (fd, held) = (stream.fd, stream.held.take());
        if held.is_empty() {
            return Ok(0);
        }
        match self.emit(fd, &held) {
            Ok(()) => Ok(0),
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| EOF),
            Err(other) => Err(other),
        }
    }

    /// 標準出力と、開いた全てのストリームの溜めた分を書く。
    pub(super) fn flush_all(&mut self) -> Result<(), Stop> {
        self.flush()?;
        for slot in 0..self.libc.opened.len() {
            if self.libc.opened.get(slot).is_some_and(Option::is_some) {
                self.flush_opened(slot)?;
            }
        }
        Ok(())
    }

    pub(super) fn fflush(&mut self, value: u64) -> Result<u64, Stop> {
        if value == 0 {
            self.flush_all()?;
            for slot in 0..self.libc.opened.len() {
                if self.libc.opened.get(slot).is_some_and(Option::is_some) {
                    self.rewind(slot)?;
                }
            }
            return Ok(0);
        }
        match self.stream(value)? {
            Target::Standard(1) => self.flush(),
            Target::Standard(_) => Ok(0),
            Target::Opened(slot) if self.opened_at(slot)?.writes => {
                let flushed = self.flush_opened(slot)?;
                self.rewind(slot)?;
                Ok(flushed)
            }
            Target::Opened(_) => Err(Stop::Unmeasured(Case::Stream)),
        }
    }

    /// `fflush`: 読み書きのストリームが読み過ぎていれば、記述子をストリームの位置に戻す。
    fn rewind(&mut self, slot: usize) -> Result<(), Stop> {
        let stream = self.opened_at(slot)?;
        let (fd, ahead) = (stream.fd, stream.reader.waiting());
        if !stream.reads || !stream.writes || ahead == 0 {
            return Ok(());
        }
        // (戻したバイトがある形は確かめていない)
        if stream.reader.has_put_back() {
            return Err(Stop::Unmeasured(Case::Stream));
        }
        stream.reader.clear();
        let back = i64::try_from(ahead).map_err(|_| Stop::Unmeasured(Case::Stream))?;
        self.moved(fd, back.saturating_neg(), Whence::Current)?;
        Ok(())
    }

    /// 開き方の文字列。`EINVAL` は `None` (errno は書き済み)。
    fn mode(&mut self, at: u64) -> Result<Option<Mode>, Stop> {
        match mode::parse(&self.whole(at)?) {
            Parsed::Mode(mode) => Ok(Some(mode)),
            Parsed::Invalid => self.set_errno(errno(Refusal::Invalid)).map(|()| None),
            Parsed::Unmeasured => Err(Stop::Unmeasured(Case::Stream)),
        }
    }

    /// 記述子 `fd` の新しいストリームを作り、`FILE` の番地を返す。
    fn add_stream(&mut self, fd: i32, mode: Mode, held: Buffer) -> Result<u64, Stop> {
        let at = self.allocate(FILE)?;
        if at == 0 {
            return Ok(0);
        }
        self.clear(at, FILE)?;
        let [low, high, ..] = fd.to_le_bytes();
        if self.memory.copy_out(self.files, at.wrapping_add(DESCRIPTOR), &[low, high])? < 2 {
            return Err(Stop::Unmeasured(Case::Address));
        }
        let stream = Some(Stream { at, fd, writes: mode.writes(), reads: mode.reads(), held, reader: Reader::default(), block: 0, ended: false, failed: false });
        match self.libc.opened.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => *slot = stream,
            None => self.libc.opened.push(stream),
        }
        Ok(at)
    }

    pub(super) fn open_stream(&mut self, path: u64, how: u64) -> Result<u64, Stop> {
        let Some(mode) = self.mode(how)? else { return Ok(0) };
        let how = flags::opening(mode.flags(), PERMISSIONS).map_err(|_| Stop::Unmeasured(Case::Flags))?;
        let path = self.text(path)?;
        match self.files.open(Path::here(&path), how).map_err(Stop::from) {
            Ok(fd) => {
                // (追記のストリームは、初めから終わりにある)
                if mode.kind == Kind::Append {
                    self.moved(fd, 0, Whence::End)?;
                }
                self.add_stream(fd, mode, Buffer::file())
            }
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| 0),
            Err(other) => Err(other),
        }
    }

    pub(super) fn adopt_stream(&mut self, fd: u64, how: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = fd.to_le_bytes();
        let fd = i32::from_le_bytes([a, b, c, d]);
        let Some(mode) = self.mode(how)? else { return Ok(0) };
        // (確かめたのは、パイプの標準出力に書くストリームを作る形)
        if mode.reads() || self.outside(fd)? != Some(OUTPUT) {
            return Err(Stop::Unmeasured(Case::Stream));
        }
        self.add_stream(fd, mode, Buffer::default())
    }

    pub(super) fn close_stream(&mut self, value: u64) -> Result<u64, Stop> {
        let Target::Opened(slot) = self.stream(value)? else {
            return Err(Stop::Unmeasured(Case::Stream));
        };
        let flushed = self.flush_opened(slot)?;
        let fd = self.opened_at(slot)?.fd;
        if let Some(entry) = self.libc.opened.get_mut(slot) {
            *entry = None;
        }
        self.libc.heap.release(value);
        match self.files.close(fd).map_err(Stop::from) {
            Ok(()) => Ok(flushed),
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| EOF),
            Err(other) => Err(other),
        }
    }

    /// 読むストリームの位置。書くだけのストリームは、errno に EBADF を残して `None`。
    fn reading(&mut self, value: u64) -> Result<Option<usize>, Stop> {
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
    fn block(&mut self, fd: i32) -> Result<Vec<u8>, Stop> {
        let mut block = vec![0; BLOCK];
        let got = self.files.read(fd, &mut block)?;
        block.truncate(got);
        Ok(block)
    }

    /// 標準入力のストリームの次のブロックを読む。
    fn piped(&mut self, slot: usize) -> Result<Vec<u8>, Stop> {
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
    fn pull(&mut self, slot: usize, most: usize, until: Option<u8>) -> Result<Vec<u8>, Stop> {
        // (読み書きのストリームは、読む前に溜めた分を書く)
        self.flush_opened(slot)?;
        let mut out = Vec::new();
        while out.len() < most {
            let fd = self.opened_at(slot)?.fd;
            if self.opened_at(slot)?.reader.ahead().is_empty() {
                let next = if self.outside(fd)? == Some(INPUT) { self.piped(slot) } else { self.block(fd) };
                let block = match next {
                    // (待つ前に、ここまでの分をストリームに戻す)
                    Err(Stop::Wait) => {
                        self.opened_at(slot)?.reader.filled(out);
                        return Err(Stop::Wait);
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

    pub(super) fn get(&mut self, value: u64) -> Result<u64, Stop> {
        let Some(slot) = self.reading(value)? else { return Ok(EOF) };
        Ok(self.pull(slot, 1, None)?.first().map(|byte| u64::from(*byte)).absent(Absent::PastEnd, EOF))
    }

    /// `ungetc(byte, stream)`: 次に読むバイトを戻す。`EOF` は戻せない。
    pub(super) fn unget(&mut self, byte: u64, value: u64) -> Result<u64, Stop> {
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
    pub(super) fn line(&mut self, buffer: u64, size: u64, value: u64) -> Result<u64, Stop> {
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
    pub(super) fn fread(&mut self, buffer: u64, size: u64, count: u64, value: u64) -> Result<u64, Stop> {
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
    fn moved(&mut self, fd: i32, offset: i64, whence: Whence) -> Result<i64, Stop> {
        // (パイプは動かせない)
        if self.outside(fd)? == Some(INPUT) {
            return Err(Stop::from(Refusal::NotSeekable));
        }
        Ok(self.files.seek(fd, offset, whence)?)
    }

    /// `fseek(stream, offset, whence)`: 0 か、errno を残して -1。
    pub(super) fn position(&mut self, value: u64, offset: u64, whence: u64) -> Result<u64, Stop> {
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

    fn reposition(&mut self, slot: usize, offset: i64, whence: u64) -> Result<(), Stop> {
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
    pub(super) fn tell(&mut self, value: u64) -> Result<u64, Stop> {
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

    /// `feof`・`ferror`。
    pub(super) fn indicator(&mut self, value: u64, of: fn(&Stream) -> bool) -> Result<u64, Stop> {
        let Target::Opened(slot) = self.stream(value)? else {
            return Err(Stop::Unmeasured(Case::Stream));
        };
        Ok(u64::from(of(self.opened_at(slot)?)))
    }

    /// `clearerr`。標準出力と標準エラー出力の印は持たない (`feof`・`ferror` は確かめていないと断る)。
    pub(super) fn clear_indicators(&mut self, value: u64) -> Result<u64, Stop> {
        if let Target::Opened(slot) = self.stream(value)? {
            let stream = self.opened_at(slot)?;
            (stream.ended, stream.failed) = (false, false);
        }
        Ok(0)
    }

    pub(super) fn descriptor(&mut self, value: u64) -> Result<u64, Stop> {
        let fd = match self.stream(value)? {
            Target::Standard(fd) => fd,
            Target::Opened(slot) => self.opened_at(slot)?.fd,
        };
        u64::try_from(fd).map_err(|_| Stop::Unmeasured(Case::Stream))
    }
}
