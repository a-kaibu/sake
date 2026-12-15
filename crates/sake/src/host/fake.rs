//! 制御できるホスト。時刻は仮想で、完了の遅れ・部分結果・失敗・取消の扱い・重複通知を指定できる。
//!
//! 同じ内容と同じ指定からは、同じ順序で同じ結果を返す。

use std::collections::{BTreeMap, BTreeSet};

use kome::{Duration, Instant, InstanceId, IoId, IoOutcome};

use super::{Change, Clock, WallClock, Console, Control, Create, Runs, FileToken, Finished, HostPath, Input, InputEvent, Listed, ListedKind, OpenHow, Output, Pending, Opened, Ready, Sound, SoundStream, Speaker, Screen, Frame, Storage, SystemFonts, StorageError, Stream, Ticket, Transfer};
use crate::svc::audio::Ring;
use crate::guest::{host_len, len64};

/// 取消の要求への応じ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelPolicy {
    /// 終端していなければ、取り消されたものとして直ちに終端する。
    Honor,
    /// 要求を無視し、元の結果のまま終端する (取消より完了が先に決まっていた場合)。
    Ignore,
}

/// 要求の終端の時刻を、ホストが前もって答えるか ([`Storage::next_ready`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// 終端の時刻を答える ([`Ready::At`])。
    Announced,
    /// 終端するまで時刻を答えない ([`Ready::Pending`]、非同期の読み出しの実ホスト)。終端は
    /// [`Storage::await_ready`] で待つ。
    Unannounced,
}

/// 記憶域の振る舞い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behavior {
    /// 要求から終端までの時間。
    pub latency: Duration,
    /// 終端の時刻を前もって答えるか。
    pub timing: Timing,
    /// 一度の転送 (読み出しと書き込み) で運ぶ最大のバイト数。
    pub chunk: Option<u32>,
    /// 転送の代わりに返す失敗。
    pub fail: Option<StorageError>,
    /// 取消の要求への応じ方。
    pub cancel: CancelPolicy,
    /// 終端を二度通知するか。
    pub duplicate: bool,
    /// ゲストの命令一つにつき進める時刻。
    pub step_cost: Duration,
    /// この数の命令を実行した後は、実行を受け付けない ([`Control::halted`])。
    pub halt_after: Option<u64>,
    /// 時刻 0 の壁時計。壁時計は時刻と同じだけ進む。
    pub wall: WallClock,
}

impl Default for Behavior {
    fn default() -> Behavior {
        Behavior {
            latency: Duration::from_nanos(0),
            timing: Timing::Announced,
            chunk: None,
            fail: None,
            cancel: CancelPolicy::Honor,
            duplicate: false,
            step_cost: Duration::from_nanos(0),
            halt_after: None,
            wall: Behavior::WALL,
        }
    }
}

impl Behavior {
    /// 既定の時刻 0 の壁時計: 2026 年 1 月 1 日 0 時 (UTC)、日本の標準時。
    pub const WALL: WallClock = WallClock { utc: WallClock::EPOCH_1970 + 1_767_225_600 * 10_000_000, bias: -540 };
}

#[derive(Debug)]
struct Waiting {
    ready: Instant,
    finished: Finished,
    /// まだ通知する回数。
    deliveries: u8,
}

/// 実行が終わった後に、ホストから見える全て ([`FakeHost::seen`])。二つの実行 (参照実行器と翻訳した
/// 実行など) が同じだったことは、これが等しいことで確かめる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 仮想の時刻。
    pub now: Instant,
    /// 記憶域の全てのファイルと内容 (書いたファイルを含む)。
    pub files: BTreeMap<HostPath, Vec<u8>>,
    /// 作ったディレクトリと、消したファイルの上のディレクトリ (ファイルの途中のディレクトリは含めない)。
    pub directories: BTreeSet<HostPath>,
    /// 開いたままのファイル。
    pub open: Vec<HostPath>,
    /// 終端を通知していない転送の数。
    pub waiting: usize,
    /// 標準出力。
    pub stdout: Vec<u8>,
    /// 標準エラー。
    pub stderr: Vec<u8>,
    /// 受けた転送の数。
    pub submitted: u64,
    /// 受けた取消の数。
    pub cancels: u64,
    /// 受けた出力 (鳴らした音と見せた画面を、受けた順に混ぜて。種類の間の順も比べる)。
    pub outputs: Vec<Output>,
    /// 音声の callback が取り出す列。
    pub rings: BTreeMap<SoundStream, Ring>,
    /// 届けていない入力。
    pub inputs: Vec<(Instant, InputEvent)>,
    /// 実行した命令の数。
    pub ran: u64,
}

/// 制御できるホスト。
#[derive(Debug)]
pub struct FakeHost {
    behavior: Behavior,
    now: Instant,
    /// 大文字と小文字の違いを除いた道筋から内容へ。
    files: BTreeMap<HostPath, Vec<u8>>,
    /// ファイルを持たなくてもあるディレクトリ (大文字と小文字の違いを除いた道筋)。
    directories: BTreeSet<HostPath>,
    /// 大文字と小文字の違いを除いた道筋から、置いたときの最後の名前の綴りへ ([`Storage::list`] が返す名前)。
    spelled: BTreeMap<HostPath, String>,
    open: BTreeMap<FileToken, HostPath>,
    next_token: u64,
    /// 受けた順。
    waiting: Vec<Waiting>,
    out: Vec<u8>,
    err: Vec<u8>,
    submitted: u64,
    cancels: u64,
    /// 受けた音と画面 (受けた順に混ぜて)。
    outputs: Vec<Output>,
    /// 流れごとの、音声の callback が取り出す列。
    rings: BTreeMap<SoundStream, Ring>,
    /// 届ける入力 (届く時刻の順。同じ時刻なら足した順)。
    inputs: Pending,
    runs: Runs,
    /// 実行した命令の数。
    ran: u64,
    /// 時計を進めず、終端した要求も無いまま戻った [`Storage::await_ready`] の数 (空回り)。
    idle_awaits: u64,
    /// システムのフォント (名前からバイト列へ)。
    fonts: std::collections::BTreeMap<String, Vec<u8>>,
}

impl FakeHost {
    /// 空の記憶域を持つホスト。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 空の記憶域、時刻 0、出力・音・画面・入力の無い、`behavior` の振る舞いのホスト @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn new(behavior: Behavior) -> FakeHost {
        FakeHost {
            behavior,
            now: Instant::ZERO,
            files: BTreeMap::new(),
            directories: BTreeSet::new(),
            spelled: BTreeMap::new(),
            open: BTreeMap::new(),
            next_token: 1,
            waiting: Vec::new(),
            out: Vec::new(),
            err: Vec::new(),
            submitted: 0,
            cancels: 0,
            outputs: Vec::new(),
            rings: BTreeMap::new(),
            inputs: Pending::default(),
            runs: Runs::default(),
            ran: 0,
            idle_awaits: 0,
            fonts: std::collections::BTreeMap::new(),
        }
    }

    /// ホストから見える全て。全ての欄を分けて読むので、欄を足すと (ここで扱うまで) ビルドが通らない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 時刻・ファイル・ディレクトリ・開いたファイルの道筋・終端を通知していない転送の数・出力・要求と取消の数・音・画面・音の列・届けていない入力・命令の数の写し @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn seen(&self) -> Seen {
        let FakeHost { behavior: _, now, files, directories, spelled: _, open, next_token: _, waiting, out, err, submitted, cancels, outputs, rings, inputs, runs: _, ran, idle_awaits: _, fonts: _ } = self;
        Seen {
            now: *now,
            files: files.clone(),
            directories: directories.clone(),
            open: open.values().cloned().collect(),
            waiting: waiting.len(),
            stdout: out.clone(),
            stderr: err.clone(),
            submitted: *submitted,
            cancels: *cancels,
            outputs: outputs.clone(),
            rings: rings.clone(),
            inputs: inputs.iter().cloned().collect(),
            ran: *ran,
        }
    }

    /// ファイルを置く。道筋は `/` で区切る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `/` で区切った道筋の、大文字と小文字の違いを除いた形のファイルの内容を `contents` にする (あれば置き換える) @test(the_fake_host_follows_the_model)
    /// - 変える: self.files, self.spelled
    pub fn add_file(&mut self, path: &str, contents: &[u8]) {
        self.spell(&spelled_path(path));
        self.files.insert(spelled_path(path).folded(), contents.to_vec());
    }

    /// システムのフォントを置く (試験用の備え)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 名前 `name` のシステムのフォントのファイルの内容を `contents` にする @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
    /// - 変える: self.fonts
    pub fn add_system_font(&mut self, name: &str, contents: &[u8]) {
        self.fonts.insert(name.to_owned(), contents.to_vec());
    }

    /// 道筋 `path` の各々の段の綴りを、まだ覚えていなければ覚える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `path` の各々の前の部分の畳んだ形から、その最後の名前の綴りへ (既にあれば変えない) @test(listings_agree_between_the_native_and_fake_hosts)
    /// - 変える: self.spelled
    fn spell(&mut self, path: &HostPath) {
        let mut prefix = Vec::with_capacity(path.parts().len());
        for part in path.parts() {
            prefix.push(part.clone());
            self.spelled.entry(HostPath::new(prefix.clone()).folded()).or_insert_with(|| part.clone());
        }
    }

    /// ファイルの内容。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: その道筋のファイルが無ければ `None` @test(the_fake_host_follows_the_model)
    /// - 後: 大文字と小文字を区別せずに探したファイルの内容 @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(&spelled_path(path).folded()).map(Vec::as_slice)
    }

    /// 振る舞いを変える。受け付け済みの要求には及ばない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: これから受ける要求と命令の振る舞いを `behavior` にする (受け付け済みの要求には及ばない) @test(the_fake_host_follows_the_model)
    /// - 変える: self.behavior
    pub const fn set_behavior(&mut self, behavior: Behavior) {
        self.behavior = behavior;
    }

    /// 標準出力へ書かれた内容。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 標準出力へ書かれた内容 (書かれた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn stdout(&self) -> &[u8] {
        &self.out
    }

    /// 標準エラー出力へ書かれた内容。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 標準エラー出力へ書かれた内容 (書かれた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn stderr(&self) -> &[u8] {
        &self.err
    }

    /// 開いたままのファイルの数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 開いて閉じていないファイルの数 @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn open_files(&self) -> usize {
        self.open.len()
    }

    /// 受けた要求の数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 受けた転送の要求の数 @test(sake::headless the_same_inputs_give_the_same_run)
    #[must_use]
    pub const fn submitted(&self) -> u64 {
        self.submitted
    }

    /// 受けた取消の要求の数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 受けた取消の要求の数 @test(a_process_exit_cancels_a_pending_read)
    #[must_use]
    pub const fn cancels(&self) -> u64 {
        self.cancels
    }

    /// `path` がディレクトリか (根、作ったディレクトリ、またはどれかのファイルかディレクトリの途中にある)。
    ///
    /// # 契約
    /// - 前: `path` は大文字と小文字の違いを除いた形
    /// - 後: 道筋が根か、作ったディレクトリか、どれかのファイルかディレクトリの道筋の途中にあれば真 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn is_directory(&self, path: &HostPath) -> bool {
        let parts = path.parts();
        let inside = |other: &HostPath| other.parts().len() > parts.len() && other.parts().starts_with(parts);
        parts.is_empty() || self.directories.contains(path) || self.files.keys().any(inside) || self.directories.iter().any(inside)
    }

    /// `path` の下に何かあるか。
    ///
    /// # 契約
    /// - 前: `path` は大文字と小文字の違いを除いた形
    /// - 後: どれかのファイルかディレクトリが `path` の下にあれば真 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn has_children(&self, path: &HostPath) -> bool {
        let parts = path.parts();
        let inside = |other: &HostPath| other.parts().len() > parts.len() && other.parts().starts_with(parts);
        self.files.keys().any(inside) || self.directories.iter().any(inside)
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 失敗を指定していればその失敗。開いていないファイルなら Failed。読み出しは位置からの内容 (一度に `chunk` まで、終わりで短い)、書き込みは位置へ書き (一度に `chunk` まで、足りなければ 0 で伸ばす) その量
    /// - 変える: self.files
    fn transfer(&mut self, transfer: &Transfer) -> (IoOutcome, Vec<u8>) {
        if let Some(error) = self.behavior.fail {
            return (IoOutcome::Failed { error: error.code(), transferred: 0 }, Vec::new());
        }
        let failed = (IoOutcome::Failed { error: StorageError::Failed.code(), transferred: 0 }, Vec::new());
        match transfer {
            Transfer::Read { file, offset, len } => {
                let Some(contents) = self.open.get(file).and_then(|path| self.files.get(path)) else { return failed };
                let len = self.behavior.chunk.map_or(*len, |chunk| chunk.min(*len));
                let start = usize::try_from(*offset).unwrap_or(usize::MAX).min(contents.len());
                let end = start.saturating_add(host_len(len)).min(contents.len());
                let data = contents.get(start..end).map(<[u8]>::to_vec).unwrap_or_default();
                (IoOutcome::Done { transferred: len64(data.len()) }, data)
            }
            Transfer::Write { file, offset, data } => {
                let Some(contents) = self.open.get(file).and_then(|path| self.files.get_mut(path)) else {
                    return failed;
                };
                // 短い転送: 一度に `chunk` バイトまでしか書かない。
                let data = data.bytes();
                let data = match self.behavior.chunk {
                    Some(chunk) => data.get(..host_len(chunk).min(data.len())).unwrap_or(data),
                    None => data,
                };
                let start = usize::try_from(*offset).unwrap_or(usize::MAX);
                let end = start.saturating_add(data.len());
                if contents.len() < end {
                    contents.resize(end, 0);
                }
                match contents.get_mut(start..end) {
                    Some(target) => target.copy_from_slice(data),
                    None => return failed,
                }
                (IoOutcome::Done { transferred: len64(data.len()) }, Vec::new())
            }
        }
    }
}

impl Storage for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 拒む: 根かディレクトリは IsDirectory。無いファイルで、親がディレクトリでなければ PathNotFound、作らない指定なら NotFound。あるファイルを新しく作る指定なら AlreadyExists @test(the_fake_host_follows_the_model)
    /// - 後: 無ければ空のファイルを作り、切り詰める指定なら空にして、開くたびに違う識別で開き、在ったかと長さを返す @test(the_fake_host_follows_the_model)
    /// - 変える: self.files, self.spelled, self.next_token, self.open
    /// - 失敗: 何も変えない @test(the_fake_host_follows_the_model)
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let original = path;
        let path = path.folded();
        if path.parts().is_empty() || self.is_directory(&path) {
            return Err(StorageError::IsDirectory);
        }
        let existed = self.files.contains_key(&path);
        if !existed {
            let parent = HostPath::new(path.parts().split_last().map_or_else(Vec::new, |(_, parent)| parent.to_vec()));
            if !parent.parts().is_empty() && !self.is_directory(&parent) {
                return Err(StorageError::PathNotFound);
            }
            match how.create {
                Create::Never => return Err(StorageError::NotFound),
                Create::IfMissing | Create::New => {
                    self.files.insert(path.clone(), Vec::new());
                    self.spell(original);
                }
            }
        } else if how.create == Create::New {
            return Err(StorageError::AlreadyExists);
        }
        if how.truncate
            && let Some(contents) = self.files.get_mut(&path)
        {
            contents.clear();
        }
        let len = self.files.get(&path).map_or(0, |contents| u64::try_from(contents.len()).unwrap_or(u64::MAX));
        let file = FileToken(self.next_token);
        self.next_token = self.next_token.saturating_add(1);
        self.open.insert(file, path);
        Ok(Opened { file, existed, len })
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 名前の無い道筋は AccessDenied、親がディレクトリでなければ PathNotFound。作るものが既にあれば AlreadyExists。消すものが無ければ NotFound、ファイルを消す先がディレクトリなら IsDirectory、ディレクトリを消す先がファイルなら NotDirectory、空でなければ NotEmpty @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 後: ディレクトリを作るか、ファイルか空のディレクトリを消す。ファイルを消したら、その上のディレクトリは残す @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 変える: self.files, self.directories, self.spelled
    /// - 失敗: 何も変えない @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let original = path;
        let path = path.folded();
        let Some((_, parent)) = path.parts().split_last() else { return Err(StorageError::AccessDenied) };
        let parent = HostPath::new(parent.to_vec());
        if !self.is_directory(&parent) {
            return Err(StorageError::PathNotFound);
        }
        let (file, directory) = (self.files.contains_key(&path), self.is_directory(&path));
        match change {
            Change::CreateDirectory if file || directory => Err(StorageError::AlreadyExists),
            Change::CreateDirectory => {
                self.directories.insert(path);
                self.spell(original);
                Ok(())
            }
            Change::RemoveFile if directory => Err(StorageError::IsDirectory),
            Change::RemoveFile if !file => Err(StorageError::NotFound),
            Change::RemoveFile => {
                self.files.remove(&path);
                self.spelled.remove(&path);
                if !parent.parts().is_empty() {
                    self.directories.insert(parent);
                }
                Ok(())
            }
            Change::RemoveDirectory if file => Err(StorageError::NotDirectory),
            Change::RemoveDirectory if !directory => Err(StorageError::NotFound),
            Change::RemoveDirectory if self.has_children(&path) => Err(StorageError::NotEmpty),
            Change::RemoveDirectory => {
                self.directories.remove(&path);
                self.spelled.remove(&path);
                Ok(())
            }
        }
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: ファイルなら `NotDirectory`、無いディレクトリは親がディレクトリなら `NotFound`、でなければ `PathNotFound`
    /// - 後: すぐ下のファイル (長さも) とディレクトリ (作ったものと、より下のものの途中にあるもの) の、置いたときの綴りの名前の順 @test(listings_agree_between_the_native_and_fake_hosts)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let path = path.folded();
        if self.files.contains_key(&path) {
            return Err(StorageError::NotDirectory);
        }
        if !self.is_directory(&path) {
            let parent = HostPath::new(path.parts().split_last().map_or_else(Vec::new, |(_, parent)| parent.to_vec()));
            return Err(if self.is_directory(&parent) { StorageError::NotFound } else { StorageError::PathNotFound });
        }
        let depth = path.parts().len();
        let mut children: BTreeMap<HostPath, ListedKind> = BTreeMap::new();
        let below = |other: &HostPath| other.parts().len() > depth && other.parts().starts_with(path.parts());
        for (file, contents) in &self.files {
            if below(file) {
                let child = HostPath::new(file.parts().get(..depth.saturating_add(1)).unwrap_or_default().to_vec());
                let kind = if file.parts().len() == depth.saturating_add(1) { ListedKind::File { len: len64(contents.len()) } } else { ListedKind::Directory };
                children.insert(child, kind);
            }
        }
        for directory in &self.directories {
            if below(directory) {
                children.insert(HostPath::new(directory.parts().get(..depth.saturating_add(1)).unwrap_or_default().to_vec()), ListedKind::Directory);
            }
        }
        let mut listed = Vec::with_capacity(children.len());
        for (child, kind) in children {
            let folded = child.parts().last().cloned().unwrap_or_default();
            let name = self.spelled.get(&child).cloned().unwrap_or(folded);
            listed.push(Listed { name, kind });
        }
        listed.sort();
        Ok(listed)
    }

    /// # 契約
    /// - 前: なし
    /// - 後: そのファイルを閉じる (知らない識別なら何もしない) @test(the_fake_host_follows_the_model)
    /// - 変える: self.open
    fn close(&mut self, file: FileToken) {
        self.open.remove(&file);
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 受けた数を一つ増やし、今の振る舞いで転送した結果を、`now` に遅れを足した時刻に (重複を指定すれば二度) 通知する転送として積む @test(short_transfers_are_continued_until_the_request_is_whole)
    /// - 変える: self.files, self.submitted, self.waiting
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        self.submitted = self.submitted.saturating_add(1);
        let (outcome, data) = self.transfer(&transfer);
        let ready = now.checked_add(self.behavior.latency).unwrap_or(now);
        let deliveries = if self.behavior.duplicate { 2 } else { 1 };
        self.waiting.push(Waiting { ready, finished: Finished { ticket, outcome, data }, deliveries });
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 取消の数を一つ増やす。取消に応じるなら、その要求のまだ通知の時刻が来ていない転送を、今の時刻に取り消された結果で通知するものにする @test(a_process_exit_cancels_a_pending_read)
    /// - 変える: self.cancels, self.waiting
    fn cancel(&mut self, io: IoId, now: Instant) {
        self.cancels = self.cancels.saturating_add(1);
        if self.behavior.cancel == CancelPolicy::Ignore {
            return;
        }
        for waiting in &mut self.waiting {
            if waiting.finished.ticket.io == io && waiting.ready > now {
                waiting.ready = now;
                waiting.finished.outcome = IoOutcome::Cancelled { transferred: 0 };
                waiting.finished.data.clear();
            }
        }
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 通知の時刻が `now` までの転送が無ければ `None` @test(slow_storage_does_not_change_the_result_and_time_passes)
    /// - 後: 積んだ順で最初の時刻の来た転送の結果。通知の残りが無くなれば外す @test(duplicate_completions_are_ignored)
    /// - 変える: self.waiting
    fn poll(&mut self, now: Instant) -> Option<Finished> {
        let at = self.waiting.iter().position(|waiting| waiting.ready <= now)?;
        let waiting = self.waiting.get_mut(at)?;
        waiting.deliveries = waiting.deliveries.saturating_sub(1);
        if waiting.deliveries == 0 { Some(self.waiting.remove(at).finished) } else { Some(waiting.finished.clone()) }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 積んだ転送が無ければ `Idle` @test(the_fake_host_follows_the_model)。時刻を答えるなら積んだ転送の最も早い通知の時刻の `At` @test(slow_storage_does_not_change_the_result_and_time_passes)。答えないなら、通知の時刻の来た転送があればその最も早い時刻の `At`、無ければ `Pending` @test(unannounced_completions_give_the_same_run_without_idle_waits)
    /// - 変える: なし
    fn next_ready(&mut self) -> Ready {
        let Some(first) = self.waiting.iter().map(|waiting| waiting.ready).min() else { return Ready::Idle };
        match self.behavior.timing {
            Timing::Announced => Ready::At(first),
            Timing::Unannounced if first <= self.now => Ready::At(first),
            Timing::Unannounced => Ready::Pending,
        }
    }

    /// # 契約
    /// - 前: 積んだ転送があるか、`until` がある
    /// - 後: 仮想の時刻を、積んだ転送の最も早い通知の時刻と `until` の早い方 (今より前なら今) にする。時刻が進まず通知の時刻の来た転送も無ければ空回りの数を一つ増やす @test(unannounced_completions_give_the_same_run_without_idle_waits)
    /// - 変える: self.now, self.idle_awaits
    fn await_ready(&mut self, until: Option<Instant>) {
        let first = self.waiting.iter().map(|waiting| waiting.ready).min();
        let target = match (first, until) {
            (Some(first), Some(until)) => Some(first.min(until)),
            (Some(at), None) | (None, Some(at)) => Some(at),
            (None, None) => None,
        };
        let before = self.now;
        if let Some(target) = target {
            self.now = self.now.max(target);
        }
        let finished = first.is_some_and(|first| first <= self.now);
        if self.now == before && !finished {
            self.idle_awaits = self.idle_awaits.saturating_add(1);
        }
    }
}

impl Clock for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 後: 仮想の時刻 @test(the_fake_host_follows_the_model)
    /// - 変える: なし
    fn now(&mut self) -> Instant {
        self.now
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 振る舞いの時刻 0 の壁時計に、仮想の時刻を 100 ナノ秒の単位で足した壁時計 @test(the_fake_host_follows_the_model)
    /// - 変える: なし
    fn wall(&mut self) -> WallClock {
        let start = self.behavior.wall;
        WallClock { utc: start.utc.saturating_add(self.now.nanos() / 100), bias: start.bias }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 仮想の時刻を `at` と今の遅くない方にする @test(the_fake_host_follows_the_model)
    /// - 変える: self.now
    fn sleep_until(&mut self, at: Instant) {
        self.now = self.now.max(at);
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 命令の数に `steps` を足し、仮想の時刻を一つの命令の時間の `steps` 倍だけ (あふれれば進めずに) 進める @test(the_fake_host_follows_the_model)
    /// - 変える: self.now, self.ran
    fn ran(&mut self, steps: u64) {
        self.ran = self.ran.saturating_add(steps);
        let nanos = self.behavior.step_cost.nanos().saturating_mul(steps);
        self.now = self.now.checked_add(Duration::from_nanos(nanos)).unwrap_or(self.now);
    }
}

impl FakeHost {
    /// 時計を進めず、終端した要求も無いまま戻った [`Storage::await_ready`] の数 (空回り)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 空回りした待ちの数 @test(unannounced_completions_give_the_same_run_without_idle_waits)
    #[must_use]
    pub const fn idle_awaits(&self) -> u64 {
        self.idle_awaits
    }

    /// 受けた音と画面 (受けた順に混ぜて)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 受けた音と画面 (受けた順に混ぜて) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn outputs(&self) -> &[Output] {
        &self.outputs
    }

    /// 受けた音 (受けた順)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 受けた出力のうちの音 (受けた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn sounds(&self) -> Vec<Sound> {
        let mut sounds = Vec::new();
        for output in &self.outputs {
            if let Output::Sound(sound) = output {
                sounds.push(sound.clone());
            }
        }
        sounds
    }

    /// 見せた画面 (受けた順)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 受けた出力のうちの画面 (受けた順) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn frames(&self) -> Vec<Frame> {
        let mut frames = Vec::new();
        for output in &self.outputs {
            if let Output::Frame(frame) = output {
                frames.push(frame.clone());
            }
        }
        frames
    }

    /// 音声の callback として、流れ `stream` の列から `out` を埋める。流れが無ければ `false`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 流れがあれば、その列の先頭から `out` を埋め (足りない分は無音) 真。無ければ何も書かず偽 @test(the_fake_host_follows_the_model)
    /// - 変える: out, self.rings
    pub fn pull(&mut self, stream: SoundStream, out: &mut [u8]) -> bool {
        match self.rings.get_mut(&stream) {
            Some(ring) => {
                ring.pull(out);
                true
            }
            None => false,
        }
    }

    /// 流れの列 (取り出した後も、閉じた後も残る)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 開いたことの無い流れなら `None` @test(the_fake_host_follows_the_model)
    /// - 後: その流れの列 (取り出した後も閉じた後も残る) @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn ring(&self, stream: SoundStream) -> Option<&Ring> {
        self.rings.get(&stream)
    }
}

/// `/` で区切った道筋の、大文字と小文字の違いを除いた形 (空の部分は飛ばす)。
///
/// # 契約
/// - 前: なし
/// - 後: `/` で区切った空でない部分を、綴りを変えずに順に並べた道筋 @test(listings_agree_between_the_native_and_fake_hosts)
fn spelled_path(path: &str) -> HostPath {
    // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で集める。
    let mut parts = Vec::new();
    for part in path.split('/') {
        if !part.is_empty() {
            parts.push(String::from(part));
        }
    }
    HostPath::new(parts)
}

/// 一つの流れの列の容量 (秒)。
const RING_SECONDS: u32 = 2;

impl Screen for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 後: 画面を受けた出力の終わりに足す @test(the_fake_host_follows_the_model)
    /// - 変える: self.outputs
    fn frame(&mut self, frame: Frame) {
        self.outputs.push(Output::Frame(frame));
    }
}

impl Speaker for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 後: 開けば 2 秒分の大きさの無音の列を作り (あれば作り直し)、鳴らせばその流れの列へ空きに収まる分を積み、音を受けた順の終わりに足す @test(the_fake_host_follows_the_model)
    /// - 変える: self.outputs, self.rings
    fn sound(&mut self, sound: Sound) {
        match &sound {
            Sound::Open { stream, format } => {
                let bytes = format.rate.saturating_mul(u32::from(format.channels)).saturating_mul(u32::from(format.bits / 8)).saturating_mul(RING_SECONDS);
                let silence = if format.bits == 8 { 0x80 } else { 0 };
                self.rings.insert(*stream, Ring::new(host_len(bytes), silence));
            }
            Sound::Play { stream, bytes, .. } => {
                if let Some(ring) = self.rings.get_mut(stream) {
                    ring.push(bytes);
                }
            }
            Sound::Close { .. } => {}
        }
        self.outputs.push(Output::Sound(sound));
    }
}

impl Console for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 標準出力か標準エラー出力の終わりに足す @test(the_fake_host_follows_the_model)
    /// - 変える: self.err, self.out
    /// - 失敗: 何も変えない
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        match stream {
            Stream::Out => self.out.extend_from_slice(bytes),
            Stream::Err => self.err.extend_from_slice(bytes),
        }
        Ok(())
    }
}

impl FakeHost {
    /// 時刻 `at` に届く入力を足す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 時刻 `at` に届く入力を足す (同じ時刻なら足した順の後) @test(the_fake_host_follows_the_model)
    /// - 変える: self.inputs
    pub fn add_input(&mut self, at: Instant, event: InputEvent) {
        self.inputs.add(at, event);
    }

    /// まだ届けていない入力の数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: まだ届けていない入力の数 @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn pending_inputs(&self) -> usize {
        self.inputs.len()
    }
}

impl Input for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 拒む: 届く時刻が `now` までの入力が無ければ `None` @test(the_fake_host_follows_the_model)
    /// - 後: 最も早い (同じなら先に足した) 入力を外して返す @test(the_fake_host_follows_the_model)
    /// - 変える: self.inputs
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.inputs.take(now)
    }

    /// # 契約
    /// - 前: なし
    /// - 拒む: 届けていない入力が無ければ `None` @test(the_fake_host_follows_the_model)
    /// - 後: 最も早い入力の届く時刻 @test(the_fake_host_follows_the_model)
    /// - 変える: なし
    fn next_input(&mut self) -> Option<Instant> {
        self.inputs.next_due()
    }
}

impl Control for FakeHost {
    /// # 契約
    /// - 前: なし
    /// - 後: 前に返したどれとも違う実行の識別 @test(the_fake_host_follows_the_model)
    /// - 変える: self.runs
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    /// # 契約
    /// - 前: なし
    /// - 後: 実行を止める命令の数を指定し、その数まで実行していれば真 @test(the_fake_host_follows_the_model)
    /// - 変える: なし
    fn halted(&mut self) -> bool {
        self.behavior.halt_after.is_some_and(|after| self.ran >= after)
    }
}

impl SystemFonts for FakeHost {
    fn system_font_file(&mut self, name: &str) -> Option<Vec<u8>> {
        self.fonts.get(name).cloned()
    }
}
