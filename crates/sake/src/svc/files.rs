//! ファイルのサービス: 開いているファイル、読み書きの位置、共有の条件、未完了の要求との寿命。
//!
//! 名前の解釈 (パスの書式、大文字と小文字) は Personality と記憶域が行う。ここは、解釈の済んだ
//! 道筋 ([`FoldedPath`]) で同じファイルを見分ける。

use sake_advapi32_core::inherit::{Node, Record};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

use crate::host::{Change, FileToken, FoldedPath, HostPath, Namespace};
use crate::svc::attributes::Marks;
use crate::svc::stamps::{Entry, Pinned, Stamp, Stamps, Wishes};

pub mod directory;
pub mod hold;
mod linked;
mod security;
pub mod span;
use self::linked::{Left, Linked, Subject};
use self::security::Securities;
pub use self::directory::OpenDirectory;
pub use self::hold::{Hold, Usage};
pub use sake_kernel32_core::files::opening::{Access, Obstacle, Opening, SecurityRights, Share};
pub use self::span::Span;

/// 掛かっている錠。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Lock {
    /// 掛けたハンドル。
    #[save(1)]
    owner: FileKey,
    /// 掛けた範囲。
    #[save(2)]
    span: Span,
    /// 掛け方。
    #[save(3)]
    hold: Hold,
}

/// 開いているファイルの識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct FileKey(u32);

#[cfg(kani)]
impl FileKey {
    /// 証明で使う番号 `number` のファイルの識別。
    pub(crate) const fn proof(number: u32) -> FileKey {
        FileKey(number)
    }
}

/// 書いたか長さを変えたファイルの、閉じたときか長さを変えたときに見える変化。
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct Written {
    /// 変わったファイル。
    pub path: FoldedPath,
    /// 大きさが変わったか。
    pub sized: bool,
    /// ARCHIVE が新しく付いたか。
    pub archived: bool,
}

/// ハンドルを閉じたことの、他に伝える変化。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Closing {
    /// 書いたファイルの変化。
    pub written: Option<Written>,
    /// 記憶域から消えたファイル。
    pub removed: Option<FoldedPath>,
}

/// 開いているファイル。
#[derive(Clone, Debug, Save)]
#[save(through = SavedFile)]
pub struct OpenFile {
    token: FileToken,
    path: FoldedPath,
    opening: Opening,
    position: u64,
    /// ゲストがまだ閉じていないハンドルの数。
    handles: u32,
    /// 終端していない要求の数。
    in_flight: u32,
    /// このハンドルで書いて、まだ伝えていない変化。
    unsent: Unsent,
    /// このハンドルで書いても動かさない時刻。
    pinned: Pinned,
}

/// 保存に書く [`OpenFile`]。
#[derive(Save)]
struct SavedFile {
    #[save(1)]
    token: FileToken,
    #[save(2)]
    path: FoldedPath,
    #[save(3)]
    read: bool,
    #[save(4)]
    write: bool,
    #[save(5)]
    share: Share,
    #[save(6)]
    position: u64,
    #[save(7)]
    handles: u32,
    #[save(8)]
    in_flight: u32,
    #[save(9)]
    unsent: Unsent,
    #[save(10)]
    pinned: Pinned,
    #[save(11, absent = false)]
    delete: bool,
    /// 属性と時刻を変えられるか。この欄の無い保存を書いた版は、書けるファイルだけを変えられるものとして開いた。
    #[save(12, absent = None)]
    attributes: Option<bool>,
    #[save(13, absent = false)]
    vanishes: bool,
    /// 記述子に触れる権利。
    #[save(14, absent = None)]
    security: Option<SecurityRights>,
}

impl From<&OpenFile> for SavedFile {
    fn from(file: &OpenFile) -> Self {
        let OpenFile { token, path, opening: Opening { access, share, vanishes }, position, handles, in_flight, unsent, pinned } = file.clone();
        let Access { read, write, delete, attributes, security } = access;
        SavedFile { token, path, read, write, share, position, handles, in_flight, unsent, pinned, delete, attributes: Some(attributes), vanishes, security: Some(security) }
    }
}

impl From<SavedFile> for OpenFile {
    fn from(saved: SavedFile) -> Self {
        let SavedFile { token, path, read, write, share, position, handles, in_flight, unsent, pinned, delete, attributes, vanishes, security } = saved;
        let security = security.absent(Absent::Omitted, SecurityRights::older(read || write));
        let access = Access { read, write, delete, attributes: attributes.absent(Absent::Omitted, write), security };
        OpenFile { token, path, opening: Opening { access, share, vanishes }, position, handles, in_flight, unsent, pinned }
    }
}

/// 開いたファイルに書いて、まだ伝えていない変化 (ゲストが閉じたときに伝える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Unsent {
    /// 書いていない。
    #[save(1)]
    Nothing,
    /// 書いたが伸ばしていない (閉じたとき ARCHIVE を足す。guest/fileattr.golden の open.write)。
    #[save(2)]
    Written,
    /// 書いてファイルを伸ばした (閉じたときに大きさの変化も伝える。guest/chgkinds.golden の close.written)。
    #[save(3)]
    Grown,
}

impl Unsent {
    /// `grew` (伸ばしたか) の書き込みの後の変化。
    ///
    /// # 契約
    /// - 後: 一度でも伸ばしていれば [`Unsent::Grown`]、他は [`Unsent::Written`] @test(open_files_follow_the_model)
    ///
    /// 篩型で絞らない: 変化はどれでも (選ぶだけ)
    #[flux_rs::spec(fn(Self, bool) -> Self)]
    const fn after(self, grew: bool) -> Unsent {
        if grew || matches!(self, Unsent::Grown) { Unsent::Grown } else { Unsent::Written }
    }
}

impl OpenFile {
    /// ホストでの識別。
    ///
    /// # 契約
    /// - 後: 開いたときのホストでの識別 @test(open_files_follow_the_model)
    #[must_use]
    pub const fn token(&self) -> FileToken {
        self.token
    }

    /// 道筋。
    ///
    /// # 契約
    /// - 後: 開いたときの (移したなら移した後の) 道筋 @test(open_files_follow_the_model)
    #[must_use]
    pub const fn path(&self) -> &FoldedPath {
        &self.path
    }

    /// 記述子に触れる権利。
    #[must_use]
    pub const fn security_rights(&self) -> SecurityRights {
        self.opening.access.security
    }

    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読むために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn readable(&self) -> bool {
        self.opening.access.read
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書くために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn writable(&self) -> bool {
        self.opening.access.write
    }

    /// 属性と時刻を変えられるか。
    ///
    /// # 契約
    /// - 後: 属性と時刻を変えるために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn stampable(&self) -> bool {
        self.opening.access.attributes
    }

    /// 次に読み書きする位置。
    ///
    /// # 契約
    /// - 後: 次に読み書きする位置 @test(open_files_follow_the_model)
    #[must_use]
    ///
    /// 篩型で絞らない: 位置はどの値でも (移すだけ)
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// ゲストがまだ閉じていないか。
    ///
    /// # 契約
    /// - 後: 閉じていないハンドルが一つ以上あるか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn held(&self) -> bool {
        self.handles > 0
    }

    /// 終端していない要求があるか。
    ///
    /// # 契約
    /// - 後: 終端していない要求が一つ以上あるか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn busy(&self) -> bool {
        self.in_flight > 0
    }

    /// 転送したバイト数だけ位置を進める。
    ///
    /// # 契約
    /// - 後: 位置が `by` だけ進む (u64 の上限で止まる) @test(advancing_saturates)
    /// - 変える: self.position
    ///
    /// 篩型で絞らない: 位置はどの値でも (移すだけ)
    #[flux_rs::spec(fn(&mut Self, u64))]
    pub const fn advance(&mut self, by: u64) {
        self.position = self.position.saturating_add(by);
    }
}

/// 時刻 `now` に決まった、ファイルの長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length {
    /// 長さ (バイト)。
    pub len: u64,
    /// 時刻 (FILETIME)。
    pub now: u64,
}

/// 開いているファイルの表。
#[derive(Debug, Default, Save)]
pub struct Files {
    #[save(1)]
    open: BTreeMap<FileKey, OpenFile>,
    #[save(2)]
    next: u32,
    /// 開いているファイルの長さ (道筋ごと)。開いたときのホストの長さから始め、書いた分だけ伸ばす。
    #[save(3)]
    lengths: BTreeMap<Subject, u64>,
    /// ゲストが作るか変えた名前の属性 (sake の記憶域は属性を持たないので、実行の間だけ道筋ごとに覚える)。
    #[save(4)]
    marks: BTreeMap<Subject, Marks>,
    /// 名前の時刻と番号 (同じく実行の間だけ覚える)。
    #[save(5)]
    stamps: Stamps,
    /// 範囲の錠と、掛けたハンドル (掛けた順)。ゲストが閉じたハンドルの錠は無い。掛けるゲストは稀なので、開いたファイルごとの欄にしない。
    #[save(6)]
    locks: Vec<Lock>,
    /// 消えると決まり、残りのハンドルが閉じるのを待つファイル。どれも閉じていないハンドルがある。
    #[save(7, absent = BTreeSet::new())]
    vanishing: BTreeSet<FoldedPath>,
    /// 同じ中身を指す名前の組。
    #[save(8, absent = Linked::default())]
    linked: Linked,
    /// 組の名前ごとの、ディレクトリの一覧に出る情報。NTFS はこれを、その名前で触れたときにだけ更新する (guest/linkshare.golden の
    /// list closed・list opened)。
    #[save(9, absent = BTreeMap::new())]
    listed: BTreeMap<FoldedPath, Listed>,
    /// 開いているディレクトリ。鍵はファイルと同じ番号の並び。
    #[save(10, absent = BTreeMap::new())]
    directories: BTreeMap<FileKey, OpenDirectory>,
    /// ゲストが付けたか移した記述子。
    #[save(11, absent = Securities::default())]
    securities: Securities,
}

/// 組の名前の、ディレクトリの一覧に出る情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    /// 覚えていた属性。
    #[save(1)]
    pub marks: Option<Marks>,
    /// 長さ。
    #[save(2)]
    pub len: u64,
    /// 時刻と番号。
    #[save(3)]
    pub stamp: Option<Stamp>,
}

/// 他の名前もあるファイル `path` の中身の番号。
fn shared_node<N: Namespace + ?Sized>(path: &FoldedPath, storage: &mut N) -> Option<u64> {
    let found = storage.identify(&path.clone().into_path()).ok().flatten()?;
    (found.links > 1).then_some(found.node)
}

/// 開いているファイルの、保存を開いたホストで開き直すのに要るもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// 保存した側のホストの識別。
    #[save(1)]
    pub token: u64,
    /// 道筋。
    #[save(2)]
    pub path: FoldedPath,
    /// 読むか。
    #[save(3)]
    pub read: bool,
    /// 書くか。
    #[save(4)]
    pub write: bool,
}

impl Files {
    /// ホストで開いている全てのファイル (ハンドルを閉じた後で、未完了の要求を待つものも)。
    pub fn all_held(&self) -> impl Iterator<Item = Held> {
        self.open.values().map(|file| Held { token: file.token.0, path: file.path.clone(), read: file.opening.reads_host(), write: file.opening.access.write })
    }

    /// 実行の時刻 `now` のファイルの時刻 ([`Stamps::clock`])。
    pub fn clock<F: FnOnce() -> u64>(&mut self, now: kome::Instant, wall: F) -> u64 {
        self.stamps.clock(now, wall)
    }

    /// 名前 `path` の中身の時刻と番号 ([`Stamps::of`])。
    ///
    /// # 契約
    /// - 後: 同じ中身を指すどの名前でも同じ時刻と番号 @test(sake::guests linkshare::the_default_host_matches_windows)
    /// - 変える: self.stamps
    pub fn stamp(&mut self, path: &FoldedPath, now: u64) -> Stamp {
        self.stamps.of(self.linked.subject(path).path(), now)
    }

    /// 名前 `path` の前のファイルの作った時刻を忘れる ([`Stamps::forget_vacated`])。
    pub fn forget_vacated(&mut self, path: &FoldedPath) {
        self.stamps.forget_vacated(path);
    }

    /// 名前 `path` に `entry` を時刻 `now` に作った ([`Stamps::born`])。
    ///
    /// # 契約
    /// - 前: `path` はどの組にも入っていない @caller
    /// - 後: [`Stamps::born`] の通り @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self.stamps
    pub fn born(&mut self, path: FoldedPath, entry: Entry, now: u64) -> Stamp {
        self.stamps.born(path, entry, now)
    }

    /// 名前 `path` の中身を時刻 `now` に書いた ([`Stamps::wrote`])。
    ///
    /// # 契約
    /// - 後: 同じ中身を指すどの名前の時刻も動く @test(sake::guests linkshare::the_default_host_matches_windows)
    /// - 変える: self.stamps
    pub fn wrote(&mut self, path: &FoldedPath, now: u64, pinned: Pinned) {
        self.stamps.wrote(self.linked.subject(path).path(), now, pinned);
    }

    /// `from` の中身を時刻 `now` に `to` へ写した ([`Stamps::wrote_copy`])。
    ///
    /// # 契約
    /// - 後: [`Stamps::wrote_copy`] を中身の鍵で行う @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self.stamps
    pub fn wrote_copy(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        let (from, to) = (self.linked.subject(from), self.linked.subject(to));
        self.stamps.wrote_copy(from.path(), to.path(), over, now);
    }

    /// 名前 `existing` の中身を指す名前 `name` を足した (CreateHardLinkA)。`len` は中身の長さ。
    ///
    /// # 契約
    /// - 後: 二つの名前は属性・時刻・長さ・共有・錠を共にし、一覧の情報はどちらも今のものになる。`name` のあるディレクトリの書いた時刻が `now` になる @test(sake::guests linkshare::the_default_host_matches_windows) @test(sake::guests hardlink::the_default_host_matches_windows)
    /// - 変える: self
    pub fn link(&mut self, existing: &FoldedPath, name: FoldedPath, Length { len, now }: Length) {
        self.stamp(existing, now);
        self.stamps.entered(&name, now);
        self.linked.join(existing, name.clone());
        self.refresh(existing, len);
        self.refresh(&name, len);
    }

    /// 名前 `path` がリンクのあるファイルの知らない名前なら、同じ中身の組に入れる (前の実行で作られたリンク)。組が一つも
    /// 無ければ記憶域に尋ねない。
    ///
    /// # 契約
    /// - 後: `path` の中身が組のもののどれかと同じなら、その組に入る。他は変えない @test(a_link_made_before_the_run_is_found)
    /// - 変える: self.linked, storage
    fn discover<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, storage: &mut N) {
        if self.linked.is_empty() || self.linked.contains(path) {
            return;
        }
        let Some(wanted) = shared_node(path, storage) else { return };
        for head in self.linked.heads() {
            if shared_node(&head, storage) == Some(wanted) {
                self.linked.join(&head, path.clone());
                return;
            }
        }
    }

    /// 名前 `path` のファイルに他の名前もある。まだどの組にも無ければ組に入れる (知っている組に同じ中身が無ければ一つだけの組)。
    ///
    /// # 契約
    /// - 後: `path` は組に入り、一覧の情報は今のものになる。後で他の名前が開くか聞かれれば同じ組になる @test(a_link_made_before_the_run_is_found)
    /// - 変える: self.linked, self.listed, storage
    pub fn linked_file<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, len: u64, storage: &mut N) {
        self.discover(path, storage);
        if !self.linked.contains(path) {
            self.linked.join(path, path.clone());
        }
        self.refresh(path, len);
    }

    /// 組の名前 `path` の、ディレクトリの一覧に出る情報。開いているか組に無い名前は `None` (今の情報を出す)。
    ///
    /// # 契約
    /// - 後: 組の名前で、ゲストが開いていなければ、最後にその名前で触れたときの情報 @test(sake::guests linkshare::the_default_host_matches_windows)
    #[must_use]
    pub fn listed(&self, path: &FoldedPath) -> Option<Listed> {
        if self.held_at(path) {
            return None;
        }
        self.listed.get(path).copied()
    }

    /// 組の名前 `path` の一覧の情報を今のものにする。
    fn refresh(&mut self, path: &FoldedPath, len: u64) {
        if !self.linked.contains(path) {
            return;
        }
        let subject = self.linked.subject(path);
        let listed = Listed { marks: self.marks.get(&subject).copied(), len, stamp: self.stamps.known(subject.path()) };
        self.listed.insert(path.clone(), listed);
    }

    /// 属性を変えた組の名前 `path` の一覧の情報を今のものにする (長さは開いていなければ一覧のもの)。
    fn relisted(&mut self, path: &FoldedPath, subject: &Subject) {
        let Some(listed) = self.listed.get(path) else { return };
        let mut len = listed.len;
        if let Some(open) = self.lengths.get(subject) {
            len = *open;
        }
        self.refresh(path, len);
    }

    /// 名前 `path` が無くなった。他の名前の残る中身の状態は、代表が替われば新しい鍵へ移して残し、残らなければ忘れる。
    fn detach(&mut self, path: &FoldedPath) {
        self.listed.remove(path);
        let own = self.linked.subject(path);
        match self.linked.leave(path) {
            Some(Left::Kept) => {}
            Some(Left::Moved { from, to }) => {
                if let Some(marks) = self.marks.remove(&from) {
                    self.marks.insert(to.clone(), marks);
                }
                if let Some(len) = self.lengths.remove(&from) {
                    self.lengths.insert(to.clone(), len);
                }
                self.stamps.copied(from.path(), to.path());
                self.securities.renamed(from.path(), to.path());
            }
            Some(Left::Orphaned(gone)) => {
                self.marks.remove(&gone);
                self.lengths.remove(&gone);
                self.securities.removed(gone.path());
            }
            None => {
                self.marks.remove(&own);
                self.lengths.remove(&own);
            }
        }
    }

    /// ゲストが閉じていないファイルの道筋。
    ///
    /// # 契約
    /// - 拒む: ゲストが閉じたか無い鍵なら `None`
    /// - 後: そのファイルの道筋 (大文字と小文字の違いを除いた形) @test(open_files_follow_the_model)
    #[must_use]
    pub fn path(&self, key: FileKey) -> Option<&FoldedPath> {
        self.get(key).map(|file| &file.path)
    }

    /// ディレクトリ `path` を `opening` で開いた。
    ///
    /// # 契約
    /// - 後: 新しい鍵で覚える @test(sake::guests dirhandle::the_default_host_matches_windows)
    /// - 変える: self.directories, self.next
    pub fn open_directory(&mut self, path: FoldedPath, opening: Opening) -> FileKey {
        let key = FileKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.directories.insert(key, OpenDirectory::new(path, opening));
        key
    }

    /// 開いているディレクトリ。
    ///
    /// # 契約
    /// - 拒む: 無い鍵なら `None`
    /// - 後: その鍵のディレクトリ @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub fn directory(&self, key: FileKey) -> Option<&OpenDirectory> {
        self.directories.get(&key)
    }

    /// ディレクトリのハンドルを一つ写した (DuplicateHandle)。
    ///
    /// # 契約
    /// - 後: ハンドルの数を一つ増やす。無い鍵なら何もしない @test(sake::guests dirhandle::the_default_host_matches_windows)
    /// - 変える: self.directories
    pub fn duplicated_directory(&mut self, key: FileKey) {
        if let Some(directory) = self.directories.get_mut(&key) {
            directory.handles = directory.handles.saturating_add(1);
        }
    }

    /// ディレクトリのハンドルを一つ閉じた。最後なら忘れる。
    ///
    /// # 契約
    /// - 後: ハンドルの数を一つ減らし、0 になれば表から消す。無い鍵なら何もしない @test(sake::guests dirhandle::the_default_host_matches_windows)
    /// - 変える: self.directories
    pub fn close_directory(&mut self, key: FileKey) {
        if let Some(directory) = self.directories.get_mut(&key) {
            directory.handles = directory.handles.saturating_sub(1);
            if directory.handles == 0 {
                self.directories.remove(&key);
            }
        }
    }

    /// 開いたディレクトリの三つの時刻を、時刻 `now` に `wishes` で決めた (SetFileTime)。
    ///
    /// # 契約
    /// - 後: 表にあれば、その道筋の時刻を [`Stamps::set`] で決める @test(sake::guests dirhandle::the_default_host_matches_windows)
    /// - 変える: self.stamps
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, FileKey, Wishes, u64))]
    pub fn set_directory_times(&mut self, key: FileKey, wishes: Wishes, now: u64) {
        let Some(directory) = self.directories.get(&key) else { return };
        self.stamps.set(&directory.path, wishes, now);
    }

    /// 道筋 `path` のディレクトリを開いているか。
    ///
    /// # 契約
    /// - 後: 道筋が `path` のディレクトリがあれば真 @test(sake::guests dirhandle::the_default_host_matches_windows)
    #[must_use]
    pub fn directory_held(&self, path: &FoldedPath) -> bool {
        self.directories.values().any(|directory| directory.path == *path)
    }

    /// 道筋 `path` の名前の属性を `marks` にする (作ったとき、属性を変えたとき、写した先)。
    ///
    /// # 契約
    /// - 後: `path` の印を `marks` にする。作った直後の印 (覚えていない名前と同じ答え) なら覚えずに忘れる (表を伸ばさない) @test(sake::guests fileattr::the_default_host_matches_windows)
    /// - 変える: self.marks
    pub fn mark(&mut self, path: FoldedPath, marks: Marks) {
        let subject = self.linked.subject(&path);
        if marks.is_fresh() {
            self.marks.remove(&subject);
        } else {
            self.marks.insert(subject.clone(), marks);
        }
        self.relisted(&path, &subject);
    }

    /// 道筋 `path` の `entry` を時刻 `now` に消した。属性と時刻と番号を忘れる。
    ///
    /// # 契約
    /// - 後: `path` の印は覚えておらず、時刻と番号は [`Stamps::forget`] の通り @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self.marks, self.stamps, self.linked, self.listed, self.lengths
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, Entry, u64))]
    pub fn removed(&mut self, path: &FoldedPath, entry: Entry, now: u64) {
        if self.linked.contains(path) {
            self.detach(path);
        } else {
            self.marks.remove(&self.linked.subject(path));
            self.securities.removed(self.linked.subject(path).path());
        }
        self.stamps.forget(path, entry, now);
    }

    /// 道筋 `path` の名前の覚えている属性。
    ///
    /// # 契約
    /// - 拒む: 忘れたか覚えていなければ `None`
    /// - 後: [`Files::mark`] で最後に覚えた印 @test(sake::guests fileattr::the_default_host_matches_windows)
    #[must_use]
    pub fn marks<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, storage: &mut N) -> Option<Marks> {
        self.discover(path, storage);
        self.marks.get(&self.linked.subject(path)).copied()
    }

    /// `path` を `opening` で開けない訳。
    ///
    /// # 契約
    /// - 拒む: 開けるなら `None`
    /// - 後: 消えるのを待つファイルなら [`Obstacle::Vanishing`]、ゲストが閉じていない同じ道筋のどれかと [`Opening::clashes`] なら [`Obstacle::Sharing`] @test(open_files_follow_the_model) @test(sake::guests closedel::the_default_host_matches_windows)
    #[must_use]
    pub fn obstacle<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, opening: Opening, storage: &mut N) -> Option<Obstacle> {
        self.discover(path, storage);
        let subject = self.linked.subject(path);
        self.clashing(path, opening, |file| self.linked.subject(&file.path) == subject)
    }

    /// 名前 `path` を `opening` で消すか移せない訳。同じ中身の他の名前を開いていても、名前は消せて移せる
    /// (guest/linkshare.golden の delete・share move other)。
    ///
    /// # 契約
    /// - 拒む: できるなら `None`
    /// - 後: 消えるのを待つ名前なら [`Obstacle::Vanishing`]、ゲストが閉じていない同じ名前のどれかと [`Opening::clashes`] なら [`Obstacle::Sharing`] @test(open_files_follow_the_model) @test(sake::guests linkshare::the_default_host_matches_windows)
    #[must_use]
    pub fn name_obstacle(&self, path: &FoldedPath, opening: Opening) -> Option<Obstacle> {
        self.clashing(path, opening, |file| file.path == *path)
    }

    /// `path` が消えるのを待つか、`same` に当たる開いたファイルが `opening` とぶつかる訳。
    fn clashing(&self, path: &FoldedPath, opening: Opening, same: impl Fn(&OpenFile) -> bool) -> Option<Obstacle> {
        if self.vanishing.contains(path) {
            return Some(Obstacle::Vanishing);
        }
        let file = self.open.values().any(|file| file.held() && same(file) && file.opening.clashes(opening));
        let directory = self.directories.values().any(|directory| directory.path == *path && directory.opening().clashes(opening));
        (file || directory).then_some(Obstacle::Sharing)
    }

    /// 道筋 `path` のファイルが、消えると決まって残りのハンドルを待っているか。
    ///
    /// # 契約
    /// - 後: FILE_FLAG_DELETE_ON_CLOSE のハンドルを閉じた後で、他のハンドルが残っていれば真 @test(open_files_follow_the_model)
    #[must_use]
    pub fn vanishing(&self, path: &HostPath) -> bool {
        !self.vanishing.is_empty() && self.vanishing.contains(&path.folded())
    }

    /// ゲストが閉じていない、`path` を開いたものがあるか。
    ///
    /// # 契約
    /// - 後: 道筋が `path` でハンドルの残るものがあれば真 @test(open_files_follow_the_model)
    #[must_use]
    pub fn held_at(&self, path: &FoldedPath) -> bool {
        self.open.values().any(|file| file.held() && file.path == *path)
    }

    /// `path` の下 (`path` 自身を含めない) に、ゲストが閉じていないファイルがあるか。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていないどれかの道筋が `path` より長く `path` で始まるか @test(open_files_follow_the_model)
    #[must_use]
    pub fn held_below(&self, path: &FoldedPath) -> bool {
        let below = |other: &FoldedPath| other.parts().len() > path.parts().len() && other.parts().starts_with(path.parts());
        self.open.values().any(|file| file.held() && below(&file.path)) || self.directories.values().any(|directory| below(&directory.path))
    }

    /// `path` を開いたものが表に残っているか (ゲストが閉じて要求の終端を待つものも含める)。
    ///
    /// # 契約
    /// - 後: 道筋が `path` のものが表にあるか @test(open_files_follow_the_model)
    #[must_use]
    pub fn in_table(&self, path: &FoldedPath) -> bool {
        self.open.values().any(|file| file.path == *path)
    }

    /// 記憶域で `from` を時刻 `now` に `to` へ移した (MoveFileA)。`over` は `to` に置き換えたファイルが在ったか。`from` とその下の開いたファイルの道筋・長さ・属性・時刻と番号を `to` の下へ付け替え、移す前の `to` のものを忘れる。
    ///
    /// # 契約
    /// - 前: `to` を開いたものは表に無い (移す先に置き換えたファイルの識別は残らない) @caller
    /// - 後: `from` で始まる道筋の開いたもの・長さ・属性・時刻と番号は、同じ残りを `to` に付けた道筋のものになる。`to` の前のものは消える @test(open_files_follow_the_model)
    /// - 変える: self.open, self.lengths, self.marks, self.stamps, self.vanishing, self.linked, self.listed
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, &FoldedPath, bool, u64))]
    pub fn renamed(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        self.detach(to);
        self.securities.renamed(from, to);
        self.stamps.renamed(from, to, over, now);
        for file in self.open.values_mut() {
            if let Some(path) = file.path.rebased(from, to) {
                file.path = path;
            }
        }
        for directory in self.directories.values_mut() {
            if let Some(path) = directory.path.rebased(from, to) {
                directory.path = path;
            }
        }
        self.linked.rebase(from, to);
        self.lengths = std::mem::take(&mut self.lengths).into_iter().map(|(subject, len)| (Linked::rebased(subject, from, to), len)).collect();
        self.vanishing = std::mem::take(&mut self.vanishing).into_iter().map(|path| path.rebased(from, to).absent(Absent::Declined, path)).collect();
        self.marks = std::mem::take(&mut self.marks).into_iter().map(|(subject, marks)| (Linked::rebased(subject, from, to), marks)).collect();
        self.listed = std::mem::take(&mut self.listed).into_iter().map(|(path, listed)| (path.rebased(from, to).absent(Absent::Declined, path), listed)).collect();
    }

    /// 記述子を一つでも持つか。持たなければ、どの道筋も根から受け継いだままである。
    #[must_use]
    pub const fn secured(&self) -> bool {
        !self.securities.is_empty()
    }

    /// `path` か上のどれかに記述子を置いたか。置いていなければ、根から受け継いだままである。
    #[must_use]
    pub fn governed(&self, path: &FoldedPath) -> bool {
        self.securities.governed(self.linked.subject(path).path())
    }

    /// `path` (種類は `node`) の記述子。
    ///
    /// # 契約
    /// - 拒む: 受け継ぐ中身を測っていなければ `None`
    #[must_use]
    pub fn security(&self, path: &FoldedPath, node: Node) -> Option<Record> {
        self.securities.of(self.linked.subject(path).path(), node)
    }

    /// `path` に記述子 `record` を置く。
    ///
    /// # 契約
    /// - 拒む: 下の記述子の中身を測っていなければ偽
    /// - 変える: self.securities
    #[must_use]
    pub fn set_security(&mut self, path: &FoldedPath, record: Record) -> bool {
        self.securities.set(self.linked.subject(path).path(), record)
    }

    /// `path` を移す前に、今の記述子を持つ。
    ///
    /// # 契約
    /// - 変える: self.securities
    pub fn pin_security(&mut self, path: &FoldedPath, node: Node) {
        self.securities.pin(self.linked.subject(path).path(), node);
    }

    /// 記憶域で `path` のファイルの中身を長さ `len` のものに置き換えた (CopyFileA の写す先)。
    ///
    /// # 契約
    /// - 後: `path` を開いたものがあれば、その長さを `len` にする @test(open_files_follow_the_model)
    /// - 変える: self.lengths
    ///
    /// 篩型で絞らない: 長さはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, u64))]
    pub fn replaced(&mut self, path: &FoldedPath, len: u64) {
        if let Some(known) = self.lengths.get_mut(&self.linked.subject(path)) {
            *known = len;
        }
    }

    /// 開いたファイルを登録する。`len` は開いた後のホストでの長さ。
    ///
    /// # 契約
    /// - 後: 新しい鍵で、位置 0、未完了の要求 0 の開いたファイルを登録し、その道筋の長さを `len` にして鍵を返す @test(open_files_follow_the_model)
    /// - 変える: self.lengths, self.next, self.open
    ///
    /// 篩型で絞らない: 大きさはどの値でも (載せるだけ)
    #[flux_rs::spec(fn(&mut Self, FileToken, FoldedPath, Opening, u64) -> FileKey)]
    pub fn insert(&mut self, token: FileToken, path: FoldedPath, opening: Opening, len: u64) -> FileKey {
        let key = FileKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.lengths.insert(self.linked.subject(&path), len);
        self.refresh(&path, len);
        self.open.insert(key, OpenFile { token, path, opening, position: 0, handles: 1, in_flight: 0, unsent: Unsent::Nothing, pinned: Pinned::default() });
        key
    }

    /// 道筋 `path` のファイルの範囲 `span` に掛かっている錠のうち、`refuses` が真になるものがあるか (`refuses` は、`key` のハンドルのものかと掛け方を受け取る)。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていない同じ道筋の、`span` とぶつかる錠のどれかで `refuses` が真か @test(open_files_follow_the_model)
    fn any_lock(&self, path: &FoldedPath, key: Option<FileKey>, span: Span, refuses: impl Fn(bool, Hold) -> bool) -> bool {
        let subject = self.linked.subject(path);
        self.locks.iter().any(|lock| lock.span.collides(span) && refuses(Some(lock.owner) == key, lock.hold) && self.get(lock.owner).is_some_and(|file| self.linked.subject(&file.path) == subject))
    }

    /// `key` のハンドルで範囲 `span` を `usage` のように使うのを、同じファイルの錠が拒むか。
    ///
    /// # 契約
    /// - 後: ぶつかる錠のどれかが使い方を拒むか ([`Hold::refuses_use`])。閉じたか無い鍵なら偽 @test(open_files_follow_the_model)
    #[must_use]
    pub fn barred(&self, key: FileKey, span: Span, usage: Usage) -> bool {
        self.get(key).is_some_and(|asker| self.any_lock(&asker.path, Some(key), span, |own, hold| hold.refuses_use(own, usage)))
    }

    /// 道筋 `path` のファイルの範囲 `span` を、新しく開いて `usage` のように使うのを錠が拒むか。
    ///
    /// # 契約
    /// - 後: ぶつかる錠のどれかが、他のハンドルの使い方として拒むか ([`Hold::refuses_use`]) @test(open_files_follow_the_model)
    #[must_use]
    pub fn locked(&self, path: &FoldedPath, span: Span, usage: Usage) -> bool {
        self.any_lock(path, None, span, |own, hold| hold.refuses_use(own, usage))
    }

    /// `key` のハンドルで範囲 `span` に錠を掛ける (錠は `key` を閉じるまで残る)。
    ///
    /// # 契約
    /// - 後: 同じファイルのどの錠も拒まなければ ([`Hold::refuses_lock`]) 掛けて真、拒むか閉じた鍵なら何もせずに偽 @test(open_files_follow_the_model)
    /// - 変える: self.locks
    pub fn lock(&mut self, key: FileKey, span: Span, hold: Hold) -> bool {
        let free = self.lockable(key, span, hold);
        if free {
            self.locks.push(Lock { owner: key, span, hold });
        }
        free
    }

    /// `key` のハンドルで範囲 `span` に `hold` の錠を今掛けられるか。
    ///
    /// # 契約
    /// - 後: 同じファイルのどの錠も拒まないか ([`Hold::refuses_lock`])。閉じた鍵なら偽 @test(open_files_follow_the_model)
    fn lockable(&self, key: FileKey, span: Span, hold: Hold) -> bool {
        self.get(key).is_some_and(|file| !self.any_lock(&file.path, Some(key), span, |own, held| held.refuses_lock(own, hold)))
    }

    /// `key` のハンドルで掛けた、ちょうど範囲 `span` の錠を一つ外す (排他と共有の両方があれば排他を先に外す)。
    ///
    /// # 契約
    /// - 後: 同じ範囲の錠があれば、排他のもの、無ければ共有のものを一つ外して真。無いか閉じた鍵なら偽 @test(open_files_follow_the_model)
    /// - 変える: self.locks
    pub fn unlock(&mut self, key: FileKey, span: Span) -> bool {
        let found = [Hold::Exclusive, Hold::Shared].into_iter().find_map(|hold| self.locks.iter().position(|lock| *lock == Lock { owner: key, span, hold }));
        let Some(at) = found else { return false };
        self.locks.remove(at);
        true
    }

    /// 開いているファイルの今の長さ。
    ///
    /// # 契約
    /// - 拒む: ゲストが閉じたか無い鍵なら `None`
    /// - 後: そのファイルの道筋の今の長さ @test(open_files_follow_the_model)
    #[must_use]
    ///
    /// 篩型で絞らない: 大きさはどの値でも (欄を返すだけ)
    pub fn length(&self, key: FileKey) -> Option<u64> {
        self.get(key).and_then(|file| self.known_length(&file.path))
    }

    /// 表にある (ゲストが閉じて要求の終端を待つものも含む) 道筋 `path` の今の長さ。
    ///
    /// # 契約
    /// - 拒む: `path` を開いたものが表に無ければ `None`
    /// - 後: その道筋の今の長さ @test(open_files_follow_the_model)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (欄を返すだけ)
    #[must_use]
    pub fn known_length(&self, path: &FoldedPath) -> Option<u64> {
        self.lengths.get(&self.linked.subject(path)).copied()
    }

    /// 次に読み書きする位置を変える。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていなければ位置を `position` にする。他は何もしない @test(open_files_follow_the_model)
    /// - 変える: self.open
    ///
    /// 篩型で絞らない: 位置はどの値でも (移すだけ)
    #[flux_rs::spec(fn(&mut Self, FileKey, u64))]
    pub fn seek(&mut self, key: FileKey, position: u64) {
        if let Some(file) = self.open.get_mut(&key).filter(|file| file.held()) {
            file.position = position;
        }
    }

    /// ゲストがまだ閉じていないファイル。
    ///
    /// # 契約
    /// - 拒む: ゲストが閉じたか無い鍵なら `None`
    /// - 後: そのファイル @test(open_files_follow_the_model)
    #[must_use]
    pub fn get(&self, key: FileKey) -> Option<&OpenFile> {
        self.open.get(&key).filter(|file| file.held())
    }

    /// 未完了の要求を一つ数える。
    ///
    /// # 契約
    /// - 後: 表にあれば未完了の要求を一つ足す (閉じられていても数える) @test(open_files_follow_the_model)
    /// - 変える: self.open
    pub fn begin(&mut self, key: FileKey) {
        if let Some(file) = self.open.get_mut(&key) {
            file.in_flight = file.in_flight.saturating_add(1);
        }
    }

    /// 要求が終端した。`advance` だけ位置を進め (`wrote` が時刻なら、その時刻に書いたものとして長さを位置まで伸ばし)、
    /// 閉じられていて他に要求が無ければホストでも閉じる。
    ///
    /// # 契約
    /// - 後: 表にあれば未完了の要求を一つ減らし、位置を進め、1 バイト以上の書き込みなら書いた印を付けて道筋の長さを位置まで伸ばし、時刻を [`Stamps::wrote`] で動かす (動かさないと決めた時刻は残す)。閉じられて要求が無くなれば表から外してホストで閉じる @test(open_files_follow_the_model)
    /// - 変える: self.lengths, self.open, self.stamps, storage
    /// - 順序: 長さを伸ばしてから、閉じるかを決める @test(open_files_follow_the_model)
    ///
    /// 篩型で絞らない: 位置はどの値でも (移すだけ)
    #[flux_rs::spec(fn<N>(&mut Self, FileKey, u64, Option<u64>, &mut N))]
    pub fn end<N: Namespace + ?Sized>(&mut self, key: FileKey, advance: u64, wrote: Option<u64>, storage: &mut N) {
        let start = self.open.get(&key).map(OpenFile::position).absent(Absent::NotFound, 0);
        self.end_at(key, sake_geom::Span { start, len: advance }, wrote, true, storage);
    }

    /// 位置 `start` から始めた要求が `done` バイトで終端した。`moves` ならファイルの位置をその終わりへ動かす。
    ///
    /// # 契約
    /// - 後: 表にあれば未完了の要求を一つ減らし、1 バイト以上なら `moves` のとき位置を転送した範囲の終わりにし、1 バイト以上の書き込みなら書いた印を付けて道筋の長さを範囲の終わりまで伸ばし、書いた時刻を `wrote` にする。閉じられて要求が無くなれば表から外してホストで閉じる @test(open_files_follow_the_model) @test(sake::guests asyncio::the_default_host_matches_windows)
    /// - 変える: self.lengths, self.open, self.stamps, storage
    /// - 順序: 長さを伸ばしてから、閉じるかを決める @test(open_files_follow_the_model)
    ///
    /// 篩型で絞らない: 位置はどの値でも (移すだけ)
    #[flux_rs::spec(fn<N>(&mut Self, FileKey, sake_geom::Span<u64>, Option<u64>, bool, &mut N))]
    pub fn end_at<N: Namespace + ?Sized>(&mut self, key: FileKey, sake_geom::Span { start, len: done }: sake_geom::Span<u64>, wrote: Option<u64>, moves: bool, storage: &mut N) {
        let Some(file) = self.open.get_mut(&key) else { return };
        file.in_flight = file.in_flight.saturating_sub(1);
        let subject = self.linked.subject(&file.path);
        let end = start.saturating_add(done);
        if moves && done > 0 {
            file.position = end;
        }
        // 0 バイトの書き込みは、書いた時刻も長さも変えない (guest/chgkinds.golden の write.empty)。
        if let Some(now) = wrote.filter(|_| done > 0) {
            let grew = self.lengths.get_mut(&subject).is_some_and(|len| end > std::mem::replace(len, (*len).max(end)));
            file.unsent = file.unsent.after(grew);
            self.stamps.wrote(subject.path(), now, file.pinned);
        }
        self.sweep(key, storage);
    }

    /// ファイルの長さを変える要求 (SetEndOfFile) が時刻 `now` に済んだ。位置は変えない。
    ///
    /// # 契約
    /// - 拒む: 無い鍵なら `None`
    /// - 後: 表にあれば、その道筋の長さを `len` にし (位置はそのまま)、印に ARCHIVE を足し、時刻を [`Stamps::wrote`] で動かして、変わったものを返す。このハンドルで前に書いた分もこれで伝わり、閉じても伝えない (guest/chgkinds.golden の set_end・close.set_end) @test(sake::guests setend::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows)
    /// - 変える: self.lengths, self.marks, self.open, self.stamps
    ///
    /// 篩型で絞らない: 長さと時刻はどの値でも (覚えるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&mut Self, FileKey, Length) -> Option<Written>)]
    pub fn resize(&mut self, key: FileKey, Length { len, now }: Length) -> Option<Written> {
        let file = self.open.get_mut(&key)?;
        let mut sized = std::mem::replace(&mut file.unsent, Unsent::Nothing) == Unsent::Grown;
        let subject = self.linked.subject(&file.path);
        if let Some(known) = self.lengths.get_mut(&subject) {
            sized |= *known != len;
            *known = len;
        }
        // 長さを変えたファイルはすぐ ARCHIVE を持つ (guest/fileattr.golden の open.set_end)。
        let path = file.path.clone();
        let pinned = file.pinned;
        self.stamps.wrote(subject.path(), now, pinned);
        let archived = self.archive(&path);
        Some(Written { path, sized, archived })
    }

    /// 開いたファイルの三つの時刻を、時刻 `now` に `wishes` で決めた (SetFileTime)。
    ///
    /// # 契約
    /// - 後: 表にあれば、その道筋の時刻を [`Stamps::set`] で決め、このハンドルで動かさない時刻を [`Pinned::after`] にする @test(open_files_follow_the_model) @test(sake::guests timekeep::the_default_host_matches_windows)
    /// - 変える: self.open, self.stamps
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, FileKey, Wishes, u64))]
    pub fn set_times(&mut self, key: FileKey, wishes: Wishes, now: u64) {
        let Some(file) = self.open.get_mut(&key) else { return };
        file.pinned = file.pinned.after(wishes);
        self.stamps.set(self.linked.subject(&file.path).path(), wishes, now);
    }

    /// 道筋 `path` のファイルの覚えている印に ARCHIVE を足す (覚えていないファイルは作った直後と同じく ARCHIVE を持つ)。
    ///
    /// # 契約
    /// - 後: `path` の印がファイルの印なら ARCHIVE を足す。ディレクトリの印と覚えていない名前は変えない。足して印が変わったかを返す @test(sake::guests fileattr::the_default_host_matches_windows)
    /// - 変える: self.marks
    fn archive(&mut self, path: &FoldedPath) -> bool {
        let Some(Marks::File(marks)) = self.marks.get_mut(&self.linked.subject(path)) else { return false };
        let before = std::mem::replace(marks, marks.archived());
        before != *marks
    }

    /// 開いたファイルのハンドルを一つ写した (DuplicateHandle)。位置も共有の条件も同じものを共にする。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていなければハンドルの数を一つ増やす。他は何もしない @test(open_files_follow_the_model)
    /// - 変える: self.open
    pub fn duplicated(&mut self, key: FileKey) {
        if let Some(file) = self.open.get_mut(&key).filter(|file| file.held()) {
            file.handles = file.handles.saturating_add(1);
        }
    }

    /// `key` の全てのハンドルを手放す: 数を 0 にし、掛けた錠を外す。数を 0 にするのはここだけなので、錠が閉じたハンドルに残らない。
    ///
    /// # 契約
    /// - 拒む: 無い鍵なら `None`
    /// - 後: ハンドルの数を 0 にし、掛けた錠を外し、そのファイルを返す @test(open_files_follow_the_model)
    /// - 変える: self.locks, self.open
    fn release(&mut self, key: FileKey) -> Option<&OpenFile> {
        self.locks.retain(|lock| lock.owner != key);
        let file = self.open.get_mut(&key)?;
        file.handles = 0;
        Some(file)
    }

    /// `key` のハンドルを一つ閉じるとファイルが消えるのに、終端していない要求が残っているか。
    ///
    /// # 契約
    /// - 後: 同じ道筋の最後のハンドルで、消えると決まっているか決まり、同じ道筋のどれかに終端していない要求があれば真 @test(open_files_follow_the_model)
    #[must_use]
    pub fn vanishes_busy(&self, key: FileKey) -> bool {
        self.get(key).is_some_and(|file| {
            let shared = file.handles > 1 || self.open.iter().any(|(other, holder)| *other != key && holder.held() && holder.path == file.path);
            !shared && (file.opening.vanishes || self.vanishing.contains(&file.path)) && self.open.values().any(|other| other.busy() && other.path == file.path)
        })
    }

    /// ゲストがファイルのハンドルを一つ閉じた。未完了の要求が終わるまで、ホストのファイルは開いたままにする。
    ///
    /// 消えると決まったファイルは、同じ道筋の最後のハンドルが閉じたときに記憶域から消す。記憶域が断れば名前は残り、Windows と同じく
    /// 閉じた側には伝わらない。
    ///
    /// # 契約
    /// - 前: [`Files::vanishes_busy`] でない @caller
    /// - 拒む: 無い鍵か、最後のハンドルでないなら空 (伝える変化が無い)
    /// - 後: ハンドルの数を一つ減らし、残っていれば他は変えない。最後のハンドルなら、掛けた錠を外し、書いていれば道筋の印に ARCHIVE を足して変わったものを返し、未完了の要求が無ければ表から外してホストで閉じる。同じ道筋が他に無ければその長さを忘れる。消えるファイルとして開いていれば消えると決まり、道筋を開いたハンドルが他に無ければ記憶域から消して、消えた道筋を返す @test(open_files_follow_the_model) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests closedel::the_default_host_matches_windows)
    /// - 変える: self, storage
    /// - 順序: ホストで閉じてから記憶域から消す @test(open_files_follow_the_model)
    pub fn close<N: Namespace + ?Sized>(&mut self, key: FileKey, storage: &mut N) -> Closing {
        let Some(file) = self.open.get_mut(&key) else { return Closing::default() };
        if file.handles > 1 {
            file.handles = file.handles.saturating_sub(1);
            return Closing::default();
        }
        let (path, vanishes, held) = (file.path.clone(), file.opening.vanishes, file.held());
        let mut written = self.release(key).and_then(|file| (file.unsent != Unsent::Nothing).then(|| Written { path: file.path.clone(), sized: file.unsent == Unsent::Grown, archived: false }));
        // 書いたファイルは閉じたときに ARCHIVE を持つ (guest/fileattr.golden の open.write、書いた直後はまだ持たない)。
        if let Some(written) = &mut written {
            written.archived = self.archive(&written.path);
        }
        if let Some(len) = self.known_length(&path) {
            self.refresh(&path, len);
        }
        self.sweep(key, storage);
        if held && vanishes {
            self.vanishing.insert(path.clone());
        }
        let gone = !self.held_at(&path) && self.vanishing.remove(&path);
        let removed = (gone && storage.change(&path.clone().into_path(), Change::RemoveFile).is_ok()).then_some(path);
        Closing { written, removed }
    }

    /// 読むためだけに互換層が開いたファイル (初期化ファイル、ファイルのフォントとカーソル) を、全部読む要求が終わった後に閉じる。
    ///
    /// # 契約
    /// - 前: このファイルには書いておらず (伝える変化が無い)、消えるファイルでも消えるのを待つファイルでもない @caller
    /// - 後: 進んだ位置 `read` で要求を一つ終え、表から外してホストで閉じる @test(sake::guests profile::the_default_host_matches_windows)
    /// - 変える: self.lengths, self.locks, self.open, self.stamps, storage
    ///
    /// 篩型で絞らない: 位置はどの値でも (移すだけ)
    #[flux_rs::spec(fn<N>(&mut Self, FileKey, u64, &mut N))]
    pub fn finish_reading<N: Namespace + ?Sized>(&mut self, key: FileKey, read: u64, storage: &mut N) {
        self.end(key, read, None, storage);
        self.release(key);
        self.sweep(key, storage);
    }

    /// ファイルの先頭から `wrote` バイトを時刻 `now` に書き終えた。長さと時刻を伸ばし、閉じる (WritePrivateProfileStringA)。
    ///
    /// # 契約
    /// - 後: [`Files::end_at`] で書いた分を伝え、このファイルを閉じる @test(sake::guests profwrite::the_default_host_matches_windows)
    /// - 変える: self, storage
    pub fn finish_writing<N: Namespace + ?Sized>(&mut self, key: FileKey, Length { len: wrote, now }: Length, storage: &mut N) {
        self.end_at(key, sake_geom::Span { start: 0, len: wrote }, Some(now), false, storage);
        self.release(key);
        self.sweep(key, storage);
    }

    /// プロセスが終わった: 全てのファイルを、未完了の要求があっても閉じ、消えるファイルを記憶域から消す。
    ///
    /// # 契約
    /// - 後: [`Files::close_all`] の通りに閉じ、消えると決まったか、消えるファイルとしてハンドルの残るものを記憶域から消し、消えた道筋を順に返す @test(open_files_follow_the_model) @test(sake::guests closeexit::the_default_host_matches_windows)
    /// - 変える: self.lengths, self.locks, self.open, self.vanishing, storage
    /// - 順序: 全て閉じてから道筋の順に消す @test(open_files_follow_the_model)
    pub fn exit<N: Namespace + ?Sized>(&mut self, storage: &mut N) -> Vec<FoldedPath> {
        let mut gone = std::mem::take(&mut self.vanishing);
        for file in self.open.values() {
            if file.held() && file.opening.vanishes {
                gone.insert(file.path.clone());
            }
        }
        self.close_all(storage);
        let mut removed = Vec::new();
        for path in gone {
            if storage.change(&path.clone().into_path(), Change::RemoveFile).is_ok() {
                removed.push(path);
            }
        }
        removed
    }

    /// 実行をやめる: 全てのファイルを、未完了の要求があっても閉じる。プロセスは終わっていない (保存から続けられる) ので、消えるファイルも
    /// 記憶域に残す。
    ///
    /// # 契約
    /// - 後: 鍵の順に全てのファイルをホストで閉じ、表と錠と長さを空にする (未完了の要求があっても)。次の鍵と名前の属性は残す @test(open_files_follow_the_model) @test(closing_everything_drops_the_locks)
    /// - 変える: self.lengths, self.locks, self.open, self.vanishing, storage
    /// - 順序: 鍵の順に閉じる @test(open_files_follow_the_model)
    pub fn close_all<N: Namespace + ?Sized>(&mut self, storage: &mut N) {
        // 欄を全て挙げる: 欄を足したら、閉じたときに残すかをここで決めないとコンパイルできない。
        let Self { open, next: _, lengths, marks: _, locks, stamps: _, vanishing, linked: _, listed: _, directories, securities: _ } = self;
        directories.clear();
        locks.clear();
        lengths.clear();
        vanishing.clear();
        for file in std::mem::take(open).into_values() {
            storage.close(file.token);
        }
    }

    /// 表に残っている数 (閉じられたが未完了の要求を持つものを含む)。
    ///
    /// # 契約
    /// - 後: 表に残っている数 (閉じられたが未完了の要求を持つものを含む) @test(open_files_follow_the_model)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub fn len(&self) -> usize {
        self.open.len()
    }

    /// 表が空か。
    ///
    /// # 契約
    /// - 後: 表が空か @test(open_files_follow_the_model)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// 閉じられて未完了の要求が無ければ表から外してホストで閉じ、同じ道筋が他に無ければ長さを忘れる。他は何もしない。
    fn sweep<N: Namespace + ?Sized>(&mut self, key: FileKey, storage: &mut N) {
        if self.open.get(&key).is_some_and(|file| !file.held() && file.in_flight == 0)
            && let Some(file) = self.open.remove(&key)
        {
            storage.close(file.token);
            let subject = self.linked.subject(&file.path);
            if !self.open.values().any(|other| self.linked.subject(&other.path) == subject) {
                self.lengths.remove(&subject);
            }
        }
    }
}
