//! 読み方の予告と、ファイルの間の写し。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Access, Kind, Shown, Status, Whence};
use sake_guestmem::region::Region;
use sake_linux_core::advice::{self, Span};
use sake_mem::guest::len64;

use super::{Failure, Service};
use crate::calls::files::failure;
use crate::errno::Errno;
use crate::input::Input;

/// 一度に写す大きさ。
const PIECE: u64 = 0x1_0000;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// posix_fadvise(2)。読み方の予告は何も変えないので、引数を確かめるだけ。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、パイプなら ESPIPE、長さが負か知らない番号なら EINVAL
    /// - 後: 0 @test(processes_behave_like_linux)
    pub(super) fn advise(&self, fd: i32, length: i64, advice: u32) -> Result<u64, Failure> {
        self.disk.files.opened(fd).map_err(failure)?;
        if matches!(self.disk.files.stat_open(fd).map_err(failure)?, Shown::Pipe { .. }) {
            return Err(Errno::NotSeekable.into());
        }
        advice::advised(length, advice)?;
        Ok(0)
    }

    /// copy_file_range(2)。
    ///
    /// # 契約
    /// - 拒む: Linux の順に、EBADF・EFAULT・EINVAL・EISDIR・EXDEV・EOVERFLOW
    /// - 後: 写した長さ。位置を渡せばその欄を、渡さなければ開いた位置を進める @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — 途中まで写した長さを答える
    pub(super) fn copy_range(&mut self, [from, from_at, to, to_at]: [u64; 4], length: u64, flags: u32) -> Result<u64, Failure> {
        let (from, to) = (low32(from).cast_signed(), low32(to).cast_signed());
        let source = self.disk.files.opened(from).map_err(failure)?;
        let sink = self.disk.files.opened(to).map_err(failure)?;
        let given = |service: &mut Self, at: u64| -> Result<Option<i64>, Failure> { Ok(service.given(at, 8)?.and_then(|bytes| bytes.first_chunk().copied()).map(i64::from_le_bytes)) };
        let (from_place, to_place) = (given(self, from_at)?, given(self, to_at)?);
        if flags != 0 {
            return Err(Errno::Invalid.into());
        }
        let (read, write) = (self.disk.files.stat_open(from).map_err(failure)?, self.disk.files.stat_open(to).map_err(failure)?);
        let (read, write) = match (read, write) {
            (Shown::Node(read), Shown::Node(write)) if read.kind == Kind::Directory || write.kind == Kind::Directory => return Err(Errno::IsDirectory.into()),
            (Shown::Node(read), Shown::Node(write)) if read.kind == Kind::File && write.kind == Kind::File => (read, write),
            (Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Anonymous | Shown::Socket { .. }, Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Anonymous | Shown::Socket { .. }) => return Err(Errno::Invalid.into()),
        };
        let readable = matches!(source.access, Access::Read | Access::ReadWrite);
        let writable = matches!(sink.access, Access::Write | Access::ReadWrite) && !sink.status.has(Status::APPEND);
        if !readable || !writable {
            return Err(Errno::BadDescriptor.into());
        }
        // (`/proc` の中と外は別の置き場所で、写し合えない)
        if self.disk.files.told_read(from).is_some() || self.disk.files.told_read(to).is_some() {
            return Err(Errno::CrossDevice.into());
        }
        let span = Span {
            from: match from_place {
                Some(at) => at,
                None => self.disk.files.position(from).map_err(failure)?,
            },
            to: match to_place {
                Some(at) => at,
                None => self.disk.files.position(to).map_err(failure)?,
            },
            length,
        };
        let wanted = advice::copied(span, read.size, read.number == write.number)?;
        let done = self.copy_pieces((from, span.from), (to, span.to), wanted)?;
        for ((fd, at), (place, start)) in [(from, from_at), (to, to_at)].into_iter().zip([(from_place, span.from), (to_place, span.to)]) {
            let end = start.saturating_add_unsigned(done);
            match place {
                Some(_) => {
                    if self.memory.copy_out(at, &end.to_le_bytes())? < 8 {
                        return Err(Errno::BadAddress.into());
                    }
                }
                None => {
                    self.disk.files.seek(fd, end, Whence::Start).map_err(failure)?;
                }
            }
        }
        Ok(done)
    }

    /// `wanted` バイトを少しずつ写し、写した長さを返す。初めの一片が失敗すれば、その失敗。
    fn copy_pieces(&mut self, (from, read_at): (i32, i64), (to, write_at): (i32, i64), wanted: u64) -> Result<u64, Failure> {
        let mut done = 0_u64;
        let mut piece = Vec::new();
        while done < wanted {
            piece.resize(usize::try_from(wanted.saturating_sub(done).min(PIECE)).map_err(|_| Errno::Invalid)?, 0);
            let read = self.disk.files.read_at(from, &mut piece, read_at.saturating_add_unsigned(done)).map_err(failure)?;
            let Some(bytes) = piece.get(..read).filter(|bytes| !bytes.is_empty()) else { break };
            match self.disk.files.write_at(to, bytes, write_at.saturating_add_unsigned(done)).map_err(failure) {
                Ok(()) => done = done.saturating_add(len64(bytes.len())),
                Err(refused) if done == 0 => return Err(refused),
                Err(_) => break,
            }
        }
        Ok(done)
    }
}
