//! 名前と記述子の指すものを読み書きする呼び出し (stat・getdirentries・utimes の引数)。

use sake_files::Links;
use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::{From, Dirent, Failure, Files, Kind, Path, Shown, Touch};
use sake_guestmem::region::Region;
use sake_process::input::{Arrival, Input, Span};

use super::{Answer, DONE, INPUT, PATH_MAX, Service, Stop, BAD_ADDRESS, stamp};
use crate::end::{Case, End, state};
use crate::stat;

/// 名前一つの `struct dirent`。
pub(super) fn record(entry: &Dirent) -> Result<Vec<u8>, Stop> {
    let kind: u8 = match entry.kind {
        Kind::Directory => 4,
        Kind::File => 8,
        Kind::Link => 10,
        Kind::Device(_) => 2,
        Kind::Fifo => 1,
        Kind::Socket => 12,
    };
    let mut data = entry.number.to_le_bytes().to_vec();
    // (d_seekoff は APFS では 0)
    data.extend_from_slice(&[0; 8]);
    data.extend_from_slice(&u16::try_from(entry.length).map_err(|_| Stop::Unmeasured(Case::Address))?.to_le_bytes());
    data.extend_from_slice(&u16::try_from(entry.name.len()).map_err(|_| Stop::Unmeasured(Case::Address))?.to_le_bytes());
    data.push(kind);
    data.extend_from_slice(&entry.name);
    data.resize(entry.length, 0);
    Ok(data)
}

/// `AT_FDCWD`。
const CURRENT_DIRECTORY: i32 = -2;
/// `AT_EACCESS`。
const EFFECTIVE_IDS: u32 = 0x10;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// ゲストの `at` から、0 で終わる名前を読む。終わりの 0 は含めない。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Vec<u8>, Stop>)]
    pub(super) fn text(&mut self, at: u64) -> Result<Vec<u8>, Stop> {
        let mut text = Vec::new();
        for step in 0..PATH_MAX {
            let mut byte = [0];
            if self.memory.copy_in(self.files, at.wrapping_add(step), &mut byte)? == 0 {
                return Err(Stop::Unmeasured(Case::Address));
            }
            if byte == [0] {
                return Ok(text);
            }
            text.extend_from_slice(&byte);
        }
        Err(Stop::Unmeasured(Case::Files(sake_files::Case::LongName)))
    }

    /// 名前を一つ取る操作。
    #[flux_rs::spec(fn<F>(&mut Self, u64, F) -> Result<(u64, u64), Stop>)]
    pub(super) fn named<F: FnOnce(&mut Files<S>, Path<'_>) -> Result<(), Failure>>(&mut self, at: u64, act: F) -> Answer {
        let path = self.text(at)?;
        act(self.files, Path::here(&path))?;
        Ok(DONE)
    }

    /// `faccessat(fd, path, mode, flags)`。`fd` が `AT_FDCWD` なら今のディレクトリから。
    #[flux_rs::spec(fn(&mut Self, i32, u64, u16, u32) -> Result<(u64, u64), Stop>)]
    pub(super) fn access_at(&mut self, fd: i32, at: u64, mode: u16, flags: u32) -> Answer {
        // (`AT_EACCESS` は、実効の利用者で確かめる。ファイルの層は一つの利用者で確かめる)
        if flags & !EFFECTIVE_IDS != 0 {
            return Err(Stop::Unmeasured(Case::Flags));
        }
        let from = if fd == CURRENT_DIRECTORY { From::Current } else { From::Open(fd) };
        let name = self.text(at)?;
        self.files.may(Path { from, name: &name }, mode & 7)?;
        Ok(DONE)
    }

    /// 名前を二つ取る操作。
    #[flux_rs::spec(fn<F>(&mut Self, u64, u64, F) -> Result<(u64, u64), Stop>)]
    pub(super) fn pair<F: FnOnce(&mut Files<S>, &[u8], &[u8]) -> Result<(), Failure>>(&mut self, first: u64, second: u64, act: F) -> Answer {
        let (first, second) = (self.text(first)?, self.text(second)?);
        act(self.files, &first, &second)?;
        Ok(DONE)
    }

    /// getdirentries64(2): 名前を struct dirent の並びにして `at` へ、読み始めた位置を `position` へ書く。
    #[flux_rs::spec(fn(&mut Self, i32, u64, u64, u64) -> Result<(u64, u64), Stop>)]
    pub(super) fn entries(&mut self, fd: i32, at: u64, size: u64, position: u64) -> Answer {
        let room = usize::try_from(size).map_err(|_| Stop::Unmeasured(Case::Address))?;
        let listed = self.files.read_directory(fd, room)?;
        let mut data = Vec::new();
        for entry in &listed.entries {
            data.extend(record(entry)?);
        }
        let answer = self.give(at, &data)?;
        self.give(position, &listed.position.to_le_bytes())?;
        if let Some(end) = listed.end {
            self.give(at.wrapping_add(size).wrapping_sub(4), &u32::from(end).to_le_bytes())?;
        }
        Ok(answer)
    }

    /// stat64(2) と lstat64(2): `name` の指すものを `at` へ書く。
    #[flux_rs::spec(fn(&mut Self, u64, u64, Links) -> Result<(u64, u64), Stop>)]
    pub(super) fn stat(&mut self, name: u64, at: u64, follow: Links) -> Answer {
        let path = self.text(name)?;
        let stat = self.files.stat(Path::here(&path), follow)?;
        self.put(at, stat::node(stat))
    }

    /// fstat64(2)。
    #[flux_rs::spec(fn(&mut Self, i32, u64) -> Result<(u64, u64), Stop>)]
    pub(super) fn stat_open(&mut self, fd: i32, at: u64) -> Answer {
        match self.outside(fd)? {
            Some(INPUT) => return self.stat_input(at),
            Some(_) => return self.stat_output(at),
            None => {}
        }
        // (時刻を先に見る: 残していない読んだ時刻が、ここで残る)
        let times = self.files.times_open(fd)?;
        let shown = self.files.stat_open(fd)?;
        let identity = self.files.identity();
        let data = match shown {
            Shown::Node(seen) => stat::node(seen),
            Shown::Pipe { .. } | Shown::Outside(_) => stat::pipe(shown, times, (identity.user, identity.group)),
            // (macOS の側は、ソケットを作らない)
            Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => return Err(Stop::Unmeasured(Case::Command)),
        };
        self.put(at, data)
    }

    /// 標準入力の `fstat64`: パイプの読む側。大きさは、今届いて待っている長さ。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(u64, u64), Stop>)]
    pub(super) fn stat_input(&mut self, at: u64) -> Answer {
        let now = stamp(self.host.wall());
        let waiting = if self.input.wait(Some(Span::from_nanos(0))).map_err(End::Host)? == Arrival::Bytes {
            self.pipe.seen(now);
            self.input.arrived().map_err(End::Host)?.len()
        } else {
            0
        };
        let identity = self.files.identity();
        let data = stat::input(sake_mem::guest::len64(waiting), self.pipe.times(now), (identity.user, identity.group));
        // (入れ物より多くが届いているときの大きさは、確かめていない)
        let data = data.ok_or(Stop::Unmeasured(Case::Files(sake_files::Case::Outside)))?;
        self.put(at, Some(data))
    }

    /// 標準出力と標準エラー出力の `fstat64`: パイプの書く側。書いたものはすぐに受け取られるので、大きさは 0。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(u64, u64), Stop>)]
    pub(super) fn stat_output(&mut self, at: u64) -> Answer {
        let times = self.pipe.sent_times(stamp(self.host.wall()));
        let identity = self.files.identity();
        self.put(at, stat::output(times, (identity.user, identity.group)))
    }

    /// `struct stat` を `at` へ書く。
    #[flux_rs::spec(fn(&mut Self, u64, Option<Vec<u8>>) -> Result<(u64, u64), Stop>)]
    pub(super) fn put(&mut self, at: u64, data: Option<Vec<u8>>) -> Answer {
        let data = data.ok_or(Stop::End(state("struct stat に入らない数がある")))?;
        if self.memory.copy_out(self.files, at, &data)? < data.len() {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        Ok(DONE)
    }

    /// `utimes` の頼む時刻。番地が 0 なら、二つとも今。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Touch, Stop>)]
    pub(super) fn wanted(&mut self, at: u64) -> Result<Touch, Stop> {
        if at == 0 {
            return Ok(Touch::NOW);
        }
        let mut timevals = [[0; 16]; 2];
        for (timeval, step) in timevals.iter_mut().zip([0, 16]) {
            if self.memory.copy_in(self.files, at.wrapping_add(step), timeval)? < timeval.len() {
                return Err(Stop::Errno(BAD_ADDRESS));
            }
        }
        Ok(stat::touch(timevals))
    }
}
