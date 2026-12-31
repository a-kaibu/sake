//! 記述子と中身の大きさ、今のディレクトリのシステムコール。

use sake_mem::guest::len64;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Counting, Path, Whence};
use sake_guestmem::region::Region;
use crate::calls::{Address, Service};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use super::{EXCLUSIVE, NONBLOCK, DIRECT, SEMAPHORE, CLOSE_ON_EXEC, status, failure, shown};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// close_range(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か、始めが終わりより大きければ EINVAL
    /// - 後: `first` から `last` までの開いている記述子を、閉じるか、旗があれば exec で閉じる印を付ける @test(files_match_linux)
    /// - 失敗: 変えうる self.disk — 置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn close_range(&mut self, first: u32, last: u32, flags: u32) -> Result<u64, Failure> {
        // (CLOSE_RANGE_UNSHARE は、表を分け合うスレッドが無いので何もしない)
        if flags & !6 != 0 || first > last {
            return Err(Errno::Invalid.into());
        }
        let limit = |fd: u32| fd.min(i32::MAX.cast_unsigned()).cast_signed();
        for fd in self.disk.files.open_between(limit(first)..=limit(last)) {
            let files = &mut self.disk.files;
            if flags & 4 == 0 { files.close(fd) } else { files.set_close_on_exec(fd, true) }.map_err(failure)?;
        }
        Ok(0)
    }

    /// lseek(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、知らない数え始めか負になる位置なら EINVAL、位置の無いものなら ESPIPE、探す所が無ければ ENXIO
    /// - 後: 新しい位置 @test(files_match_linux)
    /// - 失敗: 変えうる self.disk — 位置だけ
    #[flux_rs::spec(fn(&mut Self, i32, i64, u32) -> Result<i64, Failure>)]
    pub(super) fn seek(&mut self, fd: i32, offset: i64, whence: u32) -> Result<i64, Failure> {
        self.disk.files.opened(fd).map_err(failure)?;
        let whence = match whence {
            0 => Whence::Start,
            1 => Whence::Current,
            2 => Whence::End,
            3 => Whence::Data,
            4 => Whence::Hole,
            _ => return Err(Errno::Invalid.into()),
        };
        self.disk.files.seek(fd, offset, whence).map_err(failure)
    }

    /// pipe2(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、記述子が二つ空いていなければ EMFILE、書けない番地なら EFAULT。`O_DIRECT` と知らせのパイプは扱わない使い方
    /// - 後: `at` に読む側と書く側の記述子 @test(files_match_linux)
    /// - 失敗: 変えうる self.memory — 一つ目の記述子を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn pipe(&mut self, at: Address, flags: u32) -> Result<u64, Failure> {
        if flags & !(CLOSE_ON_EXEC | NONBLOCK | DIRECT | EXCLUSIVE) != 0 {
            return Err(Errno::Invalid.into());
        }
        if flags & (DIRECT | EXCLUSIVE) != 0 {
            return Err(Failure::Unsupported(Case::OpenFlags));
        }
        let (read, write) = self.disk.files.pipe().map_err(failure)?;
        for fd in [read, write] {
            self.disk.files.set_status(fd, status(flags & NONBLOCK)).map_err(failure)?;
            self.disk.files.set_close_on_exec(fd, flags & CLOSE_ON_EXEC != 0).map_err(failure)?;
        }
        if self.memory.copy_out(at, &[read.to_le_bytes(), write.to_le_bytes()].concat())? < 8 {
            self.disk.files.close(read).map_err(failure)?;
            self.disk.files.close(write).map_err(failure)?;
            return Err(Errno::BadAddress.into());
        }
        Ok(0)
    }

    /// eventfd2(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、記述子が空いていなければ EMFILE
    /// - 後: `initial` を持つ、数を数える口の記述子 @test(event_counters_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn counter(&mut self, initial: u32, flags: u32) -> Result<u64, Failure> {
        if flags & !(SEMAPHORE | CLOSE_ON_EXEC | NONBLOCK) != 0 {
            return Err(Errno::Invalid.into());
        }
        let counting = if flags & SEMAPHORE == 0 { Counting::Whole } else { Counting::One };
        self.disk.files.counter(initial, counting, status(flags & NONBLOCK), flags & CLOSE_ON_EXEC != 0).map(shown).map_err(failure)
    }

    /// ftruncate64(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、書けない記述子か、負の長さか、大きなファイルの印の無い記述子の届かない長さなら EINVAL、大きすぎれば EFBIG
    /// - 後: 長さは `size`。伸ばした所は 0 @test(files_match_linux)
    /// - 失敗: 変えうる self.disk — 置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, i32, i64) -> Result<u64, Failure>)]
    pub(super) fn resize_open(&mut self, fd: i32, size: i64) -> Result<u64, Failure> {
        if size < 0 {
            return Err(Errno::Invalid.into());
        }
        let answer = self.disk.files.resize_open(fd, size);
        self.sized(answer)
    }

    /// truncate64(2)。
    ///
    /// # 契約
    /// - 拒む: 負の長さなら EINVAL、名前と権限と種類が許さなければその理由
    /// - 後: 長さは `size` @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, Address, i64) -> Result<u64, Failure>)]
    pub(super) fn resize(&mut self, name: Address, size: i64) -> Result<u64, Failure> {
        if size < 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_at(name)?;
        let answer = self.disk.files.resize(Path::here(&name), size);
        self.sized(answer)
    }

    /// getcwd(2)。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら ENOENT、入りきらなければ ERANGE、書けなければ EFAULT
    /// - 後: `at` に、0 で終わる名前。その長さ (0 を含む) を返す @test(files_match_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, Address, u64) -> Result<u64, Failure>)]
    pub(super) fn current(&mut self, at: Address, len: u64) -> Result<u64, Failure> {
        let mut name = self.disk.files.current().map_err(failure)?;
        name.push(0);
        let needed = len64(name.len());
        if needed > len {
            return Err(Errno::Range.into());
        }
        if self.memory.copy_out(at, &name)? < name.len() { Err(Errno::BadAddress.into()) } else { Ok(needed) }
    }
}
