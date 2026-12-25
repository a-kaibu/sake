//! ファイルのサービス: 開いているファイル、読み書きの位置、共有の条件、未完了の要求との寿命。
//!
//! 名前の解釈 (パスの書式、大文字と小文字) は Personality と記憶域が行う。ここは、解釈の済んだ
//! 道筋 ([`FoldedPath`]) で同じファイルを見分ける。

use sake_save::Save;
use std::collections::BTreeMap;

use crate::host::{FileToken, FoldedPath, Namespace};
use crate::svc::attributes::Marks;
use crate::svc::stamps::{Entry, Pinned, Stamps, Wishes};

pub mod hold;
pub mod span;
pub use self::hold::{Hold, Usage};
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

/// 同じファイルを他が開くときに許すアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Share {
    /// 読み出しを許す。
    #[save(1)]
    pub read: bool,
    /// 書き込みを許す。
    #[save(2)]
    pub write: bool,
    /// 消すことを許す (FILE_SHARE_DELETE)。
    #[save(3)]
    pub delete: bool,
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

/// 開いているファイル。
#[derive(Debug, Save)]
pub struct OpenFile {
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
    /// ゲストがまだ閉じていないハンドルの数。
    #[save(7)]
    handles: u32,
    /// 終端していない要求の数。
    #[save(8)]
    in_flight: u32,
    /// このハンドルで書いて、まだ伝えていない変化。
    #[save(9)]
    unsent: Unsent,
    /// このハンドルで書いても動かさない時刻。
    #[save(10)]
    pinned: Pinned,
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

    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読むために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn readable(&self) -> bool {
        self.read
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書くために開いたか @test(open_files_follow_the_model)
    #[must_use]
    pub const fn writable(&self) -> bool {
        self.write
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

/// 開いているファイルの表。
#[derive(Debug, Default, Save)]
pub struct Files {
    #[save(1)]
    open: BTreeMap<FileKey, OpenFile>,
    #[save(2)]
    next: u32,
    /// 開いているファイルの長さ (道筋ごと)。開いたときのホストの長さから始め、書いた分だけ伸ばす。
    #[save(3)]
    lengths: BTreeMap<FoldedPath, u64>,
    /// ゲストが作るか変えた名前の属性 (sake の記憶域は属性を持たないので、実行の間だけ道筋ごとに覚える)。
    #[save(4)]
    marks: BTreeMap<FoldedPath, Marks>,
    /// 名前の時刻と番号 (同じく実行の間だけ覚える)。
    #[save(5)]
    stamps: Stamps,
    /// 範囲の錠と、掛けたハンドル (掛けた順)。ゲストが閉じたハンドルの錠は無い。掛けるゲストは稀なので、開いたファイルごとの欄にしない。
    #[save(6)]
    locks: Vec<Lock>,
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
        self.open.values().map(|file| Held { token: file.token.0, path: file.path.clone(), read: file.read, write: file.write })
    }

    /// 名前の時刻と番号の表。
    ///
    /// # 契約
    /// - 後: この表の時刻と番号 @test(open_files_follow_the_model)
    /// - 変える: self.stamps
    #[must_use]
    pub const fn stamps(&mut self) -> &mut Stamps {
        &mut self.stamps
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

    /// 道筋 `path` の名前の属性を `marks` にする (作ったとき、属性を変えたとき、写した先)。
    ///
    /// # 契約
    /// - 後: `path` の印を `marks` にする。作った直後の印 (覚えていない名前と同じ答え) なら覚えずに忘れる (表を伸ばさない) @test(sake::guests fileattr::the_default_host_matches_windows)
    /// - 変える: self.marks
    pub fn mark(&mut self, path: FoldedPath, marks: Marks) {
        if marks.is_fresh() {
            self.marks.remove(&path);
        } else {
            self.marks.insert(path, marks);
        }
    }

    /// 道筋 `path` の `entry` を時刻 `now` に消した。属性と時刻と番号を忘れる。
    ///
    /// # 契約
    /// - 後: `path` の印は覚えておらず、時刻と番号は [`Stamps::forget`] の通り @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self.marks, self.stamps
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, Entry, u64))]
    pub fn removed(&mut self, path: &FoldedPath, entry: Entry, now: u64) {
        self.marks.remove(path);
        self.stamps.forget(path, entry, now);
    }

    /// 道筋 `path` の名前の覚えている属性。
    ///
    /// # 契約
    /// - 拒む: 忘れたか覚えていなければ `None`
    /// - 後: [`Files::mark`] で最後に覚えた印 @test(sake::guests fileattr::the_default_host_matches_windows)
    #[must_use]
    pub fn marks(&self, path: &FoldedPath) -> Option<Marks> {
        self.marks.get(path).copied()
    }

    /// `path` を `read`・`write`・`share` で開くと、既に開いているものと共有の条件が衝突するか。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていない同じ道筋のどれかについて、求めるアクセスをそれが許さないか、それのアクセスを `share` が許さないか @test(open_files_follow_the_model)
    #[must_use]
    pub fn conflicts(&self, path: &FoldedPath, read: bool, write: bool, share: Share) -> bool {
        self.open.values().any(|file| {
            file.held() && file.path == *path && ((read && !file.share.read) || (write && !file.share.write) || (file.read && !share.read) || (file.write && !share.write))
        })
    }

    /// ゲストが閉じていない、`path` を開いたものの共有の条件。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていない同じ道筋の開いたもの全ての共有の条件 (無ければ空) @test(open_files_follow_the_model)
    #[must_use]
    pub fn shares(&self, path: &FoldedPath) -> Vec<Share> {
        let mut shares = Vec::new();
        for file in self.open.values() {
            if file.held() && file.path == *path {
                shares.push(file.share);
            }
        }
        shares
    }

    /// `path` の下 (`path` 自身を含めない) に、ゲストが閉じていないファイルがあるか。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていないどれかの道筋が `path` より長く `path` で始まるか @test(open_files_follow_the_model)
    #[must_use]
    pub fn held_below(&self, path: &FoldedPath) -> bool {
        self.open.values().any(|file| file.held() && file.path.parts().len() > path.parts().len() && file.path.parts().starts_with(path.parts()))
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
    /// - 変える: self.open, self.lengths, self.marks, self.stamps
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, &FoldedPath, bool, u64))]
    pub fn renamed(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        self.lengths.remove(to);
        self.marks.remove(to);
        self.stamps.renamed(from, to, over, now);
        for file in self.open.values_mut() {
            if let Some(path) = file.path.rebased(from, to) {
                file.path = path;
            }
        }
        self.lengths = std::mem::take(&mut self.lengths).into_iter().map(|(path, len)| (path.rebased(from, to).unwrap_or(path), len)).collect();
        self.marks = std::mem::take(&mut self.marks).into_iter().map(|(path, marks)| (path.rebased(from, to).unwrap_or(path), marks)).collect();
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
        if let Some(known) = self.lengths.get_mut(path) {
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
    #[flux_rs::spec(fn(&mut Self, FileToken, FoldedPath, bool, bool, Share, u64) -> FileKey)]
    pub fn insert(&mut self, token: FileToken, path: FoldedPath, read: bool, write: bool, share: Share, len: u64) -> FileKey {
        let key = FileKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.lengths.insert(path.clone(), len);
        self.open.insert(key, OpenFile { token, path, read, write, share, position: 0, handles: 1, in_flight: 0, unsent: Unsent::Nothing, pinned: Pinned::default() });
        key
    }

    /// 道筋 `path` のファイルの範囲 `span` に掛かっている錠のうち、`refuses` が真になるものがあるか (`refuses` は、`key` のハンドルのものかと掛け方を受け取る)。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていない同じ道筋の、`span` とぶつかる錠のどれかで `refuses` が真か @test(open_files_follow_the_model)
    fn any_lock(&self, path: &FoldedPath, key: Option<FileKey>, span: Span, refuses: impl Fn(bool, Hold) -> bool) -> bool {
        self.locks.iter().any(|lock| lock.span.collides(span) && refuses(Some(lock.owner) == key, lock.hold) && self.get(lock.owner).is_some_and(|file| file.path == *path))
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
        self.get(key).and_then(|file| self.lengths.get(&file.path).copied())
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
        self.lengths.get(path).copied()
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
        let start = self.open.get(&key).map_or(0, OpenFile::position);
        self.end_at(key, start, advance, wrote, true, storage);
    }

    /// 位置 `start` から始めた要求が `done` バイトで終端した。`moves` ならファイルの位置をその終わりへ動かす。
    ///
    /// # 契約
    /// - 後: 表にあれば未完了の要求を一つ減らし、1 バイト以上なら `moves` のとき位置を転送した範囲の終わりにし、1 バイト以上の書き込みなら書いた印を付けて道筋の長さを範囲の終わりまで伸ばし、書いた時刻を `wrote` にする。閉じられて要求が無くなれば表から外してホストで閉じる @test(open_files_follow_the_model) @test(sake::guests asyncio::the_default_host_matches_windows)
    /// - 変える: self.lengths, self.open, self.stamps, storage
    /// - 順序: 長さを伸ばしてから、閉じるかを決める @test(open_files_follow_the_model)
    ///
    /// 篩型で絞らない: 位置はどの値でも (移すだけ)
    #[flux_rs::spec(fn<N>(&mut Self, FileKey, u64, u64, Option<u64>, bool, &mut N))]
    pub fn end_at<N: Namespace + ?Sized>(&mut self, key: FileKey, start: u64, done: u64, wrote: Option<u64>, moves: bool, storage: &mut N) {
        let Some(file) = self.open.get_mut(&key) else { return };
        file.in_flight = file.in_flight.saturating_sub(1);
        let end = start.saturating_add(done);
        if moves && done > 0 {
            file.position = end;
        }
        // 0 バイトの書き込みは、書いた時刻も長さも変えない (guest/chgkinds.golden の write.empty)。
        if let Some(now) = wrote.filter(|_| done > 0) {
            let grew = self.lengths.get_mut(&file.path).is_some_and(|len| end > std::mem::replace(len, (*len).max(end)));
            file.unsent = file.unsent.after(grew);
            self.stamps.wrote(&file.path, now, file.pinned);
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
    #[flux_rs::spec(fn(&mut Self, FileKey, u64, u64) -> Option<Written>)]
    pub fn resize(&mut self, key: FileKey, len: u64, now: u64) -> Option<Written> {
        let file = self.open.get_mut(&key)?;
        let mut sized = std::mem::replace(&mut file.unsent, Unsent::Nothing) == Unsent::Grown;
        if let Some(known) = self.lengths.get_mut(&file.path) {
            sized |= *known != len;
            *known = len;
        }
        // 長さを変えたファイルはすぐ ARCHIVE を持つ (guest/fileattr.golden の open.set_end)。
        let path = file.path.clone();
        let pinned = file.pinned;
        self.stamps.wrote(&path, now, pinned);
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
        self.stamps.set(&file.path, wishes, now);
    }

    /// 道筋 `path` のファイルの覚えている印に ARCHIVE を足す (覚えていないファイルは作った直後と同じく ARCHIVE を持つ)。
    ///
    /// # 契約
    /// - 後: `path` の印がファイルの印なら ARCHIVE を足す。ディレクトリの印と覚えていない名前は変えない。足して印が変わったかを返す @test(sake::guests fileattr::the_default_host_matches_windows)
    /// - 変える: self.marks
    fn archive(&mut self, path: &FoldedPath) -> bool {
        let Some(Marks::File(marks)) = self.marks.get_mut(path) else { return false };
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

    /// ゲストがファイルのハンドルを一つ閉じた。未完了の要求が終わるまで、ホストのファイルは開いたままにする。
    ///
    /// # 契約
    /// - 拒む: 無い鍵か、最後のハンドルでないか、書いていなければ `None` (伝える変化が無い)
    /// - 後: ハンドルの数を一つ減らし、残っていれば他は変えない。最後のハンドルなら、掛けた錠を外し、書いていれば道筋の印に ARCHIVE を足して変わったものを返し、未完了の要求が無ければ表から外してホストで閉じる。同じ道筋が他に無ければその長さを忘れる @test(open_files_follow_the_model) @test(sake::guests fileattr::the_default_host_matches_windows)
    /// - 変える: self, storage
    #[must_use]
    pub fn close<N: Namespace + ?Sized>(&mut self, key: FileKey, storage: &mut N) -> Option<Written> {
        let file = self.open.get_mut(&key)?;
        if file.handles > 1 {
            file.handles = file.handles.saturating_sub(1);
            return None;
        }
        let mut written = self.release(key).and_then(|file| (file.unsent != Unsent::Nothing).then(|| Written { path: file.path.clone(), sized: file.unsent == Unsent::Grown, archived: false }));
        // 書いたファイルは閉じたときに ARCHIVE を持つ (guest/fileattr.golden の open.write、書いた直後はまだ持たない)。
        if let Some(written) = &mut written {
            written.archived = self.archive(&written.path);
        }
        self.sweep(key, storage);
        written
    }

    /// 読むためだけに互換層が開いたファイル (初期化ファイル、ファイルのフォントとカーソル) を、全部読む要求が終わった後に閉じる。
    ///
    /// # 契約
    /// - 前: このファイルには書いていない (伝える変化が無い) @caller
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

    /// 全てのファイルを、未完了の要求があっても閉じる (プロセスの終了)。
    ///
    /// # 契約
    /// - 後: 鍵の順に全てのファイルをホストで閉じ、表と錠と長さを空にする (未完了の要求があっても)。次の鍵と名前の属性は残す @test(open_files_follow_the_model) @test(closing_everything_drops_the_locks)
    /// - 変える: self.lengths, self.locks, self.open, storage
    /// - 順序: 鍵の順に閉じる @test(open_files_follow_the_model)
    pub fn close_all<N: Namespace + ?Sized>(&mut self, storage: &mut N) {
        // 欄を全て挙げる: 欄を足したら、閉じたときに残すかをここで決めないとコンパイルできない。
        let Self { open, next: _, lengths, marks: _, locks, stamps: _ } = self;
        locks.clear();
        lengths.clear();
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
    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// 閉じられて未完了の要求が無ければ表から外してホストで閉じ、同じ道筋が他に無ければ長さを忘れる。他は何もしない。
    fn sweep<N: Namespace + ?Sized>(&mut self, key: FileKey, storage: &mut N) {
        if self.open.get(&key).is_some_and(|file| !file.held() && file.in_flight == 0)
            && let Some(file) = self.open.remove(&key)
        {
            storage.close(file.token);
            if !self.open.values().any(|other| other.path == file.path) {
                self.lengths.remove(&file.path);
            }
        }
    }
}
