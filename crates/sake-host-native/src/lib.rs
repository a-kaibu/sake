//! OS の機能を使うホスト: ディレクトリ一つを記憶域の根にし、実時間で待ち、標準出力へ書く。

// Flux の標準ライブラリの篩型 (TryFrom・Range・checked_add など)。全ての製品の crate が読む (読む crate と読まない
// crate が混じると、Option などの篩型の形が crate ごとに食い違い、Flux が内部の誤りで止まる)。
#[cfg(flux)]
extern crate flux_core;

use sake_num::Clamped;
use sake_ordered::BTreeMap;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::fs::{self, OpenOptions};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use kome::{Duration, Instant, InstanceId, IoId, IoOutcome};

use sake::host::{FileIdentity, fold_name, await_settled, Change, Clock, WallClock, Work, Console, Control, Create, Resume, Runs, FileToken, Finished, HostPath, Input, InputEvent, Listed, ListedKind, OpenHow, Opened, Ready, Relocate, Relocation, Screen, Frame, Border, Namespace, Transfers, StorageError, Stream, Written, Ticket, Transfer};
use sake::guest::len64;
use sake::host::virtual_time::VirtualTime;
use sake::text::Wtf8;

mod disk;
mod device;
mod errors;
mod sinks;
mod program;

use self::device::Device;
use self::errors::storage_error;
pub use self::program::ProgramFiles;
use self::program::storage_root;

/// OS の機能を使うホスト。
#[derive(Debug)]
pub struct NativeHost {
    root: PathBuf,
    time: Time,
    open: BTreeMap<FileToken, disk::Disk>,
    next_token: u64,
    finished: VecDeque<Finished>,
    runs: Runs,
    /// 入力の機器。
    device: Device,
    /// ゲストの標準出力の行き先。
    output: Stream,
    /// ゲストの標準出力をこのプロセスの出力へ書かずに渡す先 ([`NativeHost::with_output_to`])。
    sink: Option<Sink>,
}

/// 標準出力を受け取る先 (パイプでつないだ次の段)。
pub trait Receiver {
    /// `bytes` を全部受け取る。受け取る者がもう居なければ [`Written::Unread`]。
    fn receive(&mut self, bytes: &[u8]) -> Written;
}

/// [`NativeHost`] の持つ、標準出力を受け取る先。
#[derive(Clone)]
struct Sink(Rc<RefCell<dyn Receiver>>);

impl std::fmt::Debug for Sink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Sink")
    }
}

/// 時刻の源。
#[derive(Debug)]
enum Time {
    /// 実時間: `since` に時刻 `from` を指し、そこから実時間で進む。
    Real {
        since: std::time::Instant,
        from: Instant,
    },
    /// 仮想の時刻。同じファイルからは毎回同じ実行になる (継続ベンチ)。
    Virtual(VirtualTime),
}

/// 記憶域の名前 (WTF-8) の OS の名前。バイトの名前の OS (Unix) は WTF-8 のバイトそのまま、Windows は UTF-16 の
/// 単位の並び (対になっていないサロゲートも損なわない)。
///
/// # 契約
/// - 後: [`wtf8_name`] で同じ名前に戻る OS の名前 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(unix)]
fn os_name(name: &Wtf8) -> OsString {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::OsStr::from_bytes(name.as_bytes()).to_owned()
}

/// 記憶域の名前 (WTF-8) の OS の名前 (Windows は UTF-16 の単位の並び)。
///
/// # 契約
/// - 後: [`wtf8_name`] で同じ名前に戻る OS の名前 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(windows)]
fn os_name(name: &Wtf8) -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&name.to_units())
}

/// OS の名前の記憶域の名前 (WTF-8)。
///
/// # 契約
/// - 拒む: WTF-8 でないバイトの名前 (Unix) は `None`
/// - 後: [`os_name`] の逆 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(unix)]
fn wtf8_name(name: &std::ffi::OsStr) -> Option<Wtf8> {
    use std::os::unix::ffi::OsStrExt;
    Wtf8::from_bytes(name.as_bytes().to_vec())
}

/// OS の名前の記憶域の名前 (WTF-8)。Windows の名前はどの単位の並びも名前になる。
///
/// # 契約
/// - 拒む: なし (いつも `Some`)
/// - 後: [`os_name`] の逆 @test(lone_surrogate_names_survive_the_native_host)
#[cfg(windows)]
fn wtf8_name(name: &std::ffi::OsStr) -> Option<Wtf8> {
    use std::os::windows::ffi::OsStrExt;
    Some(Wtf8::from_units(&name.encode_wide().collect::<Vec<u16>>()))
}

/// ファイル `path` の番号と名前の数 (u32 を超える数は u32 の上限)。
#[cfg(unix)]
fn identity(path: &Path) -> io::Result<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(path)?;
    Ok(FileIdentity { node: metadata.ino(), links: u32::clamped(metadata.nlink()) })
}

/// ファイル `path` の番号と名前の数。
#[cfg(windows)]
fn identity(path: &Path) -> io::Result<FileIdentity> {
    let handle = winapi_util::Handle::from_path_any(path)?;
    let information = winapi_util::file::information(&handle)?;
    Ok(FileIdentity { node: information.file_index(), links: u32::clamped(information.number_of_links()) })
}

/// 開いたファイル `file` を指す名前の数。
#[cfg(unix)]
fn links_of(file: &fs::File) -> io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink())
}

/// 開いたファイル `file` を指す名前の数。
#[cfg(windows)]
fn links_of(file: &fs::File) -> io::Result<u64> {
    Ok(winapi_util::file::information(file)?.number_of_links())
}

/// `dir` の中で、大文字と小文字の違いを除いて `name` に一致する名前を探す。
fn find(dir: &Path, name: &Wtf8) -> Result<Option<PathBuf>, StorageError> {
    let exact = dir.join(os_name(name));
    if exact.symlink_metadata().is_ok() {
        return Ok(Some(exact));
    }
    let entries = fs::read_dir(dir).map_err(|error| storage_error(&error))?;
    let wanted = fold_name(name);
    for entry in entries {
        let entry = entry.map_err(|error| storage_error(&error))?;
        if wtf8_name(&entry.file_name()).is_some_and(|found| fold_name(&found) == wanted) {
            return Ok(Some(entry.path()));
        }
    }
    Ok(None)
}

impl NativeHost {
    /// 今の時刻。
    ///
    /// # 契約
    /// - 後: 実時間なら作ってからの実時間 (u64 のナノ秒の上限で止まる)、仮想なら仮想の時刻 @test(the_virtual_clock_moves_only_with_steps_and_sleeps)
    fn elapsed(&self) -> Instant {
        match self.time {
            Time::Real { since, from } => Instant::from_nanos(from.nanos().saturating_add(u64::clamped(since.elapsed().as_nanos()))),
            Time::Virtual(time) => time.now(),
        }
    }

    /// `root` を記憶域の根にするホスト。
    ///
    /// # 契約
    /// - 後: `root` (空の道筋は現在のディレクトリ `.`。`Path::parent` は名前だけの実行ファイルに空の道筋を返し、空の道筋のディレクトリは読めない) を記憶域の根にし、開いたファイルも終端も無く、時刻の起点を今にしたホスト @test(each_open_gets_its_own_token_and_each_run_its_own_identity) @test(an_empty_root_is_the_current_directory)
    #[must_use]
    pub fn new(root: PathBuf) -> NativeHost {
        NativeHost {
            root: storage_root(root),
            time: Time::Real { since: std::time::Instant::now(), from: Instant::ZERO },
            open: BTreeMap::new(),
            next_token: 1,
            finished: VecDeque::new(),
            runs: Runs::default(),
            device: Device::Absent,
            output: Stream::Out,
            sink: None,
        }
    }

    /// ゲストの標準出力を、このプロセスの標準エラーへ書く (標準出力を別のことに使うコマンドのため)。
    ///
    /// # 契約
    /// - 後: ゲストの標準出力を標準エラーへ書くホスト @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
    #[must_use]
    pub const fn with_output_on_stderr(mut self) -> NativeHost {
        self.output = Stream::Err;
        self
    }

    /// ゲストの標準出力を `receiver` へ渡す (パイプでつないだ次の段へ)。標準エラーはこのプロセスのもののまま。
    ///
    /// # 契約
    /// - 後: 標準出力への書き込みは `receiver` が受け取るホスト @test(a_receiver_takes_the_standard_output)
    #[must_use]
    pub fn with_output_to(mut self, receiver: Rc<RefCell<dyn Receiver>>) -> NativeHost {
        self.sink = Some(Sink(receiver));
        self
    }

    /// 時計を仮想の時刻にする: 時刻 0 から始まり、した仕事と眠りでだけ進む ([`VirtualTime`])。
    /// 入力が無ければ同じファイルから毎回同じ実行になる。
    ///
    /// # 契約
    /// - 後: 時刻を仮想の 0 にしたホスト @test(the_virtual_clock_moves_only_with_steps_and_sleeps)
    /// - 変える: なし
    #[must_use]
    pub const fn with_virtual_clock(mut self) -> NativeHost {
        self.time = Time::Virtual(VirtualTime::ZERO);
        self
    }

    /// 道筋を在る所までたどり、残りの名前をつなぐ。
    ///
    /// # 契約
    /// - 拒む: 名前の無い道筋は `IsDirectory`、途中にファイルがあれば `PathNotFound`、読めなければその失敗
    /// - 後: 在る所まで大文字と小文字を区別せずにたどった道筋に、無い名前をつないだものと、無かった名前の数 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 名前の数は道筋の長さまで (数えるだけ)
    fn walk(&self, path: &HostPath) -> Result<(PathBuf, usize), StorageError> {
        let count = path.parts().len();
        if count == 0 {
            return Err(StorageError::IsDirectory);
        }
        let mut dir = self.root.clone();
        for (at, part) in path.parts().iter().enumerate() {
            if at > 0 && !dir.is_dir() {
                return Err(StorageError::PathNotFound);
            }
            let Some(found) = find(&dir, part)? else {
                let missing = path.parts().get(at..).unwrap_or_default();
                dir.extend(missing.iter().map(os_name));
                return Ok((dir, missing.len()));
            };
            dir = found;
        }
        Ok((dir, 0))
    }

    /// 二つの名前を扱う操作の片方の道筋。道筋が根なら `AccessDenied`。
    fn named(&self, path: &HostPath) -> Result<(PathBuf, bool), StorageError> {
        match self.resolve(path) {
            Err(StorageError::IsDirectory) => Err(StorageError::AccessDenied),
            other => other,
        }
    }

    /// 二つの名前を扱う操作の、在るはずの元の場所。無ければ `NotFound`。
    fn present(&self, path: &HostPath) -> Result<PathBuf, StorageError> {
        match self.named(path)? {
            (source, true) => Ok(source),
            (_, false) => Err(StorageError::NotFound),
        }
    }

    /// 道筋をたどる。最後の名前が無ければ、置かれるはずの場所と `false` を返す。
    fn resolve(&self, path: &HostPath) -> Result<(PathBuf, bool), StorageError> {
        let (target, missing) = self.walk(path)?;
        if missing > 1 { Err(StorageError::PathNotFound) } else { Ok((target, missing == 0)) }
    }

    /// 読み出しなら位置から最大の長さまで読んだ内容とその長さ、書き込みなら位置へ全て書いた長さ、長さを変える要求なら長さを変えて 0。
    #[flux_rs::spec(fn(&mut Self, &Transfer) -> io::Result<(u64, Vec<u8>)>)]
    fn transfer(&mut self, transfer: &Transfer) -> io::Result<(u64, Vec<u8>)> {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        match transfer {
            Transfer::Read { file, offset, len } => {
                let data = self.open.get_mut(file).ok_or_else(missing)?.read(*offset, *len)?;
                Ok((len64(data.len()), data))
            }
            Transfer::Write { file, offset, data } => {
                self.open.get_mut(file).ok_or_else(missing)?.write(*offset, data.bytes())?;
                Ok((len64(data.bytes().len()), Vec::new()))
            }
            Transfer::Resize { file, len } => {
                self.open.get_mut(file).ok_or_else(missing)?.resize(*len)?;
                Ok((0, Vec::new()))
            }
        }
    }
}

impl Namespace for NativeHost {
    /// # 契約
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
        let linked = links_of(&file).map_err(|error| storage_error(&error))? > 1;
        let token = FileToken(self.next_token);
        self.next_token = self.next_token.saturating_add(1);
        self.open.insert(token, disk::Disk::new(file));
        Ok(Opened { file: token, existed, len, linked })
    }

    /// # 契約
    /// - 拒む: 道筋をたどれなければその失敗。作るものが既にあれば `AlreadyExists`、消すものが無ければ `NotFound`、ファイルを消す先がディレクトリなら `IsDirectory`、ディレクトリを消す先がファイルなら `NotDirectory`、空でないディレクトリは `NotEmpty`、ホストの失敗はその失敗 @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 後: ディレクトリを (`CreateTree` なら上の無いディレクトリごと) 作るか、ファイルか空のディレクトリを消した @test(directory_changes_agree_between_the_native_and_fake_hosts)
    /// - 変える: 外のファイル
    /// - 失敗: 変えうる 外のファイル — 失敗は OS の一度の操作 (create_dir・create_dir_all・remove_file・remove_dir) が返すもので、その操作の後に sake の失敗の経路は無い。OS の操作が失敗したときに何を残すかは OS の約束に依る @test(directory_changes_agree_between_the_native_and_fake_hosts)
    fn change(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError> {
        let found = if change == Change::CreateTree { self.walk(path).map(|(target, missing)| (target, missing == 0)) } else { self.resolve(path) };
        let (target, existed) = match found {
            Err(StorageError::IsDirectory) => return Err(StorageError::AccessDenied),
            other => other?,
        };
        let result = match (change, existed) {
            (Change::CreateDirectory | Change::CreateTree, true) => return Err(StorageError::AlreadyExists),
            (Change::RemoveDirectory | Change::RemoveFile, false) => return Err(StorageError::NotFound),
            (Change::CreateDirectory, false) => fs::create_dir(&target),
            (Change::CreateTree, false) => fs::create_dir_all(&target),
            (Change::RemoveFile, true) if target.is_dir() => return Err(StorageError::IsDirectory),
            (Change::RemoveFile, true) => fs::remove_file(&target),
            (Change::RemoveDirectory, true) if !target.is_dir() => return Err(StorageError::NotDirectory),
            (Change::RemoveDirectory, true) => fs::remove_dir(&target),
        };
        result.map_err(|error| storage_error(&error))
    }

    /// # 契約
    /// - 拒む: [`Namespace::relocate`] の順と失敗。ホストの失敗はその失敗 @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 後: 移すなら OS の名前の付け替え (同じ道筋なら最後の名前の綴りを `to` のものに、在るファイルを置き換えるなら置き換えて)、写すなら OS の写し (在る先は同じファイルのまま中身を置き換える)。`to` のファイルの長さ (ディレクトリは 0) を返す @test(relocations_agree_between_the_native_and_fake_hosts)
    /// - 変える: 外のファイル
    /// - 失敗: 変えうる 外のファイル — 失敗は OS の一度の操作 (rename・copy) か、その後の長さの読み出しが返すもの @test(relocations_agree_between_the_native_and_fake_hosts)
    ///
    /// 篩型で絞らない: 長さはどの値でも (記憶域の答えを返すだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, Relocation) -> Result<u64, StorageError>)]
    fn relocate(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError> {
        if from.parts().is_empty() || to.parts().is_empty() {
            return Err(StorageError::AccessDenied);
        }
        let source = self.present(from)?;
        let directory = source.is_dir();
        if directory && how.how != Relocate::Move {
            return Err(StorageError::IsDirectory);
        }
        let (target, exists) = self.named(to)?;
        let length = |path: &std::path::Path| -> Result<u64, StorageError> {
            let metadata = fs::metadata(path).map_err(|error| storage_error(&error))?;
            Ok(if metadata.is_dir() { 0 } else { metadata.len() })
        };
        let (folded_from, folded_to) = (from.folded(), to.folded());
        if folded_from == folded_to {
            return match how.how {
                Relocate::Move => {
                    let respelled = match (source.parent(), to.parts().last()) {
                        (Some(dir), Some(last)) => dir.join(os_name(last)),
                        (None, _) | (_, None) => source.clone(),
                    };
                    fs::rename(&source, &respelled).map_err(|error| storage_error(&error))?;
                    length(&respelled)
                }
                Relocate::Copy | Relocate::Reserve if how.replace => length(&source),
                Relocate::Copy | Relocate::Reserve => Err(StorageError::AlreadyExists),
            };
        }
        // 同じ中身の違う名前 (ハードリンク): 移すと元の名前だけが消え、写すのは同じ名前へ写すのと同じ (guest/hardlink.golden)。
        // OS の rename は何もせず、copy は中身を切り詰めるので、ここで扱う。
        if exists && !directory && !target.is_dir() {
            let node = |path: &std::path::Path| identity(path).map(|found| found.node).map_err(|error| storage_error(&error));
            if node(&source)? == node(&target)? {
                return match how.how {
                    Relocate::Move => {
                        fs::remove_file(&source).map_err(|error| storage_error(&error))?;
                        length(&target)
                    }
                    Relocate::Copy | Relocate::Reserve if how.replace => length(&source),
                    Relocate::Copy | Relocate::Reserve => Err(StorageError::AlreadyExists),
                };
            }
        }
        if directory && folded_to.parts().starts_with(folded_from.parts()) {
            return Err(StorageError::AccessDenied);
        }
        if exists && target.is_dir() {
            return Err(if how.replace || how.how != Relocate::Move { StorageError::IsDirectory } else { StorageError::AlreadyExists });
        }
        if exists && !how.replace {
            return Err(StorageError::AlreadyExists);
        }
        match how.how {
            Relocate::Move => {
                // ディレクトリでファイルを置き換える (Windows の MoveFileExA の REPLACE_EXISTING、guest/movecopy.golden の
                // ex.dir_onto_file_replace)。OS の rename はディレクトリでファイルを置き換えないので、先に消す。
                if directory && exists {
                    fs::remove_file(&target).map_err(|error| storage_error(&error))?;
                }
                fs::rename(&source, &target).map_err(|error| storage_error(&error))?;
            }
            Relocate::Copy => {
                fs::copy(&source, &target).map_err(|error| storage_error(&error))?;
            }
            Relocate::Reserve => {
                let len = length(&source)?;
                // 在る写し先は同じファイルのまま (開いている識別を保つ) 長さだけを作り直す。
                let file = fs::File::create(&target).map_err(|error| storage_error(&error))?;
                file.set_len(len).map_err(|error| storage_error(&error))?;
            }
        }
        length(&target)
    }

    /// # 契約
    /// - 拒む: [`Namespace::link`] の順と失敗。ホストの失敗はその失敗 @test(links_agree_between_the_native_and_fake_hosts)
    /// - 後: OS のハードリンクを足す @test(links_agree_between_the_native_and_fake_hosts)
    /// - 変える: 外のファイル
    /// - 失敗: 変えうる 外のファイル — 失敗は OS の一度の操作 (hard_link) が返すもの @test(links_agree_between_the_native_and_fake_hosts)
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError> {
        if existing.parts().is_empty() || name.parts().is_empty() {
            return Err(StorageError::AccessDenied);
        }
        let source = self.present(existing)?;
        if source.is_dir() {
            return Err(StorageError::IsDirectory);
        }
        let (target, exists) = self.named(name)?;
        if exists {
            return Err(StorageError::AlreadyExists);
        }
        fs::hard_link(&source, &target).map_err(|error| storage_error(&error))
    }

    /// # 契約
    /// - 拒む: 道筋をたどれなければその失敗、最後の名前が無ければ `NotFound` @test(links_agree_between_the_native_and_fake_hosts)
    /// - 後: ファイルは OS の番号と名前の数、ディレクトリは `None` @test(links_agree_between_the_native_and_fake_hosts)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn identify(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError> {
        if path.parts().is_empty() {
            return Ok(None);
        }
        let (target, found) = self.resolve(path)?;
        if !found {
            return Err(StorageError::NotFound);
        }
        if target.is_dir() {
            return Ok(None);
        }
        identity(&target).map(Some).map_err(|error| storage_error(&error))
    }

    /// # 契約
    /// - 拒む: 道筋をたどれなければその失敗 (最後の名前が無ければ `NotFound`)、ファイルなら `NotDirectory`、WTF-8 でない名前と読めなければ `Failed` かその失敗
    /// - 後: ディレクトリの中の各々の名前と種類 (ファイルは長さも)、名前の順 @test(listings_agree_between_the_native_and_fake_hosts)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    fn list(&mut self, path: &HostPath) -> Result<Vec<Listed>, StorageError> {
        let dir = if path.parts().is_empty() {
            self.root.clone()
        } else {
            match self.resolve(path)? {
                (_, false) => return Err(StorageError::NotFound),
                (dir, true) if !dir.is_dir() => return Err(StorageError::NotDirectory),
                (dir, true) => dir,
            }
        };
        let mut listed = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|error| storage_error(&error))? {
            let entry = entry.map_err(|error| storage_error(&error))?;
            let name = wtf8_name(&entry.file_name()).ok_or(StorageError::Failed)?;
            let metadata = entry.metadata().map_err(|error| storage_error(&error))?;
            let kind = if metadata.is_dir() { ListedKind::Directory } else { ListedKind::File { len: metadata.len() } };
            listed.push(Listed { name, kind });
        }
        listed.sort();
        Ok(listed)
    }

    /// # 契約
    /// - 後: 開いたファイルを閉じる。無い識別なら何もしない @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.open
    fn close(&mut self, file: FileToken) {
        self.open.remove(&file);
    }
}

impl Transfers for NativeHost {
    /// # 契約
    /// - 後: 受けた時点で転送し、その終端 (失敗なら運んだ量 0 と失敗の番号) を取り出す列の終わりへ足す @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.finished, self.open
    fn submit(&mut self, ticket: Ticket, transfer: Transfer, _now: Instant) {
        let (outcome, data) = match self.transfer(&transfer) {
            Ok((transferred, data)) => (IoOutcome::Done { transferred }, data),
            Err(error) => (IoOutcome::Failed { error: storage_error(&error).code(), transferred: 0 }, Vec::new()),
        };
        self.finished.push_back(Finished { ticket, outcome, data });
    }

    /// # 契約
    /// - 後: 何もしない (要求は受けた時点で終端していて、取消より完了が先に決まっている) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn cancel(&mut self, _io: IoId, _now: Instant) {
        // 要求は受けた時点で終端している。取消より完了が先に決まっている。
    }

    /// # 契約
    /// - 拒む: 終端が無ければ `None` @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 後: 受けた順の最初の終端を取り出す @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.finished
    /// - 失敗: 何も変えない @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    fn poll(&mut self, _now: Instant) -> Option<Finished> {
        self.finished.pop_front()
    }

    /// # 契約
    /// - 後: 終端が無ければ `Idle` @test(each_open_gets_its_own_token_and_each_run_its_own_identity)、あれば時刻 0 の `At` (要求は受けた時点で終端していて、時刻の分からない要求は無い) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn next_ready(&mut self) -> Ready {
        if self.finished.is_empty() { Ready::Idle } else { Ready::At(Instant::ZERO) }
    }

    /// # 契約
    /// - 前: 待っている要求があるか、`until` がある
    /// - 後: 終端があればすぐ戻る。無ければ `until` まで眠る (要求は受けた時点で終端するので、他に待つ要求は無い) @test(a_native_wait_without_requests_sleeps_until_the_limit)
    /// - 変える: self
    fn await_ready(&mut self, until: Option<Instant>) {
        let ready = self.next_ready();
        await_settled(self, ready, until);
    }
}

impl Clock for NativeHost {
    /// # 契約
    /// - 後: 実時間なら作ってからの実時間 (u64 のナノ秒の上限で止まる)、仮想なら仮想の時刻 @test(each_open_gets_its_own_token_and_each_run_its_own_identity) @test(the_virtual_clock_moves_only_with_steps_and_sleeps)
    /// - 変える: なし
    fn now(&mut self) -> Instant {
        self.elapsed()
    }

    /// # 契約
    /// - 後: 仮想の時刻なら [`WallClock::FIXED`] に仮想の時刻を 100 ナノ秒の単位で足した壁時計。実時間なら今の UTC の FILETIME (1970 年より前と表せないほど先は端に寄せる) と、ホストの時間帯の Bias (UTC - 地方時の分) @test(the_virtual_clock_moves_only_with_steps_and_sleeps) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: なし
    fn wall(&mut self) -> WallClock {
        if let Time::Virtual(time) = self.time {
            return time.wall();
        }
        // 1970 年より前の時計と、2^64 * 100 ナノ秒を超える時計は、表せる端に寄せる。
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos() / 100);
        let utc = u64::clamped(since).saturating_add(WallClock::EPOCH_1970);
        // jiff の秒のずれは地方時 - UTC。Bias は UTC - 地方時の分。
        let offset = jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::now()).seconds();
        WallClock { utc, bias: offset.saturating_neg() / 60 }
    }

    /// # 契約
    /// - 後: 仮想の時刻なら、時刻を `at` と今の遅くない方にする (待たない)。実時間なら、`at` が今より先ならその時刻まで実時間で眠る @test(the_virtual_clock_moves_only_with_steps_and_sleeps) @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 変える: self.time
    fn sleep_until(&mut self, at: Instant) {
        if let Time::Virtual(time) = self.time {
            self.time = Time::Virtual(time.slept(at));
            return;
        }
        let now = self.elapsed();
        if at > now {
            std::thread::sleep(std::time::Duration::from_nanos(at.nanos().saturating_sub(now.nanos())));
        }
    }

    /// # 契約
    /// - 後: 仮想の時刻なら [`VirtualTime::worked`] だけ進める。実時間なら何もしない (実ホストは命令の数で止めない) @test(the_virtual_clock_moves_only_with_steps_and_sleeps) @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.time
    fn ran(&mut self, work: Work) {
        if let Time::Virtual(time) = self.time {
            self.time = Time::Virtual(time.worked(work));
        }
    }
}

impl Screen for NativeHost {
    // コマンドの実ホストは画面を持たない。画面はゲストへ何も返さないので、捨ててもゲストの
    // 振る舞いは変わらない (画面を受け取るのは公開の接続 sake::session::Session の出力)。
    /// # 契約
    /// - 後: ベンチの駆動があればクライアントの左上を、場面の台本の駆動があれば画面を伝え、他は捨てる (端末の実ホストには画面が無い) @test(the_command_records_replays_and_minimizes_a_native_run) @test(the_native_host_plays_a_program_until_it_ends)
    /// - 変える: self.device
    fn frame(&mut self, frame: Frame) {
        match &mut self.device {
            Device::Bench(driver) => driver.frame(&frame),
            Device::Scenes(scenes) => scenes.frame(frame),
            Device::Absent | Device::Script(_) => {}
        }
    }

    // ベンチの駆動はクライアントの左上だけを要るので、枠を伝えるのは場面の台本の駆動だけ。
    /// # 契約
    /// - 後: 場面の台本の駆動があれば枠を伝え、他は捨てる @test(the_native_host_plays_a_program_until_it_ends)
    /// - 変える: self.device
    fn border(&mut self, border: Border) {
        match &mut self.device {
            Device::Scenes(scenes) => scenes.border(border),
            Device::Bench(_) | Device::Absent | Device::Script(_) => {}
        }
    }
}

impl Input for NativeHost {
    // コマンドの実ホストの入力の機器はベンチの駆動と時刻を決めた台本と場面の台本だけ (他の入力は公開の接続 sake::session::Session::input で渡す)。
    /// # 契約
    /// - 拒む: 入力の機器が無いか、時刻 `now` までに届く入力が無ければ `None` @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: 入力の機器の、時刻 `now` までに届く一番早い出来事 @test(the_bench_driver_clicks_through_a_wait_on_the_native_host) @test(a_script_delivers_its_inputs_at_their_times)
    /// - 変える: self.device
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        match &mut self.device {
            Device::Absent => None,
            Device::Bench(driver) => driver.input(now),
            Device::Script(script) => script.take(now),
            Device::Scenes(scenes) => scenes.input(now),
        }
    }

    /// # 契約
    /// - 拒む: 入力の機器が無いか、これから届く入力が無ければ `None` @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: 入力の機器の次の出来事の時刻 @test(the_bench_driver_clicks_through_a_wait_on_the_native_host) @test(a_script_delivers_its_inputs_at_their_times)
    /// - 変える: なし
    fn next_input(&mut self) -> Option<Instant> {
        match &self.device {
            Device::Absent => None,
            Device::Bench(driver) => driver.next_input(),
            Device::Script(script) => script.next_due(),
            Device::Scenes(scenes) => scenes.next_input(),
        }
    }
}

impl Console for NativeHost {
    /// # 契約
    /// - 拒む: 標準出力か標準エラーへ書けなければその失敗 @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 後: 全て書いて流し出し、ベンチの駆動があれば標準出力の文字を読ませた @test(the_command_records_replays_and_minimizes_a_native_run)
    /// - 変える: self.device
    /// - 失敗: 変えうる self.device — ベンチの駆動に標準出力の文字を読ませた後で書き込みが失敗しうる。標準出力か標準エラーには一部が出ていることがある @test(the_command_records_replays_and_minimizes_a_native_run)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま返すだけ)
    #[flux_rs::spec(fn(&mut Self, Stream, &[u8]) -> Result<Written, StorageError>)]
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        let now = self.elapsed();
        if matches!(stream, Stream::Out)
            && let Some(bench) = self.device.bench()
        {
            bench.write(now, bytes);
        }
        if matches!(stream, Stream::Out)
            && let Some(Sink(receiver)) = &self.sink
        {
            return Ok(receiver.borrow_mut().receive(bytes));
        }
        let to = match stream {
            Stream::Out => self.output,
            Stream::Err => Stream::Err,
        };
        let result = match to {
            Stream::Out => {
                let mut out = io::stdout().lock();
                out.write_all(bytes).and_then(|()| out.flush())
            }
            Stream::Err => {
                let mut err = io::stderr().lock();
                err.write_all(bytes).and_then(|()| err.flush())
            }
        };
        written(result)
    }
}

/// 標準出力か標準エラーへ書いた結果。読み手の閉じたパイプは失敗ではない。
///
/// # 契約
/// - 後: 書けたら [`Written::All`]、パイプが閉じていれば [`Written::Unread`]、他の失敗はその失敗 @test(a_closed_pipe_is_not_a_failure)
fn written(result: io::Result<()>) -> Result<Written, StorageError> {
    match result {
        Ok(()) => Ok(Written::All),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(Written::Unread),
        Err(error) => Err(storage_error(&error)),
    }
}

impl Resume for NativeHost {
    /// # 契約
    /// - 後: 時計は `at` から進み (仮想なら `at` を指し)、識別は `after` より大きい @test(a_resumed_clock_goes_on_from_the_saved_time)
    /// - 変える: self
    fn resume(&mut self, after: InstanceId, at: Instant) -> InstanceId {
        self.time = match self.time {
            Time::Real { .. } => Time::Real { since: std::time::Instant::now(), from: at },
            Time::Virtual(_) => Time::Virtual(VirtualTime::ZERO.slept(at)),
        };
        self.runs.after(after)
    }
}

impl Control for NativeHost {
    /// # 契約
    /// - 後: 前に返したものと違う、1 から順の実行の識別 @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
    /// - 変える: self.runs
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    /// # 契約
    /// - 後: ベンチの駆動が台本の終わり (`BENCH-END`) を読んだか、場面の台本が終わったら止める。他は止めない @test(each_open_gets_its_own_token_and_each_run_its_own_identity) @test(the_command_ends_a_bench_run_at_its_end_line)
    /// - 変える: なし
    fn halted(&mut self) -> bool {
        match &self.device {
            Device::Bench(driver) => driver.ended(),
            Device::Scenes(scenes) => scenes.ended(),
            Device::Absent | Device::Script(_) => false,
        }
    }
}

/// 実時間の長さを kome の長さへ直す (試験と CLI の指定に使う)。
///
/// # 契約
/// - 後: `count` ミリ秒の長さ (u64 のナノ秒の上限で止まる) @test(each_open_gets_its_own_token_and_each_run_its_own_identity)
#[must_use]
///
/// 篩型で絞らない: ミリ秒はどの値でも (Duration へ写すだけ)
pub const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}

/// プロファイラー ([`sake_meter::recorder::Recorder`]) の時計: 作った時からの実時間 (ナノ秒)。
#[derive(Debug)]
pub struct MeterClock(std::time::Instant);

impl MeterClock {
    /// 今を起点にした時計。
    ///
    /// # 契約
    /// - 後: 今を起点にした時計 @test(the_meter_clock_moves_forward)
    #[must_use]
    pub fn new() -> MeterClock {
        MeterClock(std::time::Instant::now())
    }
}

impl Default for MeterClock {
    fn default() -> MeterClock {
        MeterClock::new()
    }
}

impl sake_meter::recorder::Clock for MeterClock {
    ///
    /// 篩型で絞らない: 時刻はどの値でも (ホストの時計を写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    fn now_ns(&mut self) -> u64 {
        u64::clamped(self.0.elapsed().as_nanos())
    }
}

/// 実行ファイル `exe` と、同じディレクトリの DLL を読む。
///
/// # Errors
///
/// 実行ファイル、ディレクトリ、DLL のどれかを読めなければ、そのパスと理由。
///
/// # 契約
/// - 拒む: 実行ファイル、ディレクトリ、DLL のどれかを読めなければ、そのパスと理由の文 @test(a_program_is_read_with_the_dlls_beside_it)
/// - 後: 実行ファイルの中身とファイルの名前、同じディレクトリの拡張子が .dll (大文字小文字を区別しない) のファイルの名前と中身を名前の順に @test(a_program_is_read_with_the_dlls_beside_it)
/// - 失敗: 何も変えない @test(a_program_is_read_with_the_dlls_beside_it)
pub fn read_program(exe: &Path) -> Result<ProgramFiles, String> {
    let image = fs::read(exe).map_err(|error| format!("{}: {error}", exe.display()))?;
    let dir = exe.parent().map_or_default(PathBuf::from);
    let dir = if dir.as_os_str().is_empty() { PathBuf::from(".") } else { dir };
    let entries = fs::read_dir(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut libraries = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_ascii_lowercase().ends_with(".dll") && entry.path().is_file() {
            let bytes = fs::read(entry.path()).map_err(|error| format!("{}: {error}", entry.path().display()))?;
            libraries.push((name, std::rc::Rc::from(bytes)));
        }
    }
    libraries.sort();
    let file = exe.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
    Ok(ProgramFiles { image, libraries, file, fonts: Vec::new() })
}

/// ディレクトリ `dir` の機械のフォントのファイル (拡張子 .ttc・.ttf・.fon、大文字と小文字は区別しない) を読む。
///
/// # Errors
///
/// ディレクトリかファイルを読めないか、フォントのファイルが一つも無ければ、そのパスと理由。
///
/// # 契約
/// - 拒む: ディレクトリかフォントのファイルを読めないか、フォントのファイルが一つも無ければ、そのパスと理由の文 @test(machine_fonts_are_read_from_their_directory)
/// - 後: 拡張子が .ttc か .ttf か .fon (大文字小文字を区別しない) のファイルの名前と中身を名前の順に @test(machine_fonts_are_read_from_their_directory)
/// - 失敗: 何も変えない @test(machine_fonts_are_read_from_their_directory)
///
/// 篩型で絞らない: ファイルの中身はどの長さでも (読むだけ)
pub fn read_fonts(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut fonts = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let font = entry.path().extension().is_some_and(|extension| ["ttc", "ttf", "fon"].iter().any(|known| extension.eq_ignore_ascii_case(known)));
        if font && entry.path().is_file() {
            let bytes = fs::read(entry.path()).map_err(|error| format!("{}: {error}", entry.path().display()))?;
            fonts.push((name, bytes));
        }
    }
    if fonts.is_empty() {
        return Err(format!("{}: フォントのファイル (.ttc・.ttf・.fon) が無い", dir.display()));
    }
    fonts.sort();
    Ok(fonts)
}

#[cfg(test)]
mod tests {
    use sake_harness::Scratch;
    use sake_meter::recorder::Clock as _;

    use super::{MeterClock, read_fonts, read_program};

    #[test]
    fn a_receiver_takes_the_standard_output() {
        struct Kept(Vec<u8>);
        impl super::Receiver for Kept {
            fn receive(&mut self, bytes: &[u8]) -> sake::host::Written {
                self.0.extend_from_slice(bytes);
                sake::host::Written::All
            }
        }
        let kept = std::rc::Rc::new(std::cell::RefCell::new(Kept(Vec::new())));
        let mut host = super::NativeHost::new(std::path::PathBuf::new()).with_output_to(kept.clone());
        assert_eq!(sake::host::Console::write(&mut host, sake::host::Stream::Out, b"abc"), Ok(sake::host::Written::All));
        assert_eq!(kept.borrow().0, b"abc");
    }

    #[test]
    fn a_closed_pipe_is_not_a_failure() {
        assert_eq!(super::written(Ok(())), Ok(sake::host::Written::All));
        assert_eq!(super::written(Err(std::io::ErrorKind::BrokenPipe.into())), Ok(sake::host::Written::Unread));
        assert_eq!(super::written(Err(std::io::ErrorKind::Other.into())), Err(sake::host::StorageError::Failed));
    }

    #[test]
    fn the_meter_clock_moves_forward() {
        let mut clock = MeterClock::new();
        let first = clock.now_ns();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = clock.now_ns();
        assert!(second >= first.saturating_add(1_000_000), "{first} {second}");
    }

    #[test]
    fn a_program_is_read_with_the_dlls_beside_it() {
        let dir = Scratch::new("program").unwrap();
        dir.write(&[("game.com", b"MZexe".as_slice()), ("b.DLL", b"MZb".as_slice()), ("a.dll", b"MZa".as_slice()), ("readme.txt", b"text".as_slice())]).unwrap();
        std::fs::create_dir_all(dir.join("c.dll")).unwrap();
        let files = read_program(&dir.join("game.com")).unwrap();
        assert_eq!(files.image, b"MZexe");
        assert_eq!(files.file, "game.com");
        assert_eq!(files.libraries, vec![("a.dll".to_owned(), std::rc::Rc::from(&b"MZa"[..])), ("b.DLL".to_owned(), std::rc::Rc::from(&b"MZb"[..]))]);
        // 渡した実行するものは、その名前と DLL を持つ。DLL の中身は写さずに分け持つ。
        let seen = files.with(|program| (program.libraries.len(), program.exe.len(), program.libraries.iter().zip(&files.libraries).all(|(lent, (_, read))| std::rc::Rc::ptr_eq(&lent.bytes, read)))).unwrap();
        assert_eq!(seen, (2, 5, true));
        // 読めない実行ファイルはパスを書いて拒む。何も書き換えない。
        let missing = read_program(&dir.join("none.com")).unwrap_err();
        assert!(missing.contains("none.com"), "{missing}");
        assert!(dir.join("a.dll").exists());
        // 使えない名前は拒む。
        let mut odd = files.clone();
        odd.file = "ゲーム?.com".to_owned();
        assert!(odd.with(|_| ()).unwrap_err().contains("制御文字"));
        // ASCII でない名前は受ける。
        let mut japanese = files;
        japanese.file = "ゲーム.com".to_owned();
        assert_eq!(japanese.with(|program| program.exe.len()).unwrap(), 5);
    }

    #[test]
    fn machine_fonts_are_read_from_their_directory() {
        let dir = Scratch::new("fonts").unwrap();
        // フォントのファイルが無いディレクトリは拒む。
        std::fs::write(dir.join("readme.txt"), b"text").unwrap();
        assert!(read_fonts(&dir.join(".")).unwrap_err().contains("フォントのファイル"));
        assert!(read_fonts(&dir.join("none")).unwrap_err().contains("none"));
        dir.write(&[("b.TTF", b"ttf".as_slice()), ("a.ttc", b"ttc".as_slice()), ("d.FON", b"fon".as_slice())]).unwrap();
        std::fs::create_dir_all(dir.join("c.ttc")).unwrap();
        let fonts = read_fonts(&dir.join(".")).unwrap();
        assert_eq!(fonts, vec![("a.ttc".to_owned(), b"ttc".to_vec()), ("b.TTF".to_owned(), b"ttf".to_vec()), ("d.FON".to_owned(), b"fon".to_vec())]);
        assert!(dir.join("readme.txt").exists());
        // 実行するものはフォントを持つ。
        std::fs::write(dir.join("game.com"), b"MZexe").unwrap();
        let mut files = read_program(&dir.join("game.com")).unwrap();
        assert_eq!(files.with(|program| program.fonts.len()).unwrap(), 0);
        files.fonts = fonts;
        let seen = files.with(|program| program.fonts.iter().map(|font| (font.name.to_owned(), font.bytes.len())).collect::<Vec<_>>()).unwrap();
        assert_eq!(seen, vec![("a.ttc".to_owned(), 3), ("b.TTF".to_owned(), 3), ("d.FON".to_owned(), 3)]);
    }
}
