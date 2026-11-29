//! OS の機能を使うホスト: ディレクトリ一つを記憶域の根にし、実時間で待ち、標準出力へ書く。

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use kome::{Duration, Instant, InstanceId, IoId, IoOutcome};

use super::{fold_name, Change, Clock, WallClock, Console, Control, Create, Runs, FileToken, Finished, HostPath, Input, InputEvent, OpenHow, Opened, Sound, Speaker, Screen, Frame, Storage, StorageError, Stream, Ticket, Transfer};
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
    /// ベンチの台本の駆動 (`sake run --bench`)。無ければ入力の機器が無い。
    bench: Option<super::bench::Driver>,
}

/// ゲストの結果へ対応づける OS の失敗。`io::ErrorKind` は種類が増えうるので、表に無いものは
/// 全て [`StorageError::Failed`] (実行を止める) にする。
const KNOWN_ERRORS: [(io::ErrorKind, StorageError); 6] = [
    (io::ErrorKind::NotFound, StorageError::NotFound),
    (io::ErrorKind::DirectoryNotEmpty, StorageError::NotEmpty),
    (io::ErrorKind::PermissionDenied, StorageError::AccessDenied),
    (io::ErrorKind::AlreadyExists, StorageError::AlreadyExists),
    (io::ErrorKind::IsADirectory, StorageError::IsDirectory),
    (io::ErrorKind::NotADirectory, StorageError::PathNotFound),
];

/// # 契約
/// - 前: なし
/// - 後: 知っている入出力の失敗の種類なら対応する記憶域の失敗、他は `Failed`
fn storage_error(error: &io::Error) -> StorageError {
    let kind = error.kind();
    KNOWN_ERRORS.iter().find(|(known, _)| *known == kind).map_or(StorageError::Failed, |(_, mapped)| *mapped)
}

/// `dir` の中で、大文字と小文字の違いを除いて `name` に一致する名前を探す。
///
/// # 契約
/// - 前: なし
/// - 拒む: ディレクトリを読めなければその失敗
/// - 後: そのままの名前があればその道筋、無ければ `fold_name` で畳んで一致する最初の項目の道筋、それも無ければ `None`
/// - 失敗: 何も変えない
fn find(dir: &Path, name: &str) -> Result<Option<PathBuf>, StorageError> {
    let exact = dir.join(name);
    if exact.symlink_metadata().is_ok() {
        return Ok(Some(exact));
    }
    let entries = fs::read_dir(dir).map_err(|error| storage_error(&error))?;
    let wanted = fold_name(name);
    for entry in entries {
        let entry = entry.map_err(|error| storage_error(&error))?;
        if entry.file_name().to_str().is_some_and(|found| fold_name(found) == wanted) {
            return Ok(Some(entry.path()));
        }
    }
    Ok(None)
}

impl NativeHost {
    /// 作ってからの実時間。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 作ってからの実時間 (u64 のナノ秒の上限で止まる)
    fn elapsed(&self) -> Instant {
        Instant::from_nanos(u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX))
    }

    /// `root` を記憶域の根にするホスト。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `root` を記憶域の根にし、開いたファイルも終端も無く、時刻の起点を今にしたホスト @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    #[must_use]
    pub fn new(root: PathBuf) -> NativeHost {
        NativeHost {
            root,
            start: std::time::Instant::now(),
            open: BTreeMap::new(),
            next_token: 1,
            finished: VecDeque::new(),
            runs: Runs::default(),
            bench: None,
        }
    }

    /// ベンチの台本の駆動 ([`super::bench::Driver`]) を入力の機器にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ゲストの書く `BENCH-WAIT` の行に答えてクリックを入力として返すホスト @test(the_bench_driver_clicks_through_a_wait_on_the_native_host)
    /// - 変える: なし
    #[must_use]
    pub fn with_bench(mut self) -> NativeHost {
        self.bench = Some(super::bench::Driver::default());
        self
    }

    /// 道筋をたどる。最後の名前が無ければ、置かれるはずの場所と `false` を返す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 名前の無い道筋は `IsDirectory`、途中のディレクトリが無ければ `PathNotFound`、読めなければその失敗
    /// - 後: 途中を大文字と小文字を区別せずにたどり、最後の名前があればその道筋と `true`、無ければ置かれるはずの道筋と `false`
    /// - 失敗: 何も変えない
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

    /// # 契約
    /// - 前: なし
    /// - 拒む: 開いていない識別なら `NotFound`。位置を移せないか読み書きできなければその失敗
    /// - 後: 読み出しなら位置から最大の長さまで読んだ内容とその長さ、書き込みなら位置へ全て書いた長さ
    /// - 変える: self.open, 外のファイル
    /// - 失敗: 変えうる self.open, 外のファイル — 位置を移した後か、書く途中で止まる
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
    /// # 契約
    /// - 前: なし
    /// - 拒む: 道筋をたどれない、ディレクトリ、作らない指定で無い、新しく作る指定で既にある、ホストが開けなければ `StorageError` @test(opening_follows_the_create_rules)
    /// - 後: 求めた開き方で開き (無ければ作り、求めれば切り詰め)、新しい識別と前からあったかと長さを返す @test(opening_follows_the_create_rules)
    /// - 変える: self.next_token, self.open, 外のファイル
    /// - 失敗: 変えうる 外のファイル — 作るか切り詰めた後で長さを読めずに止まる @test(opening_follows_the_create_rules)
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

    /// # 契約
    /// - 前: なし
    /// - 拒む: 道筋をたどれなければその失敗。作るものが既にあれば `AlreadyExists`、消すものが無ければ `NotFound`、ファイルを消す先がディレクトリなら `IsDirectory`、ディレクトリを消す先がファイルなら `NotDirectory`、空でないディレクトリは `NotEmpty`、ホストの失敗はその失敗 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 後: ディレクトリを作るか、ファイルか空のディレクトリを消した @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 変える: 外のファイル
    /// - 失敗: 何も変えない @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let (target, existed) = match self.resolve(path) {
            Err(StorageError::IsDirectory) => return Err(StorageError::AccessDenied),
            other => other?,
        };
        let result = match (change, existed) {
            (Change::CreateDirectory, true) => return Err(StorageError::AlreadyExists),
            (Change::RemoveDirectory | Change::RemoveFile, false) => return Err(StorageError::NotFound),
            (Change::CreateDirectory, false) => fs::create_dir(&target),
            (Change::RemoveFile, true) if target.is_dir() => return Err(StorageError::IsDirectory),
            (Change::RemoveFile, true) => fs::remove_file(&target),
            (Change::RemoveDirectory, true) if !target.is_dir() => return Err(StorageError::NotDirectory),
            (Change::RemoveDirectory, true) => fs::remove_dir(&target),
        };
        result.map_err(|error| storage_error(&error))
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 開いたファイルを閉じる。無い識別なら何もしない @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.open
    fn close(&mut self, file: FileToken) {
        self.open.remove(&file);
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 受けた時点で転送し、その終端 (失敗なら運んだ量 0 と失敗の番号) を取り出す列の終わりへ足す @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.finished, self.open, 外のファイル
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        let (outcome, data) = match self.transfer(&transfer) {
            Ok((transferred, data)) => (IoOutcome::Done { transferred }, data),
            Err(error) => (IoOutcome::Failed { error: storage_error(&error).code(), transferred: 0 }, Vec::new()),
        };
        self.finished.push_back(Finished { ticket, outcome, data });
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 何もしない (要求は受けた時点で終端していて、取消より完了が先に決まっている) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 要求は受けた時点で終端している。取消より完了が先に決まっている。
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 終端が無ければ `None` @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 後: 受けた順の最初の終端を取り出す @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.finished
    /// - 失敗: 何も変えない @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.finished.pop_front()
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 終端が無ければ `None` @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 後: 時刻 0 (終端は受けた時点で決まっている) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    fn next_ready(&mut self) -> Option<Instant> {
        if self.finished.is_empty() { None } else { Some(Instant::ZERO) }
    }
}

impl Clock for NativeHost {
    /// # 契約
    /// - 前: なし
    /// - 後: 作ってからの実時間 (u64 のナノ秒の上限で止まる) @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 変える: なし
    fn now(&mut self) -> Instant {
        self.elapsed()
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 今の UTC の FILETIME (1970 年より前と表せないほど先は端に寄せる) と、ホストの時間帯の Bias (UTC - 地方時の分) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn wall(&mut self) -> WallClock {
        // 1970 年より前の時計と、2^64 * 100 ナノ秒を超える時計は、表せる端に寄せる。
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos() / 100);
        let utc = u64::try_from(since).unwrap_or(u64::MAX).saturating_add(WallClock::EPOCH_1970);
        // jiff の秒のずれは地方時 - UTC。Bias は UTC - 地方時の分。
        let offset = jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::now()).seconds();
        WallClock { utc, bias: offset.saturating_neg() / 60 }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: `at` が今より先なら、その時刻まで実時間で眠る @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 変える: なし
    fn sleep_until(&mut self, at: Instant) {
        let now = self.elapsed();
        if at > now {
            std::thread::sleep(std::time::Duration::from_nanos(at.nanos().saturating_sub(now.nanos())));
        }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 何もしない (実ホストは命令の数で止めない) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn ran(&mut self, _steps: u64) {}
}

impl Screen for NativeHost {
    // コマンドの実ホストは画面を持たない。画面はゲストへ何も返さないので、捨ててもゲストの
    // 振る舞いは変わらない (画面を受け取るのは公開の接続 crate::session::Session の出力)。
    /// # 契約
    /// - 前: なし
    /// - 後: ベンチの駆動があればクライアントの左上を伝え、画素は捨てる (端末の実ホストには画面が無い) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.bench
    fn frame(&mut self, frame: Frame) {
        if let Some(bench) = &mut self.bench {
            bench.frame(&frame);
        }
    }
}

impl Speaker for NativeHost {
    // コマンドの実ホストは音の装置を持たない。鳴らした音はゲストへ何も返さないので、捨てても
    // ゲストの振る舞いは変わらない (音を受け取るのは公開の接続 crate::session::Session の出力)。
    /// # 契約
    /// - 前: なし
    /// - 後: 何もしない (端末の実ホストには音の出力が無い) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn sound(&mut self, _sound: Sound) {}
}

impl Input for NativeHost {
    // コマンドの実ホストの入力の機器はベンチの駆動だけ (他の入力は公開の接続 crate::session::Session::input で渡す)。
    /// # 契約
    /// - 前: なし
    /// - 拒む: ベンチの駆動が無いか、時刻 `now` までに届くクリックが無ければ `None` @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: ベンチの駆動の、時刻 `now` までに届く一番早い出来事 @test(the_bench_driver_clicks_through_a_wait_on_the_native_host)
    /// - 変える: self.bench
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.bench.as_mut().and_then(|bench| bench.input(now))
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: ベンチの駆動が無いか、積んだクリックが無ければ `None` @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: ベンチの駆動の次の出来事の時刻 @test(the_bench_driver_clicks_through_a_wait_on_the_native_host)
    /// - 変える: なし
    fn next_input(&mut self) -> Option<Instant> {
        self.bench.as_ref().and_then(super::bench::Driver::next_input)
    }
}

impl Console for NativeHost {
    /// # 契約
    /// - 前: なし
    /// - 拒む: 標準出力か標準エラーへ書けなければその失敗 @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: 全て書いて流し出し、ベンチの駆動があれば標準出力の文字を読ませた @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.bench
    /// - 失敗: 何も変えない @test(the_command_records_replays_and_minimizes_a_native_run)
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        let now = Instant::from_nanos(u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX));
        if matches!(stream, Stream::Out)
            && let Some(bench) = self.bench.as_mut()
        {
            bench.write(now, bytes);
        }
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
    /// # 契約
    /// - 前: なし
    /// - 後: 前に返したものと違う、1 から順の実行の識別 @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 変える: self.runs
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    /// # 契約
    /// - 前: なし
    /// - 後: ベンチの駆動が台本の終わり (`BENCH-END`) を読んだら止める。他は止めない @test(each_open_gets_its_own_token_and_each_run_its_own_identity) @test(the_command_ends_a_bench_run_at_its_end_line)
    /// - 変える: なし
    fn halted(&mut self) -> bool {
        self.bench.as_ref().is_some_and(super::bench::Driver::ended)
    }
}

/// 実時間の長さを kome の長さへ直す (試験と CLI の指定に使う)。
///
/// # 契約
/// - 前: なし
/// - 後: `count` ミリ秒の長さ (u64 のナノ秒の上限で止まる) @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
#[must_use]
pub const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}
