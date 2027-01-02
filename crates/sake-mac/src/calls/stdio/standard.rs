//! 標準出力と標準エラー出力の `FILE` の印と、どのストリームにも使う `fclose`・`feof`・`ferror`・`clearerr`。

use sake_core::host::{Clock, Console};
use sake_files::{Refusal, Shown};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::input::Input;

use super::streams::Stream;
use super::{EOF, OUTPUT, Service, Stop, Target, errno};
use crate::end::Case;

/// 標準出力と標準エラー出力の印。記述子 1 と 2 の順。
#[derive(Clone, Debug, Default)]
pub(super) struct Standard {
    failed: [bool; 2],
    closed: [bool; 2],
}

/// 記述子 1 と 2 の、印の並びの中の位置。
fn at(fd: i32) -> usize {
    usize::from(fd != 1)
}

impl Standard {
    /// `fclose` した。
    pub(super) fn closed(&self, fd: i32) -> bool {
        self.closed.get(at(fd)).copied() == Some(true)
    }

    /// 書けなかった (`ferror` が 1 になる)。
    pub(super) fn fail(&mut self, fd: i32) {
        if let Some(failed) = self.failed.get_mut(at(fd)) {
            *failed = true;
        }
    }

    fn failed(&self, fd: i32) -> bool {
        self.failed.get(at(fd)).copied() == Some(true)
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 標準出力が `pipe` の作ったパイプか。始めの標準出力と同じ大きさのページで溜める。
    fn piped_output(&self) -> bool {
        match self.files.stat_open(1) {
            Ok(Shown::Pipe { .. }) => true,
            Ok(Shown::Node(_) | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. }) | Err(_) => false,
        }
    }

    /// 最初に標準出力へ書くとき、macOS は記述子の `fstat` で入れ物を決める。閉じていれば errno に EBADF が残る。
    pub(super) fn prepare(&mut self) -> Result<(), Stop> {
        if self.libc.made {
            return Ok(());
        }
        self.libc.made = true;
        if self.piped_output() {
            return Ok(());
        }
        match self.outside(1) {
            Ok(Some(OUTPUT)) => Ok(()),
            Ok(_) => Err(Stop::Unmeasured(Case::Buffering)),
            Err(Stop::Errno(error)) if error == errno(Refusal::BadDescriptor) => self.set_errno(error),
            Err(other) => Err(other),
        }
    }

    /// `fclose`。溜めた分を書いてから記述子を閉じる。どちらかができなければ errno を残して `EOF`。
    pub(super) fn close_stream(&mut self, value: u64) -> Result<u64, Stop> {
        let (fd, flushed) = match self.stream(value)? {
            Target::Standard(fd) => {
                let flushed = if fd == 1 { self.flush()? } else { 0 };
                if let Some(closed) = self.libc.standard.closed.get_mut(at(fd)) {
                    *closed = true;
                }
                (fd, flushed)
            }
            Target::Opened(slot) => {
                let flushed = self.flush_opened(slot)?;
                let fd = self.opened_at(slot)?.fd;
                if let Some(entry) = self.libc.opened.get_mut(slot) {
                    *entry = None;
                }
                self.libc.heap.release(value);
                (fd, flushed)
            }
        };
        match self.files.close(fd).map_err(Stop::from) {
            Ok(()) => Ok(flushed),
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| EOF),
            Err(other) => Err(other),
        }
    }

    /// `feof`・`ferror`。標準出力と標準エラー出力は終わりに達することがない。
    pub(super) fn indicator(&mut self, value: u64, of: fn(&Stream) -> bool, output: fn(bool) -> bool) -> Result<u64, Stop> {
        let set = match self.stream(value)? {
            Target::Standard(fd) => output(self.libc.standard.failed(fd)),
            Target::Opened(slot) => of(self.opened_at(slot)?),
        };
        Ok(u64::from(set))
    }

    /// `clearerr`。
    pub(super) fn clear_indicators(&mut self, value: u64) -> Result<u64, Stop> {
        match self.stream(value)? {
            Target::Standard(fd) => {
                if let Some(failed) = self.libc.standard.failed.get_mut(at(fd)) {
                    *failed = false;
                }
            }
            Target::Opened(slot) => {
                let stream = self.opened_at(slot)?;
                (stream.ended, stream.failed) = (false, false);
            }
        }
        Ok(0)
    }

    /// 標準エラー出力への `fputs` が書けなければ、errno を残して印を立て、`EOF`。
    pub(super) fn refused_output(&mut self, fd: i32, error: u8) -> Result<u64, Stop> {
        self.libc.standard.fail(fd);
        self.set_errno(error).map(|()| EOF)
    }
}
