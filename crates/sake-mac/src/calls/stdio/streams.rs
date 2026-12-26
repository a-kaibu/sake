//! `fopen`・`fdopen` で開くストリーム。`FILE` はヒープの塊で、記述子の番号を `_file` の位置に持つ。
//!
//! ファイルに書く分は [`sake_mac_core::stdio::BLOCK`] バイトまで溜め、`fclose`・`fflush`・`exit`・`abort` で書き出す。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{Path, Refusal};
use sake_guestmem::region::Region;
use sake_mac_core::mode::{self, Mode, Parsed};
use sake_mac_core::stdio::Buffer;
use sake_process::input::Input;

use super::{EOF, Target};
use crate::calls::{OUTPUT, Service, Stop, errno};
use crate::end::Case;
use crate::flags;

/// `FILE` の大きさと、記述子の番号 (`_file`) の位置。
const FILE: u64 = 152;
const DESCRIPTOR: u64 = 18;
/// 新しいファイルの権限 (umask の前)。
const PERMISSIONS: u16 = 0o666;

/// 開いたストリーム。
#[derive(Debug)]
pub(super) struct Stream {
    /// `FILE` の番地。
    at: u64,
    fd: i32,
    writes: bool,
    held: Buffer,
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
            return self.flush_all().map(|()| 0);
        }
        match self.stream(value)? {
            Target::Standard(1) => self.flush(),
            Target::Standard(_) => Ok(0),
            Target::Opened(slot) if self.opened_at(slot)?.writes => self.flush_opened(slot),
            Target::Opened(_) => Err(Stop::Unmeasured(Case::Stream)),
        }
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
    fn add_stream(&mut self, fd: i32, writes: bool, held: Buffer) -> Result<u64, Stop> {
        let at = self.allocate(FILE)?;
        if at == 0 {
            return Ok(0);
        }
        self.clear(at, FILE)?;
        let [low, high, ..] = fd.to_le_bytes();
        if self.memory.copy_out(self.files, at.wrapping_add(DESCRIPTOR), &[low, high])? < 2 {
            return Err(Stop::Unmeasured(Case::Address));
        }
        let stream = Some(Stream { at, fd, writes, held });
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
            Ok(fd) => self.add_stream(fd, mode.writes(), Buffer::file()),
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| 0),
            Err(other) => Err(other),
        }
    }

    pub(super) fn adopt_stream(&mut self, fd: u64, how: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = fd.to_le_bytes();
        let fd = i32::from_le_bytes([a, b, c, d]);
        let Some(mode) = self.mode(how)? else { return Ok(0) };
        // (確かめたのは、パイプの標準出力に書くストリームを作る形)
        if !mode.writes() || self.outside(fd)? != Some(OUTPUT) {
            return Err(Stop::Unmeasured(Case::Stream));
        }
        self.add_stream(fd, true, Buffer::default())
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

    pub(super) fn descriptor(&mut self, value: u64) -> Result<u64, Stop> {
        let fd = match self.stream(value)? {
            Target::Standard(fd) => fd,
            Target::Opened(slot) => self.opened_at(slot)?.fd,
        };
        u64::try_from(fd).map_err(|_| Stop::Unmeasured(Case::Stream))
    }
}
