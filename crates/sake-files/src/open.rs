//! 開いたものへの操作。

use crate::path::Path;
use crate::pipe::Room;
use crate::shown::{Shown, Stat};
use crate::store::{Side, Store, StoreError};
use crate::table::{Access, Opened, Ready, Status, Target};
use crate::tree::{Body, End, GROUP_RUN, NewBody, NodeId, READ, RIGHTS, SET_GROUP, SET_USER, STICKY, WRITE, named};
use crate::name::whole;
use crate::{Answer, Case, Failure, Files, Manner, Refusal};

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
    /// 開いてよいファイルの大きさの上限。無ければどの大きさでも。
    pub largest: Option<u64>,
    /// `exec` で閉じる。
    pub close_on_exec: bool,
    /// OS の層が後で示すために覚える、開いた後は変わらない旗。
    pub kept: u32,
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
        self.table.open(fd, Target::Outside(outside), Opened { access, status: Status::NONE, written: false, kept: 0 }, false)
    }

    /// 名前のものを開く。
    ///
    /// # 契約
    /// - 拒む: 名前・権限・種類・大きさ・開き方・記述子の数が許さなければ `Refusal`、確かめていない使い方なら `Failure::Unmeasured`
    /// - 後: 空いていた最も小さい記述子が、始まりの位置で開いたものを指す @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table, self.tree
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗か、内部の食い違いのときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 記述子の空きを名前より先に確かめる @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 開き方の値はどれでも (許さなければ断る)
    #[flux_rs::spec(fn(&mut Self, Path, Open) -> Result<i32, Failure>)]
    pub fn open(&mut self, path: Path<'_>, how: Open) -> Answer<i32> {
        let fd = match self.rules.manner {
            Manner::Xnu => self.table.lowest(0),
            Manner::Linux => Ok(0),
        }?;
        if how.directory && how.create != Create::No {
            return Err(Refusal::Invalid.into());
        }
        let fd = match self.rules.manner {
            Manner::Xnu => fd,
            Manner::Linux => {
                whole(&self.rules, path.name)?;
                self.table.lowest(0)?
            }
        };
        let follow = how.link == LastLink::Follow;
        let end = match (self.rules.manner, how.create) {
            (_, Create::No) | (Manner::Xnu, Create::Missing(_)) => if follow { End::Follow } else { End::Keep },
            (Manner::Linux, Create::Missing(_)) if follow => End::Create,
            (Manner::Linux, Create::Missing(_) | Create::New(_)) => End::New,
            (Manner::Xnu, Create::New(_)) => End::Keep,
        };
        let found = self.find(path, end)?;
        let (id, written) = match (found.node, how.create) {
            (Some(_), Create::New(_)) => return Err(Refusal::Exists.into()),
            (Some(id), Create::No | Create::Missing(_)) => {
                self.openable(id, how)?;
                // (内容を捨てる前の大きさで断る)
                if let Some(largest) = how.largest
                    && self.tree.node(id)?.body == Body::File
                    && self.show(id)?.size > largest
                {
                    return Err(Refusal::Overflow.into());
                }
                if how.truncate && self.tree.node(id)?.body == Body::File {
                    self.cut(id, 0)?;
                }
                (id, how.truncate)
            }
            (None, Create::Missing(mode) | Create::New(mode)) if !found.slash => {
                let (parent, last) = (found.parent, found.last.clone());
                let used = match self.rules.manner {
                    Manner::Xnu => RIGHTS,
                    Manner::Linux => RIGHTS | SET_USER | SET_GROUP | STICKY,
                };
                let id = self.tree.create(&self.rules, self.identity, found, NewBody::File, mode & used & !self.mask)?;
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
        self.table.open(fd, Target::Node(id), Opened { access: how.access, status: how.status, written, kept: how.kept }, how.close_on_exec)?;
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
            Body::Directory(_) if write || (self.rules.manner == Manner::Linux && how.create != Create::No) => return Err(Refusal::IsDirectory.into()),
            Body::File | Body::Link(_) | Body::Program if how.directory => return Err(Refusal::NotDirectory.into()),
            Body::Link(_) | Body::Program if how.link == LastLink::Refuse => return Err(Refusal::TooManyLinks.into()),
            Body::Directory(_) | Body::File | Body::Link(_) | Body::Program => {}
        }
        let read = if how.access.reads() { READ } else { 0 };
        self.tree.permit(id, self.identity, if write { read | WRITE } else { read })?;
        if write { self.idle(id) } else { Ok(()) }
    }

    /// 内容の変わるファイルから、実行すると持ち主やグループになる印を外す (Linux)。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: Linux なら set-user-ID は無く、set-group-ID は、グループの実行の権限か別のグループのものなら無い @test(resizing_to_the_same_length_matches_linux)
    /// - 変える: self.tree
    /// - 失敗: 何も変えない
    pub(crate) fn disown(&mut self, id: NodeId) -> Answer<()> {
        let node = self.tree.node(id)?;
        let (mode, foreign) = (node.mode, node.owner.group != self.identity.group);
        let group = if mode & GROUP_RUN != 0 || foreign { SET_GROUP } else { 0 };
        let kept = mode & !(SET_USER | group);
        if self.rules.manner == Manner::Linux && kept != mode { self.tree.strip(id, kept) } else { Ok(()) }
    }

    /// ファイルの長さを変える。
    ///
    /// # 契約
    /// - 前: `id` は普通のファイル @caller
    /// - 拒む: 置き場所が断れば `Refusal`
    /// - 後: 長さは `size` で、伸びた所は 0
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときだけ
    ///
    /// 篩型で絞らない: 長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, NodeId, u64) -> Result<(), Failure>)]
    pub(crate) fn cut(&mut self, id: NodeId, size: u64) -> Answer<()> {
        self.disown(id)?;
        self.store.resize(id.get(), size).map_err(stored)?;
        self.tree.written(id)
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

    /// `first` から `last` までの開いている記述子の全て。
    ///
    /// # 契約
    /// - 後: 小さい順の番号 @test(files_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いているものだけを返す)
    #[must_use]
    #[flux_rs::spec(fn(&Self, i32, i32) -> Vec<i32>)]
    pub fn open_between(&self, first: i32, last: i32) -> Vec<i32> {
        self.table.between(first, last)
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
            Body::Link(_) | Body::Program => Err(Refusal::NotPermitted.into()),
        }
    }

    /// 今の位置から読み、位置を進める。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら `Refusal::BadDescriptor`、読めない種類か、待つ必要があれば `Refusal`、外の口なら `Failure::Unmeasured`
    /// - 後: 読んだ長さ。0 は終わり @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table, self.tree, out
    /// - 失敗: 変えうる self.store, self.table, self.tree, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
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
                self.noticed(id, description.opened.status)?;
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
    /// - 変える: self.store, self.table, self.tree
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8]) -> Result<(), Failure>)]
    pub fn write(&mut self, fd: i32, data: &[u8]) -> Answer<()> {
        self.write_part(fd, data, data.len())
    }

    /// `asked` バイトを書けと頼まれたうちの、始めの `data` だけを書く。
    ///
    /// # 契約
    /// - 拒む: [`Files::write`] と同じ。パイプに待たずに入り切らなければ `Refusal::WouldBlock`
    /// - 後: `data` の全てを書いた。パイプのページへの分かれ方は `asked` で決まる @test(pipes_match_linux)
    /// - 変える: self.store, self.table, self.tree
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号と長さはどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], usize) -> Result<(), Failure>)]
    pub fn write_part(&mut self, fd: i32, data: &[u8], asked: usize) -> Answer<()> {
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
                self.disown(id)?;
                self.tree.written(id)?;
                self.store.write(content, place(from)?, data).map_err(stored)?;
                self.table.description_mut(fd)?.offset = to;
            }
            Target::PipeRead(id) | Target::PipeWrite(id) => self.table.give(id, data, asked, &self.rules)?,
            Target::Outside(_) => return Err(Failure::Unmeasured(Case::Outside)),
        }
        if !data.is_empty() {
            self.table.description_mut(fd)?.opened.written = true;
        }
        Ok(())
    }

    /// 頼まれた内容を一つも読めなかった書き込みが、ファイルに残すもの (Linux は、内容を読む前に印と時刻を変える)。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、書けない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`
    /// - 後: 書いたときと同じに、実行すると持ち主になる印が外れ、変えた時刻が今になる。内容と位置は変わらない @test(writing_from_nowhere_matches_linux)
    /// - 変える: self.tree
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn write_nothing(&mut self, fd: i32) -> Answer<()> {
        let id = self.writable(fd)?;
        self.disown(id)?;
        self.tree.written(id)
    }

    /// パイプへ `len` バイトを書くときに、待たずに入る分。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、読む側が無ければ `Refusal::NoReader`
    /// - 後: 待たずに入る長さ。パイプの書く側でなければ `None` @test(pipes_match_linux)
    ///
    /// 篩型で絞らない: 番号と長さはどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32, usize) -> Result<Option<Room>, Failure>)]
    pub fn vacancy(&self, fd: i32, len: usize) -> Answer<Option<Room>> {
        match self.table.description(fd)?.target {
            Target::PipeWrite(id) => self.table.vacancy(id, len, &self.rules).map(Some),
            Target::PipeRead(_) | Target::Node(_) | Target::Outside(_) => Ok(None),
        }
    }

    /// ファイルの `at` からの内容 `data` を、ページのままパイプへ並べる。
    ///
    /// # 契約
    /// - 拒む: パイプの書く側でなければ `Refusal::BadDescriptor`、読む側が無ければ `Refusal::NoReader`
    /// - 後: 入った長さ。一杯なら 0 @test(pipes_match_linux)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], u64) -> Result<usize, Failure>)]
    pub fn lay(&mut self, fd: i32, data: &[u8], at: u64) -> Answer<usize> {
        match self.table.description(fd)?.target {
            Target::PipeWrite(id) => self.table.lay(id, data, at, &self.rules),
            Target::PipeRead(_) | Target::Node(_) | Target::Outside(_) => Err(Refusal::BadDescriptor.into()),
        }
    }

    /// パイプの先頭のページに残っている内容を写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 拒む: パイプの読む側でなければ `Refusal::BadDescriptor`、待つ必要があれば `Refusal::WouldBlock`
    /// - 後: 写した長さ。書く側の無い空のパイプなら 0 @test(pipes_match_linux)
    /// - 変える: out
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32, &mut [u8]) -> Result<usize, Failure>)]
    pub fn look(&self, fd: i32, out: &mut [u8]) -> Answer<usize> {
        match self.table.description(fd)?.target {
            Target::PipeRead(id) => self.table.look(id, out),
            Target::PipeWrite(_) | Target::Node(_) | Target::Outside(_) => Err(Refusal::BadDescriptor.into()),
        }
    }

    /// 位置を決めて読む。今の位置は変わらない。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、負の位置なら `Refusal::Invalid`
    /// - 後: 読んだ長さ @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree, out
    /// - 失敗: 変えうる self.store, self.tree, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8], i64) -> Result<usize, Failure>)]
    pub fn read_at(&mut self, fd: i32, out: &mut [u8], offset: i64) -> Answer<usize> {
        let count = self.peek_at(fd, out, offset)?;
        self.notice(fd)?;
        Ok(count)
    }

    /// 位置を決めて読む。読んだ時刻は残さない (OS の層が、後で [`Files::notice`] を呼ぶ)。
    ///
    /// # 契約
    /// - 拒む: [`Files::read_at`] と同じ
    /// - 後: 読んだ長さ @test(times_match_linux)
    /// - 変える: self.store, out
    /// - 失敗: 変えうる self.store, out — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &mut [u8], i64) -> Result<usize, Failure>)]
    pub fn peek_at(&mut self, fd: i32, out: &mut [u8], offset: i64) -> Answer<usize> {
        self.located(fd, offset)?;
        let description = self.table.description(fd)?;
        if !description.opened.access.reads() {
            return Err(Refusal::BadDescriptor.into());
        }
        let id = self.seekable(description.target)?;
        let at = place(offset)?;
        let content = self.content(id)?;
        self.store.read(content, at, out).map_err(stored)
    }

    /// 開いたものを読んだことを残す。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 木の中のもので、残さない印が無ければ、読んだ時刻は [`crate::Times`] の決まりの通り @test(times_match_linux)
    /// - 変える: self.tree
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32) -> Result<(), Failure>)]
    pub fn notice(&mut self, fd: i32) -> Answer<()> {
        let description = self.table.description(fd)?;
        let (target, status) = (description.target, description.opened.status);
        match target {
            Target::Node(id) => self.noticed(id, status),
            Target::PipeRead(_) | Target::PipeWrite(_) | Target::Outside(_) => Ok(()),
        }
    }

    /// 読んだことを、残さない印が無ければ残す。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の食い違い
    /// - 後: 印が無ければ、読んだ時刻は [`crate::Times`] の決まりの通り
    /// - 変える: self.tree
    /// - 失敗: 何も変えない
    fn noticed(&mut self, id: NodeId, status: Status) -> Answer<()> {
        if status.has(Status::QUIET) { Ok(()) } else { self.tree.accessed(id, self.rules.reading) }
    }

    /// 位置を決めて書く。今の位置は変わらない。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`、負の位置なら `Refusal::Invalid`
    /// - 後: `data` の全てを書いた @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.table, self.tree
    /// - 失敗: 変えうる self.store, self.table, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: -1 の位置 (Linux は全ての負の位置) を、記述子より先に断る @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], i64) -> Result<(), Failure>)]
    pub fn write_at(&mut self, fd: i32, data: &[u8], offset: i64) -> Answer<()> {
        if offset == -1 {
            return Err(Refusal::Invalid.into());
        }
        self.located(fd, offset)?;
        let id = self.writable(fd)?;
        let content = self.content(id)?;
        // (Linux は、追記のファイルなら、頼まれた位置によらず終わりへ書く)
        let offset = if self.rules.manner == Manner::Linux && self.table.description(fd)?.opened.status.has(Status::APPEND) { self.end(id)? } else { offset };
        let at = place(offset)?;
        after(offset, data.len())?;
        if !data.is_empty() {
            self.disown(id)?;
            self.tree.written(id)?;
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
        let (size, held) = match self.tree.node(id)?.body {
            Body::File => (self.store.size(id.get()).map_err(stored)?, self.store.held(id.get()).map_err(stored)?),
            Body::Directory(_) | Body::Link(_) | Body::Program => (0, 0),
        };
        self.tree.stat(&self.rules, id, size, held)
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
        let id = self.seekable(description.target)?;
        let size = self.end(id)?;
        let directory = self.tree.is_directory(id)?;
        let hole = if directory { None } else { Some(size) };
        let to = match (self.rules.manner, whence) {
            (Manner::Linux, Whence::End | Whence::Hole | Whence::Data) if directory => Err(Refusal::Invalid),
            (Manner::Linux, Whence::Hole) => self.searched(id, offset, size, Side::Gap)?.ok_or(Refusal::NothingThere),
            (Manner::Linux, Whence::Data) => self.searched(id, offset, size, Side::Data)?.ok_or(Refusal::NothingThere),
            (Manner::Xnu | Manner::Linux, _) => sought(description.offset, size, hole, offset, whence),
        };
        let to = match (self.rules.manner, to) {
            (Manner::Linux, Err(Refusal::Overflow)) => Err(Refusal::Invalid),
            (Manner::Xnu | Manner::Linux, to) => to,
        }?;
        self.table.description_mut(fd)?.offset = to;
        Ok(to)
    }

    /// `offset` から後の、最初の `side` の位置 (Linux)。終わりは隙間とみなす。
    ///
    /// # 契約
    /// - 拒む: 置き場所が調べられなければ `Refusal::Io`
    /// - 後: 見つけた位置。`offset` が内容の外か、終わりまでに無ければ `None`
    ///
    /// 篩型で絞らない: 位置はどの値でも (外なら `None`)
    #[flux_rs::spec(fn(&Self, NodeId, i64, i64, Side) -> Result<Option<i64>, Failure>)]
    fn searched(&self, id: NodeId, offset: i64, size: i64, side: Side) -> Answer<Option<i64>> {
        if !(0..size).contains(&offset) {
            return Ok(None);
        }
        let found = self.store.next(id.get(), place(offset)?, side).map_err(stored)?.and_then(|at| i64::try_from(at).ok());
        Ok(match side {
            Side::Data => found,
            Side::Gap => Some(found.unwrap_or(size)),
        })
    }

    /// 開いたファイルの長さを変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、負の長さか、書けないか、ファイルでなければ `Refusal::Invalid`
    /// - 後: 長さは `size` で、伸びた所は 0 @test(every_case_answers_as_macos_did)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store, self.tree — 置き場所の失敗のときだけ @test(a_refused_call_changes_nothing), @test(a_failed_store_leaves_the_tables_whole)
    /// - 順序: 負の長さを、記述子より先に断る @test(every_case_answers_as_macos_did)
    ///
    /// 篩型で絞らない: 番号と長さはどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, i64) -> Result<(), Failure>)]
    pub fn resize_open(&mut self, fd: i32, size: i64) -> Answer<()> {
        let size = place(size)?;
        let description = self.table.description(fd)?;
        match description.target {
            Target::Node(id) if description.opened.access.writes() && self.tree.node(id)?.body == Body::File => {
                self.cut(id, size)
            }
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) => Err(Refusal::Invalid.into()),
            Target::Outside(_) => Err(self.outside(Refusal::Invalid)),
        }
    }

    /// 外の口への、ファイルにだけできる操作の断り方。
    ///
    /// # 契約
    /// - 後: Linux なら、パイプと同じ `piped`。他は確かめていない使い方
    const fn outside(&self, piped: Refusal) -> Failure {
        match self.rules.manner {
            Manner::Xnu => Failure::Unmeasured(Case::Outside),
            Manner::Linux => Failure::Refused(piped),
        }
    }

    /// 位置を決めた読み書きの、向きより先に確かめること (Linux)。
    ///
    /// # 契約
    /// - 拒む: Linux なら、負の位置は `Refusal::Invalid`、開いていなければ `Refusal::BadDescriptor`、位置の無いものは `Refusal::NotSeekable`
    /// - 後: Linux でないか、位置の在るもの
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (合わなければ断る)
    #[flux_rs::spec(fn(&Self, i32, i64) -> Result<(), Failure>)]
    fn located(&self, fd: i32, offset: i64) -> Answer<()> {
        if self.rules.manner == Manner::Linux {
            place(offset)?;
            self.seekable(self.table.description(fd)?.target)?;
        }
        Ok(())
    }

    /// 書ける、位置を持つもの。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、書けない記述子なら `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`
    /// - 後: 木の中の番号
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<NodeId, Failure>)]
    fn writable(&self, fd: i32) -> Answer<NodeId> {
        let description = self.table.description(fd)?;
        if description.opened.access.writes() { self.seekable(description.target) } else { Err(Refusal::BadDescriptor.into()) }
    }

    /// 今の位置。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、位置の無いものなら `Refusal::NotSeekable`
    /// - 後: 次に読み書きする位置 @test(files_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<i64, Failure>)]
    pub fn position(&self, fd: i32) -> Answer<i64> {
        let description = self.table.description(fd)?;
        self.seekable(description.target)?;
        Ok(description.offset)
    }

    /// 位置を持つ、木の中のもの。
    ///
    /// # 契約
    /// - 拒む: パイプなら `Refusal::NotSeekable`、外の口なら、パイプと同じか、確かめていない使い方として止める
    /// - 後: 木の中の番号
    const fn seekable(&self, target: Target) -> Answer<NodeId> {
        match target {
            Target::Node(id) => Ok(id),
            Target::PipeRead(_) | Target::PipeWrite(_) => Err(Failure::Refused(Refusal::NotSeekable)),
            Target::Outside(_) => Err(self.outside(Refusal::NotSeekable)),
        }
    }

    /// 記述子の指す外の口の番号。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 外の口なら OS の層の付けた番号、他は `None` @test(files_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<Option<u32>, Failure>)]
    pub fn beyond(&self, fd: i32) -> Answer<Option<u32>> {
        match self.table.description(fd)?.target {
            Target::Outside(outside) => Ok(Some(outside)),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) => Ok(None),
        }
    }

    /// 開いたものが、待たずに読み書きできるか。外の口は OS の層が調べる。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`、外の口か、空きの分からないパイプなら `Failure::Unmeasured`
    /// - 後: 木の中のものはいつも読み書きでき、パイプは入っている量と相手の開き方で決まる @test(files_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&Self, i32) -> Result<Ready, Failure>)]
    pub fn ready(&self, fd: i32) -> Answer<Ready> {
        match self.table.description(fd)?.target {
            Target::Node(_) => Ok(Ready { read: true, write: true, ended: false, unread: false }),
            Target::PipeRead(id) => self.table.readable(id),
            Target::PipeWrite(id) => self.table.writable(id, &self.rules),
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
            Target::PipeRead(id) | Target::PipeWrite(id) => self.table.pipe_state(id),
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

    /// OS の層が開いたものに添えた旗 ([`crate::table::Opened::kept`]) を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `Refusal::BadDescriptor`
    /// - 後: 添えた旗は `kept`。分け合う全ての記述子から見える @test(files_match_linux)
    /// - 変える: self.table
    /// - 失敗: 何も変えない @test(a_refused_call_changes_nothing)
    ///
    /// 篩型で絞らない: 番号と旗はどの値でも (旗の意味は OS の層だけが知る)
    #[flux_rs::spec(fn(&mut Self, i32, u32) -> Result<(), Failure>)]
    pub fn set_kept(&mut self, fd: i32, kept: u32) -> Answer<()> {
        self.table.description_mut(fd)?.opened.kept = kept;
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
        self.table.pipe(self.tree.now())
    }
}
