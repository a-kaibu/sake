//! `readv`・`writev` と、番地の列との受け渡し。番地の列の規則は `sake-mac-core` が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::Refusal;
use sake_guestmem::region::Region;
use sake_geom::Span;
use sake_mac_core::vectors::{self, Buffers, ENTRY};
use sake_process::input::Input;

use super::{Answer, BAD_ADDRESS, INPUT, Service, Stop, int};
use crate::end::Case;
use crate::calls::io::length;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `read`・`write`・`readv`・`writev`・`pread`・`pwrite`。
    pub(super) fn transferred(&mut self, number: u32, [a, b, c, d]: [u64; 4]) -> Answer {
        let fd = int(a);
        match number {
            3 => self.read(fd, &Buffers::one(Span { start: b, len: c }), None),
            4 => self.write(fd, &Buffers::one(Span { start: b, len: c }), None),
            120 => self.read_vectors(fd, b, int(c)),
            121 => self.write_vectors(fd, b, int(c)),
            // (標準入力の位置は指せない)
            153 if self.outside(fd)? == Some(INPUT) => Err(Refusal::NotSeekable.into()),
            153 => self.read(fd, &Buffers::one(Span { start: b, len: c }), Some(d.cast_signed())),
            154 => self.write(fd, &Buffers::one(Span { start: b, len: c }), Some(d.cast_signed())),
            _ => Err(Stop::Unmeasured(Case::Command)),
        }
    }

    /// `readv(fd, iov, iovcnt)`。
    fn read_vectors(&mut self, fd: i32, at: u64, count: i32) -> Answer {
        let buffers = self.vectors(at, count)?;
        self.read(fd, &buffers, None)
    }

    /// `writev(fd, iov, iovcnt)`。
    fn write_vectors(&mut self, fd: i32, at: u64, count: i32) -> Answer {
        let buffers = self.vectors(at, count)?;
        self.write(fd, &buffers, None)
    }

    /// ゲストの `struct iovec` の列。
    fn vectors(&mut self, at: u64, count: i32) -> Result<Buffers, Stop> {
        let Some(entries) = vectors::entries(count) else { return Err(Refusal::Invalid.into()) };
        let size = entries.saturating_mul(ENTRY);
        let bytes = self.take(at, size)?;
        if bytes.len() < size {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        Buffers::read(&bytes).ok_or_else(|| Refusal::Invalid.into())
    }

    /// `buffers` の指すバイトを順に読む。触れられない番地に当たれば、その前まで。
    pub(super) fn gather(&mut self, buffers: &Buffers) -> Result<Vec<u8>, Stop> {
        let mut data = Vec::new();
        for span in buffers.spans() {
            let size = length(span.len)?;
            let piece = self.take(span.start, size)?;
            let short = piece.len() < size;
            data.extend_from_slice(&piece);
            if short {
                break;
            }
        }
        Ok(data)
    }

    /// `data` を `buffers` へ順に書き、書けたバイト数を返す。触れられない番地に当たれば、その前まで。
    pub(super) fn scatter(&mut self, buffers: &Buffers, data: &[u8]) -> Result<usize, Stop> {
        let mut done = 0_usize;
        for (at, range) in buffers.pieces(data.len()) {
            let Some(piece) = data.get(range) else { return Err(Stop::Unmeasured(Case::Address)) };
            let copied = self.memory.copy_out(self.files, at, piece)?;
            done = done.saturating_add(copied);
            if copied < piece.len() {
                break;
            }
        }
        Ok(done)
    }

    /// `data` の全てを `buffers` へ書き、長さを答える。
    pub(super) fn give_all(&mut self, buffers: &Buffers, data: &[u8]) -> Answer {
        if self.scatter(buffers, data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok((sake_mem::guest::len64(data.len()), 0))
    }
}
