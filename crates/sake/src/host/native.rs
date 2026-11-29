//! OS の機能を使うホスト: ディレクトリ一つを記憶域の根にし、実時間で待ち、標準出力へ書く。

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use kome::{Duration, Instant, InstanceId, IoId, IoOutcome};

use super::{Clock, WallClock, Console, Control, Create, Runs, FileToken, Finished, HostPath, Input, InputEvent, OpenHow, Opened, Sound, Speaker, Screen, Frame, Storage, StorageError, Stream, Ticket, Transfer};
use crate::guest::{host_len, len64};

/// OS の機能を使うホスト。
#[derive(Debug)]
pub struct NativeHost {
    root: PathBuf,
    start: std::time::Instant,
    open: BTreeMap<FileToken, File>,
    next_token: u64,
    finished: VecDeque<Finished>,
    runs: Runs,
}

/// ゲストの結果へ対応づける OS の失敗。`io::ErrorKind` は種類が増えうるので、表に無いものは
/// 全て [`StorageError::Failed`] (実行を止める) にする。
const KNOWN_ERRORS: [(io::ErrorKind, StorageError); 5] = [
    (io::ErrorKind::NotFound, StorageError::NotFound),
    (io::ErrorKind::PermissionDenied, StorageError::AccessDenied),
    (io::ErrorKind::AlreadyExists, StorageError::AlreadyExists),
    (io::ErrorKind::IsADirectory, StorageError::IsDirectory),
    (io::ErrorKind::NotADirectory, StorageError::PathNotFound),
];

fn storage_error(error: &io::Error) -> StorageError {
    let kind = error.kind();
    KNOWN_ERRORS.iter().find(|(known, _)| *known == kind).map_or(StorageError::Failed, |(_, mapped)| *mapped)
}

/// `dir` の中で、大文字と小文字の違いを除いて `name` に一致する名前を探す。
fn find(dir: &Path, name: &str) -> Result<Option<PathBuf>, StorageError> {
    let exact = dir.join(name);
    if exact.symlink_metadata().is_ok() {
        return Ok(Some(exact));
    }
    let entries = fs::read_dir(dir).map_err(|error| storage_error(&error))?;
    for entry in entries {
        let entry = entry.map_err(|error| storage_error(&error))?;
        if entry.file_name().to_str().is_some_and(|found| found.eq_ignore_ascii_case(name)) {
            return Ok(Some(entry.path()));
        }
    }
    Ok(None)
}

impl NativeHost {
    /// `root` を記憶域の根にするホスト。
    #[must_use]
    pub fn new(root: PathBuf) -> NativeHost {
        NativeHost {
            root,
            start: std::time::Instant::now(),
            open: BTreeMap::new(),
            next_token: 1,
            finished: VecDeque::new(),
            runs: Runs::default(),
        }
    }

    /// 道筋をたどる。最後の名前が無ければ、置かれるはずの場所と `false` を返す。
    fn resolve(&self, path: &HostPath) -> Result<(PathBuf, bool), StorageError> {
        let Some((last, parents)) = path.parts().split_last() else { return Err(StorageError::IsDirectory) };
        let mut dir = self.root.clone();
        for part in parents {
            dir = find(&dir, part)?.filter(|found| found.is_dir()).ok_or(StorageError::PathNotFound)?;
        }
        Ok(match find(&dir, last)? {
            Some(found) => (found, true),
            None => (dir.join(last), false),
        })
    }

    fn transfer(&mut self, transfer: &Transfer) -> io::Result<(u64, Vec<u8>)> {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        match transfer {
            Transfer::Read { file, offset, len } => {
                let file = self.open.get_mut(file).ok_or_else(missing)?;
                file.seek(SeekFrom::Start(*offset))?;
                let mut data = Vec::new();
                file.take(u64::from(*len)).read_to_end(&mut data)?;
                data.truncate(host_len(*len));
                Ok((len64(data.len()), data))
            }
            Transfer::Write { file, offset, data } => {
                let file = self.open.get_mut(file).ok_or_else(missing)?;
                file.seek(SeekFrom::Start(*offset))?;
                file.write_all(data)?;
                Ok((len64(data.len()), Vec::new()))
            }
        }
    }
}

impl Storage for NativeHost {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let (target, existed) = self.resolve(path)?;
        if existed && target.is_dir() {
            return Err(StorageError::IsDirectory);
        }
        match (existed, how.create) {
            (false, Create::Never) => return Err(StorageError::NotFound),
            (true, Create::New) => return Err(StorageError::AlreadyExists),
            (false, Create::IfMissing | Create::New) | (true, Create::Never | Create::IfMissing) => {}
        }
        let mut options = OpenOptions::new();
        // 書き込みを求めていなくても、作る・切り詰めるには書き込みで開く必要がある。
        let alters = how.truncate || !existed;
        options.read(how.read || !how.write).write(how.write || alters).create(!existed).truncate(how.truncate);
        let file = options.open(&target).map_err(|error| storage_error(&error))?;
        let len = file.metadata().map_err(|error| storage_error(&error))?.len();
        let token = FileToken(self.next_token);
        self.next_token = self.next_token.saturating_add(1);
        self.open.insert(token, file);
        Ok(Opened { file: token, existed, len })
    }

    fn close(&mut self, file: FileToken) {
        self.open.remove(&file);
    }

    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        let (outcome, data) = match self.transfer(&transfer) {
            Ok((transferred, data)) => (IoOutcome::Done { transferred }, data),
            Err(error) => (IoOutcome::Failed { error: storage_error(&error).code(), transferred: 0 }, Vec::new()),
        };
        self.finished.push_back(Finished { ticket, outcome, data });
    }

    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 要求は受けた時点で終端している。取消より完了が先に決まっている。
    }

    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.finished.pop_front()
    }

    fn next_ready(&mut self) -> Option<Instant> {
        if self.finished.is_empty() { None } else { Some(Instant::ZERO) }
    }
}

impl Clock for NativeHost {
    fn now(&mut self) -> Instant {
        Instant::from_nanos(u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX))
    }

    fn wall(&mut self) -> WallClock {
        // 1970 年より前の時計と、2^64 * 100 ナノ秒を超える時計は、表せる端に寄せる。
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos() / 100);
        let utc = u64::try_from(since).unwrap_or(u64::MAX).saturating_add(WallClock::EPOCH_1970);
        // jiff の秒のずれは地方時 - UTC。Bias は UTC - 地方時の分。
        let offset = jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::now()).seconds();
        WallClock { utc, bias: offset.saturating_neg() / 60 }
    }

    fn sleep_until(&mut self, at: Instant) {
        let now = self.now();
        if at > now {
            std::thread::sleep(std::time::Duration::from_nanos(at.nanos().saturating_sub(now.nanos())));
        }
    }

    fn ran(&mut self, _steps: u64) {}
}

impl Screen for NativeHost {
    // コマンドの実ホストは画面を持たない。画面はゲストへ何も返さないので、捨ててもゲストの
    // 振る舞いは変わらない (画面を受け取るのは公開の接続 crate::session::Session の出力)。
    fn frame(&mut self, _frame: Frame) {}
}

impl Speaker for NativeHost {
    // コマンドの実ホストは音の装置を持たない。鳴らした音はゲストへ何も返さないので、捨てても
    // ゲストの振る舞いは変わらない (音を受け取るのは公開の接続 crate::session::Session の出力)。
    fn sound(&mut self, _sound: Sound) {}
}

impl Input for NativeHost {
    // コマンドの実ホストは入力の機器を持たない (入力は公開の接続 crate::session::Session::input で渡す)。
    fn input(&mut self, _now: Instant) -> Option<InputEvent> {
        None
    }

    fn next_input(&mut self) -> Option<Instant> {
        None
    }
}

impl Console for NativeHost {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        let result = match stream {
            Stream::Out => {
                let mut out = io::stdout().lock();
                out.write_all(bytes).and_then(|()| out.flush())
            }
            Stream::Err => {
                let mut err = io::stderr().lock();
                err.write_all(bytes).and_then(|()| err.flush())
            }
        };
        result.map_err(|error| storage_error(&error))
    }
}

impl Control for NativeHost {
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    fn halted(&mut self) -> bool {
        false
    }
}

/// 実時間の長さを kome の長さへ直す (試験と CLI の指定に使う)。
#[must_use]
pub const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}
