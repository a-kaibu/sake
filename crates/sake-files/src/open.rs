//! 開いたものへの操作。

use crate::path::Path;
use crate::store::{Store, StoreError};
use crate::table::{Access, Opened, Status, Target};
use crate::tree::{Body, NewBody, NodeId, READ, RIGHTS, Shown, Stat, WRITE, named};
use crate::{Answer, Case, Failure, Files, Refusal};

/// 名前が無いときに作るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Create {
    /// 作らない。
    No,
    /// 無ければ、この権限で作る。
    Missing(u16),
    /// この権限で作る。在れば断る。
    New(u16),
}

/// 名前の最後がシンボリックリンクなら。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastLink {
    /// たどる。
    Follow,
    /// 断る。
    Refuse,
    /// リンクそのものを開く。
    Open,
}

/// 開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Open {
    /// 向き。
    pub access: Access,
    /// 状態の旗。
    pub status: Status,
    /// 作るか。
    pub create: Create,
    /// 最後のシンボリックリンク。
    pub link: LastLink,
    /// 内容を捨てる。
    pub truncate: bool,
    /// ディレクトリだけを開く。
    pub directory: bool,
    /// `exec` で閉じる。
    pub close_on_exec: bool,
}

/// `lseek` の数え始め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whence {
    /// 始まり。
    Start,
    /// 今の位置。
    Current,
    /// 終わり。
    End,
    /// 指した所から後の、最初の隙間。
    Hole,
    /// 指した所から後の、最初の内容。
    Data,
}

/// 置き場所の失敗の、断る理由。
///
/// # 契約
/// - 後: 足りなければ `Refusal::NoSpace`、他は `Refusal::Io`
pub(crate) const fn stored(error: StoreError) -> Failure {
    match error {
        StoreError::Full => Failure::Refused(Refusal::NoSpace),
        StoreError::Failed => Failure::Refused(Refusal::Io),
    }
}

/// 位置を置き場所の番地にする。
///
/// # 契約
/// - 拒む: 負なら `Refusal::Invalid`
/// - 後: 同じ値
///
/// 篩型で絞らない: 位置はどの値でも (負なら断る)
#[flux_rs::spec(fn(i64) -> Result<u64, Failure>)]
pub(crate) fn place(offset: i64) -> Answer<u64> {
    u64::try_from(offset).map_err(|_| Refusal::Invalid.into())
}

/// `from` から `len` バイト進んだ位置。
///
/// # 契約
/// - 拒む: 64 ビットの位置を超えれば、確かめていない使い方として止める
/// - 後: 進んだ位置
///
/// 篩型で絞らない: 位置と長さはどの値でも (超えれば断る)
#[flux_rs::spec(fn(i64, usize) -> Result<i64, Failure>)]
fn after(from: i64, len: usize) -> Answer<i64> {
    i64::try_from(len).ok().and_then(|len| from.checked_add(len)).ok_or(Failure::Unmeasured(Case::FarWrite))
}

/// `lseek` の行き先。`hole` は最初の隙間の位置 (内容の終わり)、内容も隙間も無いものなら `None`。
///
/// # 契約
/// - 拒む: 位置が表せなければ `Refusal::Overflow`、負になれば `Refusal::Invalid`、探す所に無ければ `Refusal::NothingThere`
/// - 後: 0 以上の位置 @kani(a_sought_place_is_never_negative)
///
/// 篩型で絞らない: 位置はどの値でも (表せなければ断る)
#[flux_rs::spec(fn(i64, i64, Option<i64>, i64, Whence) -> Result<i64, Refusal>)]
pub(crate) fn sought(from: i64, size: i64, hole: Option<i64>, offset: i64, whence: Whence) -> Result<i64, Refusal> {
    let found = hole.filter(|hole| (0..*hole).contains(&offset)).ok_or(Refusal::NothingThere);
    let to = match whence {
        Whence::Start => offset,
        Whence::Current => from.checked_add(offset).ok_or(Refusal::Overflow)?,
        Whence::End => size.checked_add(offset).ok_or(Refusal::Overflow)?,
        Whence::Hole => found?,
        Whence::Data => found.map(|_| offset)?,
    };
    if to < 0 { Err(Refusal::Invalid) } else { Ok(to) }
}

impl<S: Store> Files<S> {
    /// 外の口 (端末など) を、空いている記述子 `fd` に開く。
    ///
    /// # 契約
    /// - 拒む: `fd` が使えない番号か、開いていれば `Refusal::BadDescriptor`
    /// - 後: `fd` が、OS の層の付けた番号 `outside` を指す @test(every_case_answers_as_macos_did)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (使えなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, u32, Access) -> Result<(), Failure>)]
    pub fn attach(&mut self, fd: i32, outside: u32, access: Access) -> Answer<()> {
        if !self.table.is_number(fd) || self.table.is_open(fd) {
            return Err(Refusal::BadDescriptor.into());
        }
        self.table.open(fd, Target::Outside(outside), Opened { access, status: Status::NONE, written: false }, false)
    }

    /// 名前のものを開く。
    ///
    /// # 契約
    /// - 拒む: 名前・権限・種類・開き方・記述子の数が許さなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 空いていた最も小さい記述子が、始まりの位置で開いたものを指す @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table, self.tree
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 記述子の空きを名前より先に確かめる @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 開き方の値はどれでも (許さなければ断る)
    #[flux_rs::spec(fn(&mut Self, Path, Open) -> Result<i32, Failure>)]
    pub fn open(&mut self, path: Path<'_>, how: Open) -> Answer<i32> {
        let fd = self.table.lowest(0)?;
        if how.directory && how.create != Create::No {
            return Err(Refusal::Invalid.into());
        }
        let follow = how.link == LastLink::Follow && !matches!(how.create, Create::New(_));
        let found = self.find(path, follow)?;
        let (id, written) = match (found.node, how.create) {
            (Some(_), Create::New(_)) => return Err(Refusal::Exists.into()),
            (Some(id), Create::No | Create::Missing(_)) => {
                self.openable(id, how)?;
                if how.truncate && self.tree.node(id)?.body == Body::File {
                    self.store.resize(id.get(), 0).map_err(stored)?;
                }
                (id, how.truncate)
            }
            (None, Create::Missing(mode) | Create::New(mode)) if !found.slash => {
                let (parent, last) = (found.parent, found.last.clone());
                let id = self.tree.create(&self.rules, self.identity, found, NewBody::File, mode & RIGHTS & !self.mask)?;
                if let Err(error) = self.store.create(id.get()) {
                    // (内容の無いファイルの名前を残さない)
                    self.tree.unname(parent, &named(last, Refusal::Exists)?)?;
                    return Err(stored(error));
                }
                (id, false)
            }
            (None, _) => return Err(Refusal::NoEntry.into()),
        };
        self.tree.hold(id);
        self.table.open(fd, Target::Node(id), Opened { access: how.access, status: how.status, written }, how.close_on_exec)?;
        Ok(fd)
    }

    /// 在るものを、頼まれた向きに開いてよいか。
    ///
    /// # 契約
    /// - 拒む: 種類が合わないか、権限が無ければ `Refusal`
    /// - 後: 開いてよい
    fn openable(&self, id: NodeId, how: Open) -> Answer<()> {
        let write = how.access.writes() || how.truncate;
        match self.tree.node(id)?.body {
            Body::Directory(_) if write => return Err(Refusal::IsDirectory.into()),
            Body::File | Body::Link(_) if how.directory => return Err(Refusal::NotDirectory.into()),
            Body::Link(_) if how.link == LastLink::Refuse => return Err(Refusal::TooManyLinks.into()),
            Body::Directory(_) | Body::File | Body::Link(_) => {}
        }
        let read = if how.access.reads() { READ } else { 0 };
        self.tree.permit(id, self.identity, if write { read | WRITE } else { read })
    }

    /// 使われなくなったファイルの内容を捨てる。
    ///
    /// # 契約
    /// - 拒む: 捨てられなければ `Refusal::Io`
    /// - 後: `freed` の内容は無い
    /// - 変える: self.store
    /// - 失敗: 変えうる self.store — 残った内容は読まれない
    pub(crate) fn discard(&mut self, freed: Option<NodeId>) -> Answer<()> {
        freed.map_or(Ok(()), |id| self.store.remove(id.get()).map_err(stored))
    }

    /// 記述子を閉じる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 番号は空く。名前も使うものも無くなったファイルは消える @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table, self.tree
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn close(&mut self, fd: i32) -> Answer<()> {
        if let Some(Target::Node(id)) = self.table.close(fd)? {
            let freed = self.tree.release(id)?;
            self.discard(freed)?;
        }
        Ok(())
    }

    /// 開いたファイルの、内容の番号。
    ///
    /// # 契約
    /// - 拒む: ディレクトリなら `Refusal::IsDirectory`、シンボリックリンクなら `Refusal::NotPermitted`
    /// - 後: 置き場所での番号
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ食い違い)
    #[flux_rs::spec(fn(&Self, NodeId) -> Result<u64, Failure>)]
    fn content(&self, id: NodeId) -> Answer<u64> {
        match self.tree.node(id)?.body {
            Body::File => Ok(id.get()),
            Body::Directory(_) => Err(Refusal::IsDirectory.into()),
            Body::Link(_) => Err(Refusal::NotPermitted.into()),
        }
    }

    /// 今の位置から読み、位置を進める。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら `Refusal::BadDescriptor`、読めない種類か、待つ必要があれば `Refusal`、外の口なら `Failure::Unmeasured`
    /// - 後: 読んだ長さ。0 は終わり @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table, out
    /// - 失敗: 変えうる self.store, self.table, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8]) -> Result<usize, Failure>)]
    pub fn read(&mut self, fd: i32, out: &mut [u8]) -> Answer<usize> {
        let description = self.table.description(fd)?;
        if !description.opened.access.reads() {
            return Err(Refusal::BadDescriptor.into());
        }
        match description.target {
            Target::Node(id) => {
                let content = self.content(id)?;
                let count = self.store.read(content, place(description.offset)?, out).map_err(stored)?;
                self.table.description_mut(fd)?.offset = after(description.offset, count)?;
                Ok(count)
            }
            Target::PipeRead(id) | Target::PipeWrite(id) => self.table.take(id, out),
            Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
        }
    }

    /// 今の位置 (追記なら終わり) へ書き、位置を進める。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら `Refusal::BadDescriptor`、書けない種類か、置けなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: `data` の全てを書いた @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table
    /// - 失敗: 変えうる self.store, self.table — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8]) -> Result<(), Failure>)]
    pub fn write(&mut self, fd: i32, data: &[u8]) -> Answer<()> {
        let description = self.table.description(fd)?;
        if !description.opened.access.writes() {
            return Err(Refusal::BadDescriptor.into());
        }
        match description.target {
            Target::Node(id) => {
                let content = self.content(id)?;
                if data.is_empty() {
                    return Ok(());
                }
                let from = if description.opened.status.has(Status::APPEND) { self.end(id)? } else { description.offset };
                let to = after(from, data.len())?;
                self.store.write(content, place(from)?, data).map_err(stored)?;
                self.table.description_mut(fd)?.offset = to;
            }
            Target::PipeRead(id) | Target::PipeWrite(id) => self.table.give(id, data, self.rules.pipe_max)?,
            Target::Outside(_) => return Err(Failure::Unmeasured(Case::Outside)),
        }
        if !data.is_empty() {
            self.table.description_mut(fd)?.opened.written = true;
        }
        Ok(())
    }

    /// 位置を決めて読む。今の位置は変わらない。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、負の位置なら `Refusal::Invalid`
    /// - 後: 読んだ長さ @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, out
    /// - 失敗: 変えうる self.store, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8], i64) -> Result<usize, Failure>)]
    pub fn read_at(&mut self, fd: i32, out: &mut [u8], offset: i64) -> Answer<usize> {
        let description = self.table.description(fd)?;
        if !description.opened.access.reads() {
            return Err(Refusal::BadDescriptor.into());
        }
        let id = seekable(description.target)?;
        let at = place(offset)?;
        let content = self.content(id)?;
        self.store.read(content, at, out).map_err(stored)
    }

    /// 位置を決めて書く。今の位置は変わらない。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、負の位置なら `Refusal::Invalid`
    /// - 後: `data` の全てを書いた @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table
    /// - 失敗: 変えうる self.store, self.table — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: -1 の位置を、記述子より先に断る @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], i64) -> Result<(), Failure>)]
    pub fn write_at(&mut self, fd: i32, data: &[u8], offset: i64) -> Answer<()> {
        if offset == -1 {
            return Err(Refusal::Invalid.into());
        }
        let description = self.table.description(fd)?;
        if !description.opened.access.writes() {
            return Err(Refusal::BadDescriptor.into());
        }
        let content = self.content(seekable(description.target)?)?;
        let at = place(offset)?;
        after(offset, data.len())?;
        if !data.is_empty() {
            self.store.write(content, at, data).map_err(stored)?;
        }
        self.table.description_mut(fd)?.opened.written = true;
        Ok(())
    }

    /// 木の中のものの `stat`。
    ///
    /// # 契約
    /// - 拒む: 内容の長さを調べられなければ `Refusal::Io`
    /// - 後: 種類・権限・リンク数・持ち主・大きさ
    pub(crate) fn show(&self, id: NodeId) -> Answer<Stat> {
        let content = match self.tree.node(id)?.body {
            Body::File => self.store.size(id.get()).map_err(stored)?,
            Body::Directory(_) | Body::Link(_) => 0,
        };
        self.tree.stat(&self.rules, id, content)
    }

    /// 木の中のものの終わりの位置。
    ///
    /// # 契約
    /// - 拒む: 位置で表せなければ `Refusal::Overflow`
    /// - 後: 大きさと同じ位置
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ食い違い)
    #[flux_rs::spec(fn(&Self, NodeId) -> Result<i64, Failure>)]
    fn end(&self, id: NodeId) -> Answer<i64> {
        i64::try_from(self.show(id)?.size).map_err(|_| Refusal::Overflow.into())
    }

    /// 今の位置を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、行けない所なら `Refusal`
    /// - 後: 新しい位置 @test(every_case_answers_as_macos_did)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, i64, Whence) -> Result<i64, Failure>)]
    pub fn seek(&mut self, fd: i32, offset: i64, whence: Whence) -> Answer<i64> {
        let description = self.table.description(fd)?;
        let id = seekable(description.target)?;
        let size = self.end(id)?;
        let hole = if self.tree.is_directory(id)? { None } else { Some(size) };
        let to = sought(description.offset, size, hole, offset, whence)?;
        self.table.description_mut(fd)?.offset = to;
        Ok(to)
    }

    /// 開いたファイルの長さを変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、負の長さか、書けないか、ファイルでなければ `Refusal::Invalid`
    /// - 後: 長さは `size` で、伸びた所は 0 @test(every_case_answers_as_macos_did)
    /// - 変える: self.store
    /// - 失敗: 変えうる self.store — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 負の長さを、記述子より先に断る @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番号と長さはどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, i64) -> Result<(), Failure>)]
    pub fn resize_open(&mut self, fd: i32, size: i64) -> Answer<()> {
        let size = place(size)?;
        let description = self.table.description(fd)?;
        match description.target {
            Target::Node(id) if description.opened.access.writes() && self.tree.node(id)?.body == Body::File => {
                self.store.resize(id.get(), size).map_err(stored)
            }
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) => Err(Refusal::Invalid.into()),
            Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
        }
    }

    /// 開いたものの `fstat`。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 木の中のものならその `stat`、パイプなら入っている量、外の口ならその番号 @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<Shown, Failure>)]
    pub fn stat_open(&self, fd: i32) -> Answer<Shown> {
        match self.table.description(fd)?.target {
            Target::Node(id) => Ok(Shown::Node(self.show(id)?)),
            Target::PipeRead(id) | Target::PipeWrite(id) => Ok(Shown::Pipe { waiting: self.table.waiting(id)? }),
            Target::Outside(outside) => Ok(Shown::Outside(outside)),
        }
    }

    /// `from` 以上の空いた記述子で、同じ開いたものを分け合う。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、`from` が使えない番号なら `Refusal::Invalid`、空きが無ければ `Refusal::TooManyOpen`
    /// - 後: 空いていた最も小さい番号 @test(every_case_answers_as_macos_did)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (使えなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, i32, bool) -> Result<i32, Failure>)]
    pub fn duplicate(&mut self, fd: i32, from: i32, close_on_exec: bool) -> Answer<i32> {
        self.table.description(fd)?;
        if !self.table.is_number(from) {
            return Err(Refusal::Invalid.into());
        }
        let to = self.table.lowest(from)?;
        self.table.share(fd, to, close_on_exec)?;
        Ok(to)
    }

    /// 決めた番号で、同じ開いたものを分け合う。開いていた番号なら閉じてから。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、`to` が使えない番号なら `Refusal::BadDescriptor`
    /// - 後: `to` が `fd` と同じ開いたものを指す。同じ番号なら何もしない @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table, self.tree
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも (使えなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, i32) -> Result<(), Failure>)]
    pub fn duplicate_to(&mut self, fd: i32, to: i32) -> Answer<()> {
        self.table.description(fd)?;
        if !self.table.is_number(to) {
            return Err(Refusal::BadDescriptor.into());
        }
        if fd == to {
            return Ok(());
        }
        if self.table.is_open(to) {
            self.close(to)?;
        }
        self.table.share(fd, to, false)
    }

    /// `exec` で閉じるか。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 閉じるなら真 @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<bool, Failure>)]
    pub fn closes_on_exec(&self, fd: i32) -> Answer<bool> {
        self.table.closes_on_exec(fd)
    }

    /// `exec` で閉じるかを決める。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: `exec` で閉じるかは `close`。分け合う他の記述子は変わらない @test(every_case_answers_as_macos_did)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, bool) -> Result<(), Failure>)]
    pub fn set_close_on_exec(&mut self, fd: i32, close: bool) -> Answer<()> {
        self.table.set_close_on_exec(fd, close)
    }

    /// 開いたものの向きと状態。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 向きと、状態の旗と、書いたか @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<Opened, Failure>)]
    pub fn opened(&self, fd: i32) -> Answer<Opened> {
        Ok(self.table.description(fd)?.opened)
    }

    /// 状態の旗を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 状態の旗は `status`。分け合う全ての記述子から見える @test(every_case_answers_as_macos_did)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, Status) -> Result<(), Failure>)]
    pub fn set_status(&mut self, fd: i32, status: Status) -> Answer<()> {
        self.table.description_mut(fd)?.opened.status = status;
        Ok(())
    }

    /// パイプを作る。
    ///
    /// # 契約
    /// - 拒む: 記述子が二つ空いていなければ `Refusal::TooManyOpen`
    /// - 後: 読む側と書く側の記述子 @test(every_case_answers_as_macos_did)
    /// - 変える: self.table
    /// - 失敗: 変えうる self.table — 内部の食い違いのときだけ @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&mut Self) -> Result<(i32, i32), Failure>)]
    pub fn pipe(&mut self) -> Answer<(i32, i32)> {
        self.table.pipe()
    }
}

/// 位置を持つ、木の中のもの。
///
/// # 契約
/// - 拒む: パイプなら `Refusal::NotSeekable`、外の口なら、確かめていない使い方として止める
/// - 後: 木の中の番号
fn seekable(target: Target) -> Answer<NodeId> {
    match target {
        Target::Node(id) => Ok(id),
        Target::PipeRead(_) | Target::PipeWrite(_) => Err(Refusal::NotSeekable.into()),
        Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
    }
}
